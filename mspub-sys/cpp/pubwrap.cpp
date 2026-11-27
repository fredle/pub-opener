/* A small C API over libmspub for Rust.
 *
 * libmspub reads a publication and describes it as a stream of drawing
 * calls (start page, set style, draw path, open paragraph, insert text...)
 * on a librevenge::RVNGDrawingInterface. librevenge's own SVG generator
 * turns those into SVG, but it is a debugging aid: it writes font sizes in
 * inches, gives every line of a text box the same position and does no line
 * wrapping, so pages come out scrambled. Instead, Recorder below writes the
 * calls and their property lists out as JSON, and the Rust side lays the
 * pages out (text wrapping with real font metrics) and builds the SVG.
 *
 * No C++ exception ever crosses this boundary. */

#include <cstddef>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <new>
#include <string>

#include <librevenge/librevenge.h>
#include <librevenge-stream/librevenge-stream.h>
#include <libmspub/libmspub.h>

#include "pubwrap.h"

struct PubDoc
{
  std::string json;
};

namespace
{

void appendJsonString(std::string &out, const char *s, size_t len)
{
  out += '"';
  for (size_t i = 0; i < len; ++i)
  {
    unsigned char c = (unsigned char)s[i];
    switch (c)
    {
    case '"':
      out += "\\\"";
      break;
    case '\\':
      out += "\\\\";
      break;
    case '\n':
      out += "\\n";
      break;
    case '\r':
      out += "\\r";
      break;
    case '\t':
      out += "\\t";
      break;
    default:
      if (c < 0x20)
      {
        char buf[8];
        snprintf(buf, sizeof buf, "\\u%04x", c);
        out += buf;
      }
      else
        out += (char)c;
    }
  }
  out += '"';
}

void appendJsonString(std::string &out, const librevenge::RVNGString &s)
{
  appendJsonString(out, s.cstr(), s.size());
}

void appendProps(std::string &out, const librevenge::RVNGPropertyList &props);

void appendVector(std::string &out, const librevenge::RVNGPropertyListVector &vec)
{
  out += '[';
  for (unsigned long i = 0; i < vec.count(); ++i)
  {
    if (i)
      out += ',';
    appendProps(out, vec[i]);
  }
  out += ']';
}

/* {"key": "value as librevenge prints it", "vector key": [{...}, ...]} */
void appendProps(std::string &out, const librevenge::RVNGPropertyList &props)
{
  out += '{';
  bool first = true;
  librevenge::RVNGPropertyList::Iter i(props);
  for (i.rewind(); i.next();)
  {
    if (!first)
      out += ',';
    first = false;
    const char *key = i.key();
    appendJsonString(out, key, strlen(key));
    out += ':';
    if (i.child())
      appendVector(out, *i.child());
    else if (i())
      appendJsonString(out, i()->getStr());
    else
      out += "null";
  }
  out += '}';
}

class Recorder : public librevenge::RVNGDrawingInterface
{
public:
  std::string out;
  bool any = false;

  Recorder()
  {
    out = "[";
  }

  void finish()
  {
    out += "]";
  }

private:
  void ev(const char *name)
  {
    open(name);
    out += '}';
  }

  void ev(const char *name, const librevenge::RVNGPropertyList &props)
  {
    open(name);
    out += ",\"p\":";
    appendProps(out, props);
    out += '}';
  }

  void open(const char *name)
  {
    if (any)
      out += ",\n";
    any = true;
    out += "{\"e\":\"";
    out += name;
    out += '"';
  }

public:
  void startDocument(const librevenge::RVNGPropertyList &p) override { ev("startDocument", p); }
  void endDocument() override { ev("endDocument"); }
  void setDocumentMetaData(const librevenge::RVNGPropertyList &) override {}
  void defineEmbeddedFont(const librevenge::RVNGPropertyList &) override {}
  void startPage(const librevenge::RVNGPropertyList &p) override { ev("startPage", p); }
  void endPage() override { ev("endPage"); }
  void startMasterPage(const librevenge::RVNGPropertyList &p) override { ev("startMasterPage", p); }
  void endMasterPage() override { ev("endMasterPage"); }
  void setStyle(const librevenge::RVNGPropertyList &p) override { ev("setStyle", p); }
  void startLayer(const librevenge::RVNGPropertyList &p) override { ev("startLayer", p); }
  void endLayer() override { ev("endLayer"); }
  void startEmbeddedGraphics(const librevenge::RVNGPropertyList &p) override { ev("startEmbeddedGraphics", p); }
  void endEmbeddedGraphics() override { ev("endEmbeddedGraphics"); }
  void openGroup(const librevenge::RVNGPropertyList &p) override { ev("openGroup", p); }
  void closeGroup() override { ev("closeGroup"); }
  void drawRectangle(const librevenge::RVNGPropertyList &p) override { ev("drawRectangle", p); }
  void drawEllipse(const librevenge::RVNGPropertyList &p) override { ev("drawEllipse", p); }
  void drawPolygon(const librevenge::RVNGPropertyList &p) override { ev("drawPolygon", p); }
  void drawPolyline(const librevenge::RVNGPropertyList &p) override { ev("drawPolyline", p); }
  void drawPath(const librevenge::RVNGPropertyList &p) override { ev("drawPath", p); }
  void drawGraphicObject(const librevenge::RVNGPropertyList &p) override { ev("drawGraphicObject", p); }
  void drawConnector(const librevenge::RVNGPropertyList &p) override { ev("drawConnector", p); }
  void startTextObject(const librevenge::RVNGPropertyList &p) override { ev("startTextObject", p); }
  void endTextObject() override { ev("endTextObject"); }
  void startTableObject(const librevenge::RVNGPropertyList &p) override { ev("startTableObject", p); }
  void openTableRow(const librevenge::RVNGPropertyList &p) override { ev("openTableRow", p); }
  void closeTableRow() override { ev("closeTableRow"); }
  void openTableCell(const librevenge::RVNGPropertyList &p) override { ev("openTableCell", p); }
  void closeTableCell() override { ev("closeTableCell"); }
  void insertCoveredTableCell(const librevenge::RVNGPropertyList &p) override { ev("insertCoveredTableCell", p); }
  void endTableObject() override { ev("endTableObject"); }
  void insertTab() override { ev("insertTab"); }
  void insertSpace() override { ev("insertSpace"); }
  void insertText(const librevenge::RVNGString &text) override
  {
    open("insertText");
    out += ",\"t\":";
    appendJsonString(out, text);
    out += '}';
  }
  void insertLineBreak() override { ev("insertLineBreak"); }
  void insertField(const librevenge::RVNGPropertyList &p) override { ev("insertField", p); }
  void openOrderedListLevel(const librevenge::RVNGPropertyList &p) override { ev("openOrderedListLevel", p); }
  void openUnorderedListLevel(const librevenge::RVNGPropertyList &p) override { ev("openUnorderedListLevel", p); }
  void closeOrderedListLevel() override { ev("closeOrderedListLevel"); }
  void closeUnorderedListLevel() override { ev("closeUnorderedListLevel"); }
  void openListElement(const librevenge::RVNGPropertyList &p) override { ev("openListElement", p); }
  void closeListElement() override { ev("closeListElement"); }
  void defineParagraphStyle(const librevenge::RVNGPropertyList &p) override { ev("defineParagraphStyle", p); }
  void openParagraph(const librevenge::RVNGPropertyList &p) override { ev("openParagraph", p); }
  void closeParagraph() override { ev("closeParagraph"); }
  void defineCharacterStyle(const librevenge::RVNGPropertyList &p) override { ev("defineCharacterStyle", p); }
  void openSpan(const librevenge::RVNGPropertyList &p) override { ev("openSpan", p); }
  void closeSpan() override { ev("closeSpan"); }
  void openLink(const librevenge::RVNGPropertyList &p) override { ev("openLink", p); }
  void closeLink() override { ev("closeLink"); }
};

} // namespace

extern "C" int pub_open(const uint8_t *data, size_t len, PubDoc **out)
{
  if (!out)
    return PUB_ERR_FAILED;
  *out = nullptr;
  if (!data || len == 0 || len > 0x7fffffff)
    return PUB_ERR_NOT_PUBLISHER;
  try
  {
    librevenge::RVNGStringStream stream(data, (unsigned)len);
    if (!libmspub::MSPUBDocument::isSupported(&stream))
      return PUB_ERR_NOT_PUBLISHER;
    stream.seek(0, librevenge::RVNG_SEEK_SET);
    Recorder recorder;
    if (!libmspub::MSPUBDocument::parse(&stream, &recorder))
      return PUB_ERR_FAILED;
    recorder.finish();
    PubDoc *doc = new PubDoc();
    doc->json.swap(recorder.out);
    *out = doc;
    return PUB_OK;
  }
  catch (...)
  {
    return PUB_ERR_FAILED;
  }
}

extern "C" const char *pub_events(const PubDoc *doc, size_t *len)
{
  if (!doc)
  {
    if (len)
      *len = 0;
    return nullptr;
  }
  if (len)
    *len = doc->json.size();
  return doc->json.data();
}

extern "C" void pub_close(PubDoc *doc)
{
  delete doc;
}
