/* The ICU functions libmspub calls, implemented over the Win32 API.
 * See unicode/utypes.h for why this exists. */

#define WIN32_LEAN_AND_MEAN
#define NOMINMAX
#include <windows.h>

#include <cstdlib>
#include <cstring>
#include <string>
#include <vector>

#include "unicode/ucnv.h"
#include "unicode/ucsdet.h"
#include "unicode/uloc.h"

namespace
{

const UChar32 REPLACEMENT = 0xFFFD;

enum class Kind
{
  Utf16Le,
  Utf16Be,
  Utf8,
  CodePage
};

bool equalsNoCase(const char *a, const char *b)
{
  return _stricmp(a, b) == 0;
}

/* The Windows code page for an ICU converter name, or 0 if unknown. */
unsigned codePageFor(const char *name)
{
  struct Alias
  {
    const char *name;
    unsigned cp;
  };
  static const Alias aliases[] =
  {
    {"Shift_JIS", 932}, {"GB18030", 54936}, {"GBK", 936}, {"Big5", 950},
    {"EUC-KR", 949}, {"ISO-8859-1", 1252}, {"ISO-8859-2", 28592},
    {"US-ASCII", 1252}, {"macintosh", 10000}, {"KOI8-R", 20866}
  };
  for (const Alias &alias : aliases)
    if (equalsNoCase(name, alias.name))
      return alias.cp;
  // "windows-1252", "windows-932", "cp1252", "ibm-850"
  const char *prefixes[] = {"windows-", "cp", "ibm-"};
  for (const char *prefix : prefixes)
  {
    size_t n = strlen(prefix);
    if (_strnicmp(name, prefix, n) == 0)
    {
      char *end = nullptr;
      unsigned long cp = strtoul(name + n, &end, 10);
      if (end && *end == '\0' && cp > 0 && cp < 65536)
        return (unsigned)cp;
    }
  }
  return 0;
}

UChar32 decodeUtf8(const unsigned char *&p, const unsigned char *end)
{
  unsigned char b = *p++;
  if (b < 0x80)
    return b;
  int extra;
  UChar32 c;
  if ((b & 0xE0) == 0xC0)
  {
    extra = 1;
    c = b & 0x1F;
  }
  else if ((b & 0xF0) == 0xE0)
  {
    extra = 2;
    c = b & 0x0F;
  }
  else if ((b & 0xF8) == 0xF0)
  {
    extra = 3;
    c = b & 0x07;
  }
  else
    return REPLACEMENT;
  for (int i = 0; i < extra; ++i)
  {
    if (p >= end || (*p & 0xC0) != 0x80)
      return REPLACEMENT;
    c = (c << 6) | (*p++ & 0x3F);
  }
  return c;
}

} // namespace

struct UConverter
{
  Kind kind;
  unsigned codePage;
};

extern "C" UConverter *ucnv_open(const char *converterName, UErrorCode *err)
{
  if (!err || U_FAILURE(*err))
    return nullptr;
  if (!converterName)
  {
    *err = U_ILLEGAL_ARGUMENT_ERROR;
    return nullptr;
  }
  Kind kind = Kind::CodePage;
  unsigned cp = 0;
  if (equalsNoCase(converterName, "UTF-16LE") || equalsNoCase(converterName, "UTF-16"))
    kind = Kind::Utf16Le;
  else if (equalsNoCase(converterName, "UTF-16BE"))
    kind = Kind::Utf16Be;
  else if (equalsNoCase(converterName, "UTF-8"))
    kind = Kind::Utf8;
  else
  {
    cp = codePageFor(converterName);
    if (cp == 0 || !IsValidCodePage(cp))
    {
      *err = U_FILE_ACCESS_ERROR; // what ICU reports for an unknown converter
      return nullptr;
    }
  }
  return new UConverter{kind, cp};
}

extern "C" void ucnv_close(UConverter *converter)
{
  delete converter;
}

extern "C" UChar32 ucnv_getNextUChar(UConverter *converter, const char **source,
                                     const char *sourceLimit, UErrorCode *err)
{
  if (!err || U_FAILURE(*err))
    return 0xFFFF;
  if (!converter || !source || !*source || *source >= sourceLimit)
  {
    *err = U_INDEX_OUTOFBOUNDS_ERROR;
    return 0xFFFF;
  }
  const unsigned char *p = (const unsigned char *)*source;
  const unsigned char *end = (const unsigned char *)sourceLimit;
  UChar32 result = REPLACEMENT;
  switch (converter->kind)
  {
  case Kind::Utf16Le:
  case Kind::Utf16Be:
  {
    bool le = converter->kind == Kind::Utf16Le;
    auto unit = [&](const unsigned char *q) -> unsigned
    {
      return le ? (unsigned)(q[0] | (q[1] << 8)) : (unsigned)((q[0] << 8) | q[1]);
    };
    if (end - p < 2)
    {
      p = end;
      *err = U_TRUNCATED_CHAR_FOUND;
      break;
    }
    unsigned hi = unit(p);
    p += 2;
    if (hi >= 0xD800 && hi <= 0xDBFF && end - p >= 2)
    {
      unsigned lo = unit(p);
      if (lo >= 0xDC00 && lo <= 0xDFFF)
      {
        p += 2;
        result = (UChar32)(((hi - 0xD800) << 10) + (lo - 0xDC00) + 0x10000);
        break;
      }
    }
    result = (hi >= 0xD800 && hi <= 0xDFFF) ? REPLACEMENT : (UChar32)hi;
    break;
  }
  case Kind::Utf8:
    result = decodeUtf8(p, end);
    break;
  case Kind::CodePage:
  {
    int len = 1;
    if (IsDBCSLeadByteEx(converter->codePage, *p) && end - p >= 2)
      len = 2;
    WCHAR wide[4] = {0};
    int n = MultiByteToWideChar(converter->codePage, 0, (LPCCH)p, len, wide, 4);
    p += len;
    if (n >= 2 && IS_HIGH_SURROGATE(wide[0]) && IS_LOW_SURROGATE(wide[1]))
      result = (UChar32)(((wide[0] - 0xD800) << 10) + (wide[1] - 0xDC00) + 0x10000);
    else if (n >= 1)
      result = wide[0];
    break;
  }
  }
  *source = (const char *)p;
  return result;
}

/* Charset detection. ICU ranks many candidate charsets statistically; here
 * the candidates are, in order: plain ASCII (reported as ISO-8859-1), the
 * user's Windows ANSI code page when the text decodes cleanly in it, and
 * ISO-8859-1 as the fallback. libmspub only accepts a few Windows code pages
 * from the answer anyway, and a document made on a Japanese or Russian PC is
 * most often opened on one. */

struct UCharsetMatch
{
  const char *name;
};

struct UCharsetDetector
{
  std::vector<unsigned char> text;
  std::vector<UCharsetMatch> matches;
  std::vector<const UCharsetMatch *> pointers;
};

namespace
{

/* The ICU name of a Windows ANSI code page, as libmspub expects it. */
const char *icuNameForAnsiCodePage(unsigned cp)
{
  switch (cp)
  {
  case 932:
    return "Shift_JIS";
  case 936:
    return "GB18030";
  case 950:
    return "Big5";
  case 1250:
    return "ISO-8859-2";
  case 1251:
    return "windows-1251";
  case 1256:
    return "windows-1256";
  default:
    return nullptr;
  }
}

bool decodesCleanly(const std::vector<unsigned char> &text, unsigned cp)
{
  if (text.empty())
    return true;
  int n = MultiByteToWideChar(cp, MB_ERR_INVALID_CHARS, (LPCCH)text.data(), (int)text.size(), nullptr, 0);
  return n > 0;
}

} // namespace

extern "C" UCharsetDetector *ucsdet_open(UErrorCode *status)
{
  if (!status || U_FAILURE(*status))
    return nullptr;
  return new UCharsetDetector();
}

extern "C" void ucsdet_close(UCharsetDetector *ucsd)
{
  delete ucsd;
}

extern "C" void ucsdet_setText(UCharsetDetector *ucsd, const char *textIn, int32_t len, UErrorCode *status)
{
  if (!status || U_FAILURE(*status))
    return;
  if (!ucsd || (!textIn && len > 0))
  {
    *status = U_ILLEGAL_ARGUMENT_ERROR;
    return;
  }
  if (len < 0)
    len = textIn ? (int32_t)strlen(textIn) : 0;
  ucsd->text.assign((const unsigned char *)textIn, (const unsigned char *)textIn + len);
}

extern "C" const UCharsetMatch **ucsdet_detectAll(UCharsetDetector *ucsd, int32_t *matchesFound, UErrorCode *status)
{
  if (!status || U_FAILURE(*status))
    return nullptr;
  if (!ucsd || !matchesFound)
  {
    *status = U_ILLEGAL_ARGUMENT_ERROR;
    return nullptr;
  }
  ucsd->matches.clear();
  bool ascii = true;
  for (unsigned char c : ucsd->text)
    if (c >= 0x80)
    {
      ascii = false;
      break;
    }
  if (!ascii)
  {
    unsigned cp = GetACP();
    const char *name = icuNameForAnsiCodePage(cp);
    if (name && decodesCleanly(ucsd->text, cp))
      ucsd->matches.push_back(UCharsetMatch{name});
  }
  ucsd->matches.push_back(UCharsetMatch{"ISO-8859-1"});
  ucsd->pointers.clear();
  for (const UCharsetMatch &m : ucsd->matches)
    ucsd->pointers.push_back(&m);
  *matchesFound = (int32_t)ucsd->pointers.size();
  return ucsd->pointers.data();
}

extern "C" const char *ucsdet_getName(const UCharsetMatch *ucsm, UErrorCode *status)
{
  if (!status || U_FAILURE(*status))
    return nullptr;
  if (!ucsm)
  {
    *status = U_ILLEGAL_ARGUMENT_ERROR;
    return nullptr;
  }
  return ucsm->name;
}

/* Locales. Windows gives BCP 47 names ("en-US", "sr-Latn-RS"); ICU ids use
 * underscores ("en_US", "sr_Latn_RS"). */

namespace
{

int32_t copyOut(const std::string &value, char *out, int32_t capacity, UErrorCode *err)
{
  if ((int32_t)value.size() >= capacity)
  {
    *err = U_BUFFER_OVERFLOW_ERROR;
    return (int32_t)value.size();
  }
  memcpy(out, value.c_str(), value.size() + 1);
  return (int32_t)value.size();
}

std::vector<std::string> parts(const char *id)
{
  std::vector<std::string> out;
  std::string cur;
  for (const char *p = id; p && *p; ++p)
  {
    if (*p == '_' || *p == '-')
    {
      out.push_back(cur);
      cur.clear();
    }
    else if (*p == '@' || *p == '.')
      break;
    else
      cur += *p;
  }
  out.push_back(cur);
  return out;
}

bool isScript(const std::string &s)
{
  return s.size() == 4 && isalpha((unsigned char)s[0]);
}

bool isCountry(const std::string &s)
{
  return (s.size() == 2 && isalpha((unsigned char)s[0])) || (s.size() == 3 && isdigit((unsigned char)s[0]));
}

} // namespace

extern "C" int32_t uloc_getLocaleForLCID(uint32_t hostID, char *locale, int32_t localeCapacity, UErrorCode *status)
{
  if (!status || U_FAILURE(*status))
    return 0;
  WCHAR name[LOCALE_NAME_MAX_LENGTH] = {0};
  if (hostID == 0 || LCIDToLocaleName(hostID, name, LOCALE_NAME_MAX_LENGTH, 0) == 0)
  {
    *status = U_ILLEGAL_ARGUMENT_ERROR;
    return 0;
  }
  std::string id;
  for (const WCHAR *w = name; *w; ++w)
    id += (*w == L'-') ? '_' : (char)(*w & 0x7F);
  return copyOut(id, locale, localeCapacity, status);
}

extern "C" int32_t uloc_getLanguage(const char *localeID, char *language, int32_t languageCapacity, UErrorCode *err)
{
  if (!err || U_FAILURE(*err))
    return 0;
  std::vector<std::string> p = parts(localeID);
  std::string lang = p.empty() ? std::string() : p[0];
  for (char &c : lang)
    c = (char)tolower((unsigned char)c);
  return copyOut(lang, language, languageCapacity, err);
}

extern "C" int32_t uloc_getScript(const char *localeID, char *script, int32_t scriptCapacity, UErrorCode *err)
{
  if (!err || U_FAILURE(*err))
    return 0;
  std::vector<std::string> p = parts(localeID);
  std::string value;
  if (p.size() > 1 && isScript(p[1]))
    value = p[1];
  return copyOut(value, script, scriptCapacity, err);
}

extern "C" int32_t uloc_getCountry(const char *localeID, char *country, int32_t countryCapacity, UErrorCode *err)
{
  if (!err || U_FAILURE(*err))
    return 0;
  std::vector<std::string> p = parts(localeID);
  std::string value;
  size_t at = 1;
  if (p.size() > at && isScript(p[at]))
    ++at;
  if (p.size() > at && isCountry(p[at]))
    value = p[at];
  for (char &c : value)
    c = (char)toupper((unsigned char)c);
  return copyOut(value, country, countryCapacity, err);
}
