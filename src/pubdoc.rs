//! A Publisher file as pages: reads libmspub's drawing calls (see
//! `mspub-sys`) and writes each page as a standalone SVG document with its
//! text laid out, pictures embedded, and a note of anything that could not be
//! shown. The SVG is what the viewer rasterises and what the PDF is made
//! from.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::path::Path;
use std::rc::Rc;

use base64::Engine;
use base64::engine::general_purpose::STANDARD as B64;
use serde::Deserialize;
use serde_json::{Map, Value};

use crate::fonts::Fonts;
use crate::pictures;
use crate::textlayout::{self, Align, Caps, Cursor, Fit, Frame, Item, Keepout, LineHeight, Para, SpanStyle, VAlign};

/// Pixels per point at which metafiles are rasterised (300 dpi).
const PICTURE_SCALE: f32 = 300.0 / 72.0;

/// What could not be reproduced on a page.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Notes {
    /// Pictures in a format that could not be drawn.
    pub missing_pictures: usize,
    /// Text that ran past the end of its box (Publisher hides it too, but our
    /// line breaks can differ).
    pub overflowing_boxes: usize,
    /// Fonts that are not installed, drawn with a similar one.
    pub substituted_fonts: Vec<String>,
}

impl Notes {
    /// True when something on the page may look different from Publisher.
    pub fn needs_warning(&self) -> bool {
        self.missing_pictures > 0
    }
}

#[derive(Clone, Debug)]
pub struct Page {
    /// Size in points.
    pub width: f32,
    pub height: f32,
    pub svg: String,
    pub text: String,
    pub notes: Notes,
}

#[derive(Clone, Debug, Default)]
pub struct Document {
    pub pages: Vec<Page>,
}

impl Document {
    /// All text, page by page.
    pub fn text(&self) -> String {
        let mut out = String::new();
        for (i, page) in self.pages.iter().enumerate() {
            if self.pages.len() > 1 {
                if i > 0 {
                    out.push_str("\r\n");
                }
                let _ = write!(out, "--- Page {} ---\r\n\r\n", i + 1);
            }
            out.push_str(&page.text.replace('\n', "\r\n"));
        }
        out
    }

    pub fn substituted_fonts(&self) -> Vec<String> {
        let mut all: Vec<String> = Vec::new();
        for p in &self.pages {
            for f in &p.notes.substituted_fonts {
                if !all.contains(f) {
                    all.push(f.clone());
                }
            }
        }
        all
    }
}

/// Why a file could not be opened, in words for the window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OpenError {
    Unreadable(String),
    NotPublisher,
    Damaged,
    Empty,
}

impl OpenError {
    /// The error as a tag the window turns into words in the current language.
    pub fn tag(&self) -> String {
        use crate::i18n::err;
        match self {
            OpenError::Unreadable(e) => format!("{}{e}", err::UNREADABLE),
            OpenError::NotPublisher => err::NOT_PUBLISHER.to_owned(),
            OpenError::Damaged => err::DAMAGED.to_owned(),
            OpenError::Empty => err::EMPTY.to_owned(),
        }
    }
}

impl std::fmt::Display for OpenError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            OpenError::Unreadable(e) => write!(f, "The file could not be read: {e}"),
            OpenError::NotPublisher => f.write_str("This is not a Publisher file, or it is from a version this app cannot read."),
            OpenError::Damaged => f.write_str("This Publisher file could not be read. It may be damaged."),
            OpenError::Empty => f.write_str("This Publisher file has no pages."),
        }
    }
}

pub fn open(path: &Path, fonts: &Fonts) -> Result<Document, OpenError> {
    let data = std::fs::read(path).map_err(|e| OpenError::Unreadable(e.to_string()))?;
    from_bytes(&data, fonts)
}

pub fn from_bytes(data: &[u8], fonts: &Fonts) -> Result<Document, OpenError> {
    let json = mspub_sys::parse(data).map_err(|e| match e {
        mspub_sys::Error::NotPublisher => OpenError::NotPublisher,
        mspub_sys::Error::Failed => OpenError::Damaged,
    })?;
    let doc = from_events(&json, fonts).map_err(|_| OpenError::Damaged)?;
    if doc.pages.is_empty() {
        return Err(OpenError::Empty);
    }
    Ok(doc)
}

#[derive(Deserialize)]
struct Event {
    e: String,
    #[serde(default)]
    p: Map<String, Value>,
    #[serde(default)]
    t: Option<String>,
}

// ------------------------------------------------------------------ values

/// A length in points from a librevenge value ("1.5in", "12pt", "240*").
pub fn length_pt(value: &str) -> Option<f32> {
    let v = value.trim();
    let (num, factor) = if let Some(n) = v.strip_suffix("in") {
        (n, 72.0)
    } else if let Some(n) = v.strip_suffix("pt") {
        (n, 1.0)
    } else if let Some(n) = v.strip_suffix('*') {
        (n, 1.0 / 20.0)
    } else if let Some(n) = v.strip_suffix("cm") {
        (n, 72.0 / 2.54)
    } else if let Some(n) = v.strip_suffix("mm") {
        (n, 72.0 / 25.4)
    } else if let Some(n) = v.strip_suffix("px") {
        (n, 0.75)
    } else {
        (v, 72.0)
    };
    let n: f32 = num.trim().parse().ok()?;
    n.is_finite().then_some(n * factor)
}

/// A plain number, ignoring any unit ("90.0000in" for an angle is 90).
pub fn number(value: &str) -> Option<f32> {
    let v = value.trim();
    let end = v
        .char_indices()
        .find(|(i, c)| !(c.is_ascii_digit() || *c == '.' || ((*c == '-' || *c == '+') && *i == 0) || *c == 'e' && *i > 0))
        .map_or(v.len(), |(i, _)| i);
    let n: f32 = v[..end].parse().ok()?;
    n.is_finite().then_some(n)
}

/// A percentage as a fraction ("50%" is 0.5).
pub fn percent(value: &str) -> Option<f32> {
    let v = value.trim().strip_suffix('%')?;
    let n: f32 = v.trim().parse().ok()?;
    n.is_finite().then_some(n / 100.0)
}

/// `#rrggbb` if the value is one.
pub fn color(value: &str) -> Option<String> {
    let v = value.trim();
    let ok = v.len() == 7 && v.starts_with('#') && v[1..].chars().all(|c| c.is_ascii_hexdigit());
    ok.then(|| v.to_ascii_lowercase())
}

struct Props<'a>(&'a Map<String, Value>);

impl Props<'_> {
    fn str(&self, key: &str) -> Option<&str> {
        self.0.get(key).and_then(Value::as_str)
    }
    fn len(&self, key: &str) -> Option<f32> {
        self.str(key).and_then(length_pt)
    }
    fn num(&self, key: &str) -> Option<f32> {
        self.str(key).and_then(number)
    }
    fn vec(&self, key: &str) -> Vec<&Map<String, Value>> {
        match self.0.get(key) {
            Some(Value::Array(items)) => items.iter().filter_map(Value::as_object).collect(),
            _ => Vec::new(),
        }
    }
    fn is(&self, key: &str, value: &str) -> bool {
        self.str(key) == Some(value)
    }
}

/// Escapes text for SVG content and attribute values.
pub fn esc(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            c if (c as u32) < 0x20 && c != '\t' && c != '\n' => {}
            '\u{FFFE}' | '\u{FFFF}' => {}
            c => out.push(c),
        }
    }
    out
}

fn f(v: f32) -> String {
    let s = format!("{v:.3}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".into() } else { s.into() }
}

// ------------------------------------------------------------------ shapes

#[derive(Clone, Copy, Debug, Default)]
struct BBox {
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
}

impl BBox {
    fn of(points: &[(f32, f32)]) -> Option<BBox> {
        let first = points.first()?;
        let mut b = BBox {
            x0: first.0,
            y0: first.1,
            x1: first.0,
            y1: first.1,
        };
        for &(x, y) in points {
            b.x0 = b.x0.min(x);
            b.y0 = b.y0.min(y);
            b.x1 = b.x1.max(x);
            b.y1 = b.y1.max(y);
        }
        Some(b)
    }
    fn w(&self) -> f32 {
        self.x1 - self.x0
    }
    fn h(&self) -> f32 {
        self.y1 - self.y0
    }
}

/// An outline: SVG path data and the points it passes through (for its
/// bounding box).
struct Outline {
    d: String,
    points: Vec<(f32, f32)>,
    closed: bool,
}

fn point(p: &Map<String, Value>, kx: &str, ky: &str) -> Option<(f32, f32)> {
    let p = Props(p);
    Some((p.len(kx)?, p.len(ky)?))
}

fn outline_points(props: &Props, closed: bool) -> Option<Outline> {
    let pts: Vec<(f32, f32)> = props.vec("svg:points").into_iter().filter_map(|p| point(p, "svg:x", "svg:y")).collect();
    if pts.len() < 2 {
        return None;
    }
    let mut d = String::new();
    for (i, (x, y)) in pts.iter().enumerate() {
        let _ = write!(d, "{}{} {} ", if i == 0 { "M" } else { "L" }, f(*x), f(*y));
    }
    if closed {
        d.push('Z');
    }
    Some(Outline { d, points: pts, closed })
}

fn outline_path(props: &Props) -> Option<Outline> {
    let mut d = String::new();
    let mut pts = Vec::new();
    let mut closed = false;
    for seg in props.vec("svg:d") {
        let s = Props(seg);
        let action = s.str("librevenge:path-action").unwrap_or("");
        let xy = point(seg, "svg:x", "svg:y");
        match action {
            "M" | "L" | "T" => {
                let (x, y) = xy?;
                let _ = write!(d, "{action}{} {} ", f(x), f(y));
                pts.push((x, y));
            }
            "H" => {
                let x = s.len("svg:x")?;
                let _ = write!(d, "H{} ", f(x));
            }
            "V" => {
                let y = s.len("svg:y")?;
                let _ = write!(d, "V{} ", f(y));
            }
            "C" => {
                let (x1, y1) = point(seg, "svg:x1", "svg:y1")?;
                let (x2, y2) = point(seg, "svg:x2", "svg:y2")?;
                let (x, y) = xy?;
                let _ = write!(d, "C{} {} {} {} {} {} ", f(x1), f(y1), f(x2), f(y2), f(x), f(y));
                pts.extend([(x1, y1), (x2, y2), (x, y)]);
            }
            "S" | "Q" => {
                let (x1, y1) = point(seg, "svg:x1", "svg:y1")?;
                let (x, y) = xy?;
                let _ = write!(d, "{action}{} {} {} {} ", f(x1), f(y1), f(x), f(y));
                pts.extend([(x1, y1), (x, y)]);
            }
            "A" => {
                let rx = s.len("svg:rx")?;
                let ry = s.len("svg:ry")?;
                let rot = s.num("librevenge:rotate").unwrap_or(0.0);
                let large = s.str("librevenge:large-arc").is_some_and(|v| v == "true" || v == "1");
                let sweep = s.str("librevenge:sweep").is_some_and(|v| v == "true" || v == "1");
                let (x, y) = xy?;
                let _ = write!(d, "A{} {} {} {} {} {} {} ", f(rx), f(ry), f(rot), u8::from(large), u8::from(sweep), f(x), f(y));
                pts.push((x, y));
                if let Some(&(px, py)) = pts.get(pts.len().wrapping_sub(2)) {
                    // Rough bounds: the arc stays within its radii of both ends.
                    pts.extend([(px - rx, py - ry), (px + rx, py + ry), (x - rx, y - ry), (x + rx, y + ry)]);
                }
            }
            "Z" => {
                d.push_str("Z ");
                closed = true;
            }
            _ => {}
        }
    }
    (!pts.is_empty()).then_some(Outline { d, points: pts, closed })
}

fn outline_rect(props: &Props) -> Option<Outline> {
    let (x, y) = (props.len("svg:x")?, props.len("svg:y")?);
    let (w, h) = (props.len("svg:width")?, props.len("svg:height")?);
    let pts = vec![(x, y), (x + w, y), (x + w, y + h), (x, y + h)];
    let d = format!("M{} {} H{} V{} H{} Z", f(x), f(y), f(x + w), f(y + h), f(x));
    Some(Outline { d, points: pts, closed: true })
}

fn outline_ellipse(props: &Props) -> Option<Outline> {
    let (cx, cy) = (props.len("svg:cx")?, props.len("svg:cy")?);
    let (rx, ry) = (props.len("svg:rx")?, props.len("svg:ry")?);
    let d = format!(
        "M{} {} A{} {} 0 1 0 {} {} A{} {} 0 1 0 {} {} Z",
        f(cx - rx),
        f(cy),
        f(rx),
        f(ry),
        f(cx + rx),
        f(cy),
        f(rx),
        f(ry),
        f(cx - rx),
        f(cy)
    );
    Some(Outline {
        d,
        points: vec![(cx - rx, cy - ry), (cx + rx, cy + ry)],
        closed: true,
    })
}

// ---------------------------------------------------------------- text box

#[derive(Default)]
struct TextBox {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    pad: [f32; 4], // left, top, right, bottom
    valign: VAlign,
    columns: usize,
    gap: f32,
    rotate: f32,
    paras: Vec<Para>,
}

#[derive(Default)]
struct Cell {
    col: usize,
    row: usize,
    col_span: usize,
    row_span: usize,
    paras: Vec<Para>,
}

#[derive(Default)]
struct Table {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    rotate: f32,
    columns: Vec<f32>,
    rows: Vec<f32>,
    cells: Vec<Cell>,
}

fn span_style(p: &Props) -> SpanStyle {
    let mut s = SpanStyle::default();
    if let Some(name) = p.str("style:font-name") {
        s.family = name.to_owned();
    }
    if let Some(size) = p.len("fo:font-size") {
        if size > 0.5 {
            s.size = size.min(1600.0);
        }
    }
    s.bold = p.str("fo:font-weight").is_some_and(|w| w == "bold" || w.parse::<u32>().is_ok_and(|n| n >= 600));
    s.italic = p.is("fo:font-style", "italic") || p.is("fo:font-style", "oblique");
    if let Some(c) = p.str("fo:color").and_then(color) {
        s.color = c;
    }
    let underline = p.str("style:text-underline-type").or(p.str("style:text-underline-style"));
    s.underline = underline.is_some_and(|u| u != "none");
    s.double_underline = p.is("style:text-underline-type", "double");
    s.strike = p
        .str("style:text-line-through-type")
        .or(p.str("style:text-line-through-style"))
        .is_some_and(|v| v != "none");
    if let Some(pos) = p.str("style:text-position") {
        // "super 58%", "sub 58%", "33% 58%"
        let mut parts = pos.split_whitespace();
        let shift = match parts.next() {
            Some("super") => 0.33,
            Some("sub") => -0.33,
            Some(v) => percent(v).unwrap_or(0.0),
            None => 0.0,
        };
        let scale = parts.next().and_then(percent).unwrap_or(if shift != 0.0 { 0.58 } else { 1.0 });
        s.shift = shift;
        s.scale = scale.clamp(0.1, 1.0);
    }
    if p.is("fo:text-transform", "uppercase") {
        s.caps = Caps::Upper;
    } else if p.is("fo:font-variant", "small-caps") {
        s.caps = Caps::Small;
    }
    s.outline = p.is("style:text-outline", "true");
    s.shadow = p.str("fo:text-shadow").is_some_and(|v| v != "none");
    s
}

fn para_style(p: &Props) -> Para {
    let mut para = Para {
        align: match p.str("fo:text-align") {
            Some("center") => Align::Center,
            Some("right") | Some("end") => Align::Right,
            Some("justify") => Align::Justify,
            _ => Align::Left,
        },
        ..Default::default()
    };
    para.margin_left = p.len("fo:margin-left").unwrap_or(0.0).max(0.0);
    para.margin_right = p.len("fo:margin-right").unwrap_or(0.0).max(0.0);
    para.space_before = p.len("fo:margin-top").unwrap_or(0.0).clamp(0.0, 1000.0);
    para.space_after = p.len("fo:margin-bottom").unwrap_or(0.0).clamp(0.0, 1000.0);
    para.indent = p.len("fo:text-indent").unwrap_or(0.0);
    para.line = match p.str("fo:line-height") {
        Some(v) if v.ends_with('%') => percent(v).map_or(LineHeight::Single, LineHeight::Multiple),
        Some(v) => length_pt(v).map_or(LineHeight::Single, LineHeight::Exact),
        None => LineHeight::Single,
    };
    para
}

// --------------------------------------------------------------- the walker

/// Space Publisher keeps between wrapped text and the object it wraps
/// around.
const WRAP_GAP: f32 = 4.0;

/// Part of a page: finished SVG, or a text box laid out when the page is
/// complete (so it can wrap around objects placed over it).
enum Chunk {
    Svg(String),
    Text(Box<TextBox>),
}

struct PageOut {
    width: f32,
    height: f32,
    body: Vec<Chunk>,
    /// Areas of pictures and text boxes, with the chunk they belong to:
    /// text in earlier chunks keeps clear of them.
    keepouts: Vec<(usize, Keepout)>,
    text: String,
    notes: Notes,
    open_groups: usize,
}

impl PageOut {
    fn write(&mut self, s: &str) {
        if let Some(Chunk::Svg(last)) = self.body.last_mut() {
            last.push_str(s);
        } else {
            self.body.push(Chunk::Svg(s.to_owned()));
        }
    }

    fn keep_clear(&mut self, x0: f32, y0: f32, x1: f32, y1: f32) {
        let index = self.body.len();
        self.keepouts.push((
            index,
            Keepout {
                x0: x0.min(x1) - WRAP_GAP,
                y0: y0.min(y1) - WRAP_GAP,
                x1: x0.max(x1) + WRAP_GAP,
                y1: y0.max(y1) + WRAP_GAP,
            },
        ));
    }
}

struct Walker<'a> {
    fonts: &'a Fonts,
    pages: Vec<Page>,
    page: Option<PageOut>,
    style: Map<String, Value>,
    text_box: Option<TextBox>,
    table: Option<Table>,
    cell: Option<Cell>,
    para: Option<Para>,
    span: Option<Rc<SpanStyle>>,
    ids: usize,
    /// PNG versions of converted pictures, by (data hash, size).
    converted: HashMap<(u64, u32, u32), Option<String>>,
    masters: HashMap<String, Vec<Event>>,
    master: Option<(String, Vec<Event>)>,
    /// Text boxes seen so far, by their text: where the text stopped (for
    /// the next box of a chain), or `None` if it all fitted.
    stories: HashMap<u64, Option<Cursor>>,
    /// How many boxes in the document hold each text (from a first pass).
    story_counts: HashMap<u64, usize>,
    /// First pass: only count the stories, draw nothing.
    scan: bool,
}

fn hash(s: &str) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    s.hash(&mut h);
    h.finish()
}

impl<'a> Walker<'a> {
    fn new(fonts: &'a Fonts) -> Self {
        Self {
            fonts,
            pages: Vec::new(),
            page: None,
            style: Map::new(),
            text_box: None,
            table: None,
            cell: None,
            para: None,
            span: None,
            ids: 0,
            converted: HashMap::new(),
            masters: HashMap::new(),
            master: None,
            stories: HashMap::new(),
            story_counts: HashMap::new(),
            scan: false,
        }
    }

    fn id(&mut self, prefix: &str) -> String {
        self.ids += 1;
        format!("{prefix}{}", self.ids)
    }

    fn out(&mut self) -> Option<&mut PageOut> {
        self.page.as_mut()
    }

    fn write(&mut self, s: &str) {
        if self.scan {
            return;
        }
        if let Some(p) = self.out() {
            p.write(s);
        }
    }

    fn event(&mut self, ev: &Event) {
        if let Some((_, recorded)) = &mut self.master {
            if ev.e == "endMasterPage" {
                let (name, events) = self.master.take().unwrap();
                self.masters.insert(name, events);
            } else {
                recorded.push(Event {
                    e: ev.e.clone(),
                    p: ev.p.clone(),
                    t: ev.t.clone(),
                });
            }
            return;
        }
        let p = Props(&ev.p);
        match ev.e.as_str() {
            "startMasterPage" => {
                let name = p.str("librevenge:master-page-name").unwrap_or("").to_owned();
                self.master = Some((name, Vec::new()));
            }
            "startPage" => self.start_page(&p),
            "endPage" => self.end_page(),
            "setStyle" => self.style = ev.p.clone(),
            "startLayer" | "openGroup" => self.open_group(&p),
            "endLayer" | "closeGroup" => self.close_group(),
            "drawPolygon" => {
                if let Some(o) = outline_points(&p, true) {
                    self.draw(o);
                }
            }
            "drawPolyline" | "drawConnector" => {
                if let Some(o) = outline_points(&p, false).or_else(|| outline_path(&p)) {
                    self.draw(o);
                }
            }
            "drawPath" => {
                if let Some(o) = outline_path(&p) {
                    self.draw(o);
                }
            }
            "drawRectangle" => {
                if let Some(o) = outline_rect(&p) {
                    self.draw(o);
                }
            }
            "drawEllipse" => {
                if let Some(o) = outline_ellipse(&p) {
                    self.draw(o);
                }
            }
            "drawGraphicObject" => self.graphic(&p),
            "startTextObject" => self.start_text(&p),
            "endTextObject" => self.end_text(),
            "startTableObject" => self.start_table(&p),
            "openTableRow" => {
                if let Some(t) = &mut self.table {
                    t.rows.push(p.len("librevenge:row-height").or(p.len("style:row-height")).unwrap_or(0.0));
                }
            }
            "openTableCell" => {
                let row = self.table.as_ref().map_or(0, |t| t.rows.len().saturating_sub(1));
                self.cell = Some(Cell {
                    col: p.num("librevenge:column").map_or(0, |c| c.max(0.0) as usize),
                    row: p.num("librevenge:row").map_or(row, |r| r.max(0.0) as usize),
                    col_span: p.num("table:number-columns-spanned").map_or(1, |c| c.max(1.0) as usize),
                    row_span: p.num("table:number-rows-spanned").map_or(1, |c| c.max(1.0) as usize),
                    paras: Vec::new(),
                });
            }
            "closeTableCell" => {
                self.close_para();
                if let (Some(cell), Some(t)) = (self.cell.take(), &mut self.table) {
                    t.cells.push(cell);
                }
            }
            "endTableObject" => self.end_table(),
            "openParagraph" | "openListElement" => {
                self.close_para();
                self.para = Some(para_style(&p));
            }
            "closeParagraph" | "closeListElement" => self.close_para(),
            "openSpan" => self.span = Some(Rc::new(span_style(&p))),
            "closeSpan" => {}
            "insertText" => {
                let text: String = ev.t.as_deref().unwrap_or("").chars().filter(|c| *c != '\r' && *c != '\n').collect();
                let text = text.replace(['\u{000B}', '\u{2028}'], " ");
                self.push(|s| Item::Text(s, text.clone()), !ev.t.as_deref().unwrap_or("").is_empty());
            }
            "insertSpace" => self.push(|s| Item::Text(s, " ".into()), true),
            "insertTab" => self.push(Item::Tab, true),
            "insertLineBreak" => self.push(Item::Break, true),
            _ => {}
        }
    }

    fn push(&mut self, make: impl FnOnce(Rc<SpanStyle>) -> Item, keep: bool) {
        let style = self.span.clone().unwrap_or_default();
        let para = self.para.get_or_insert_with(Para::default);
        para.mark = Some(style.clone());
        if keep {
            let item = make(style);
            if let Item::Text(_, t) = &item {
                if t.is_empty() {
                    return;
                }
            }
            para.items.push(item);
        }
    }

    fn close_para(&mut self) {
        let Some(mut para) = self.para.take() else { return };
        if para.mark.is_none() {
            para.mark = self.span.clone();
        }
        if let Some(cell) = &mut self.cell {
            cell.paras.push(para);
        } else if let Some(tb) = &mut self.text_box {
            tb.paras.push(para);
        }
    }

    fn start_page(&mut self, p: &Props) {
        self.end_page();
        let width = p.len("svg:width").filter(|w| *w > 1.0).unwrap_or(612.0);
        let height = p.len("svg:height").filter(|h| *h > 1.0).unwrap_or(792.0);
        self.page = Some(PageOut {
            width,
            height,
            body: Vec::new(),
            keepouts: Vec::new(),
            text: String::new(),
            notes: Notes::default(),
            open_groups: 0,
        });
        if let Some(name) = p.str("librevenge:master-page-name") {
            if let Some(events) = self.masters.get(name).map(|e| {
                e.iter()
                    .map(|ev| Event {
                        e: ev.e.clone(),
                        p: ev.p.clone(),
                        t: ev.t.clone(),
                    })
                    .collect::<Vec<_>>()
            }) {
                for ev in events {
                    self.event(&ev);
                }
            }
        }
    }

    fn end_page(&mut self) {
        self.close_para();
        self.end_text();
        self.end_table();
        let Some(mut page) = self.page.take() else { return };
        if self.scan {
            return;
        }
        let chunks = std::mem::take(&mut page.body);
        let mut body = String::new();
        for (i, chunk) in chunks.into_iter().enumerate() {
            match chunk {
                Chunk::Svg(svg) => body.push_str(&svg),
                Chunk::Text(tb) => {
                    let keepouts: Vec<Keepout> =
                        page.keepouts.iter().filter(|(owner, _)| *owner > i).map(|(_, k)| *k).collect();
                    body.push_str(&self.lay_out_text(&tb, &keepouts, &mut page));
                }
            }
        }
        for _ in 0..page.open_groups {
            body.push_str("</g>\n");
        }
        let svg = format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" xmlns:xlink=\"http://www.w3.org/1999/xlink\" width=\"{w}\" height=\"{h}\" viewBox=\"0 0 {w} {h}\">\n<rect width=\"{w}\" height=\"{h}\" fill=\"#ffffff\"/>\n{body}</svg>\n",
            w = f(page.width),
            h = f(page.height),
        );
        let text = page.text.trim_end().to_owned();
        self.pages.push(Page {
            width: page.width,
            height: page.height,
            svg,
            text: if text.is_empty() { text } else { text + "\n" },
            notes: page.notes,
        });
    }

    fn open_group(&mut self, p: &Props) {
        let mut tag = String::from("<g");
        if let Some(clip) = p.str("svg:clip-path") {
            if let Some(d) = clip_path_points(clip) {
                let id = self.id("c");
                self.write(&format!("<clipPath id=\"{id}\"><path d=\"{d}\"/></clipPath>\n"));
                let _ = write!(tag, " clip-path=\"url(#{id})\"");
            }
        }
        tag.push_str(">\n");
        self.write(&tag);
        if let Some(page) = self.out() {
            page.open_groups += 1;
        }
    }

    fn close_group(&mut self) {
        if let Some(page) = self.out() {
            if page.open_groups > 0 {
                page.open_groups -= 1;
                page.write("</g>\n");
            }
        }
    }

    /// Fill and stroke attributes for the current style. `bbox` places
    /// gradients.
    fn paint_attrs(&mut self, closed: bool, defs: &mut String) -> (String, String) {
        let style = self.style.clone();
        let s = Props(&style);
        let fill = if !closed {
            "fill=\"none\"".to_owned()
        } else {
            match s.str("draw:fill").unwrap_or("none") {
                "solid" => {
                    let c = s.str("draw:fill-color").and_then(color).unwrap_or_else(|| "#ffffff".into());
                    let mut a = format!("fill=\"{c}\"");
                    if let Some(o) = s.str("draw:opacity").and_then(percent).filter(|o| *o < 0.999) {
                        let _ = write!(a, " fill-opacity=\"{}\"", f(o.clamp(0.0, 1.0)));
                    }
                    a
                }
                "gradient" => {
                    let id = self.id("g");
                    gradient_def(&s, &id, defs);
                    format!("fill=\"url(#{id})\"")
                }
                _ => "fill=\"none\"".to_owned(),
            }
        };
        let rule = if s.is("svg:fill-rule", "evenodd") { " fill-rule=\"evenodd\"" } else { "" };
        let stroke = match s.str("draw:stroke").unwrap_or("none") {
            "none" => "stroke=\"none\"".to_owned(),
            kind => {
                let c = s.str("svg:stroke-color").and_then(color).unwrap_or_else(|| "#000000".into());
                let w = s.len("svg:stroke-width").unwrap_or(0.75).max(0.0);
                if w <= 0.0 {
                    "stroke=\"none\"".to_owned()
                } else {
                    let mut a = format!("stroke=\"{c}\" stroke-width=\"{}\"", f(w.max(0.25)));
                    if let Some(o) = s.str("svg:stroke-opacity").and_then(percent).filter(|o| *o < 0.999) {
                        let _ = write!(a, " stroke-opacity=\"{}\"", f(o));
                    }
                    if let Some(cap) = s.str("svg:stroke-linecap") {
                        if matches!(cap, "butt" | "round" | "square") {
                            let _ = write!(a, " stroke-linecap=\"{cap}\"");
                        }
                    }
                    if let Some(join) = s.str("svg:stroke-linejoin") {
                        if matches!(join, "miter" | "round" | "bevel") {
                            let _ = write!(a, " stroke-linejoin=\"{join}\"");
                        }
                    }
                    if kind == "dash" {
                        if let Some(dash) = dash_array(&s, w) {
                            let _ = write!(a, " stroke-dasharray=\"{dash}\"");
                        }
                    }
                    a
                }
            }
        };
        (format!("{fill}{rule}"), stroke)
    }

    fn draw(&mut self, outline: Outline) {
        if self.scan {
            return;
        }
        let mut defs = String::new();
        let (fill, stroke) = self.paint_attrs(outline.closed, &mut defs);
        let style = self.style.clone();
        let s = Props(&style);
        let bitmap = outline.closed && s.is("draw:fill", "bitmap");
        let mut out = defs;
        // Shadow first, under the shape.
        if s.is("draw:shadow", "visible") {
            let dx = s.len("draw:shadow-offset-x").unwrap_or(2.0);
            let dy = s.len("draw:shadow-offset-y").unwrap_or(2.0);
            let c = s.str("draw:shadow-color").and_then(color).unwrap_or_else(|| "#808080".into());
            let o = s.str("draw:shadow-opacity").and_then(percent).unwrap_or(1.0).clamp(0.0, 1.0);
            let has_fill = !fill.starts_with("fill=\"none\"") || bitmap;
            let paint = if has_fill && outline.closed {
                format!("fill=\"{c}\" fill-opacity=\"{}\" stroke=\"none\"", f(o))
            } else {
                let w = s.len("svg:stroke-width").unwrap_or(0.75);
                format!("fill=\"none\" stroke=\"{c}\" stroke-opacity=\"{}\" stroke-width=\"{}\"", f(o), f(w))
            };
            let _ = writeln!(out, "<path transform=\"translate({} {})\" d=\"{}\" {paint}/>", f(dx), f(dy), outline.d);
        }
        if bitmap {
            out.push_str(&self.bitmap_fill(&s, &outline));
        }
        if !(fill.starts_with("fill=\"none\"") && stroke == "stroke=\"none\"") {
            let _ = writeln!(out, "<path d=\"{}\" {fill} {stroke}/>", outline.d);
        }
        self.write(&out);
    }

    /// A picture as a data URI the renderer can draw, converting it when its
    /// format needs that. `size` is the drawn size in points.
    fn picture_uri(&mut self, mime: &str, base64: &str, size: (f32, f32)) -> Option<String> {
        let px = (
            ((size.0 * PICTURE_SCALE).round() as u32).clamp(1, pictures::MAX_SIDE),
            ((size.1 * PICTURE_SCALE).round() as u32).clamp(1, pictures::MAX_SIDE),
        );
        let key = (hash(base64), px.0, px.1);
        if let Some(hit) = self.converted.get(&key) {
            return hit.clone();
        }
        let uri = B64.decode(base64.trim().as_bytes()).ok().and_then(|bytes| {
            match pictures::sniff(&bytes, pictures::kind_of(mime)) {
                (pictures::Kind::Native, real) => Some(format!("data:{real};base64,{}", base64.trim())),
                (pictures::Kind::Unsupported, _) => None,
                (kind, _) => pictures::to_png(&bytes, kind, px).map(|png| format!("data:image/png;base64,{}", B64.encode(png))),
            }
        });
        self.converted.insert(key, uri.clone());
        uri
    }

    fn note_missing_picture(&mut self) {
        if let Some(page) = self.out() {
            page.notes.missing_pictures += 1;
        }
    }

    fn bitmap_fill(&mut self, s: &Props, outline: &Outline) -> String {
        let (Some(mime), Some(data)) = (s.str("librevenge:mime-type"), s.str("draw:fill-image")) else {
            return String::new();
        };
        let Some(bbox) = BBox::of(&outline.points) else { return String::new() };
        // A rotated picture: its own size is the length of the outline's
        // sides, not its bounding box.
        let rotate = s.num("librevenge:rotate").unwrap_or(0.0);
        let (w, h) = if rotate.abs() > 0.01 && outline.points.len() >= 4 {
            let d = |a: (f32, f32), b: (f32, f32)| ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt();
            (d(outline.points[0], outline.points[1]), d(outline.points[1], outline.points[2]))
        } else {
            (bbox.w(), bbox.h())
        };
        if w < 0.01 || h < 0.01 {
            return String::new();
        }
        if let Some(page) = self.out() {
            page.keep_clear(bbox.x0, bbox.y0, bbox.x1, bbox.y1);
        }
        let Some(uri) = self.picture_uri(mime, data, (w, h)) else {
            self.note_missing_picture();
            return String::new();
        };
        let clip = self.id("c");
        let (cx, cy) = ((bbox.x0 + bbox.x1) / 2.0, (bbox.y0 + bbox.y1) / 2.0);
        let transform = if rotate.abs() > 0.01 {
            format!(" transform=\"rotate({} {} {})\"", f(-rotate), f(cx), f(cy))
        } else {
            String::new()
        };
        // libmspub marks stretched pictures; textures and patterns repeat.
        if s.is("style:repeat", "stretch") {
            format!(
                "<clipPath id=\"{clip}\"><path d=\"{}\"/></clipPath>\n<g clip-path=\"url(#{clip})\"><image x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" preserveAspectRatio=\"none\"{transform} xlink:href=\"{uri}\"/></g>\n",
                outline.d,
                f(cx - w / 2.0),
                f(cy - h / 2.0),
                f(w),
                f(h)
            )
        } else {
            // A texture: tiled at the picture's own size (96 dpi).
            let (tw, th) = picture_size_pt(&uri).unwrap_or((32.0, 32.0));
            let pat = self.id("p");
            format!(
                "<pattern id=\"{pat}\" patternUnits=\"userSpaceOnUse\" x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\"><image width=\"{}\" height=\"{}\" preserveAspectRatio=\"none\" xlink:href=\"{uri}\"/></pattern>\n<path d=\"{}\" fill=\"url(#{pat})\"/>\n",
                f(bbox.x0),
                f(bbox.y0),
                f(tw),
                f(th),
                f(tw),
                f(th),
                outline.d
            )
        }
    }

    fn graphic(&mut self, p: &Props) {
        if self.scan {
            return;
        }
        let (Some(x), Some(y), Some(w), Some(h)) = (p.len("svg:x"), p.len("svg:y"), p.len("svg:width"), p.len("svg:height")) else {
            return;
        };
        if let Some(page) = self.out() {
            page.keep_clear(x, y, x + w, y + h);
        }
        let (Some(mime), Some(data)) = (p.str("librevenge:mime-type"), p.str("office:binary-data")) else {
            return;
        };
        if w < 0.01 || h < 0.01 {
            return;
        }
        let Some(uri) = self.picture_uri(mime, data, (w, h)) else {
            self.note_missing_picture();
            return;
        };
        let rotate = p.num("librevenge:rotate").unwrap_or(0.0);
        let transform = if rotate.abs() > 0.01 {
            format!(" transform=\"rotate({} {} {})\"", f(-rotate), f(x + w / 2.0), f(y + h / 2.0))
        } else {
            String::new()
        };
        let out = format!(
            "<image x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" preserveAspectRatio=\"none\"{transform} xlink:href=\"{uri}\"/>\n",
            f(x),
            f(y),
            f(w),
            f(h)
        );
        self.write(&out);
    }

    fn start_text(&mut self, p: &Props) {
        self.close_para();
        self.end_text();
        let pad = |k: &str| p.len(k).unwrap_or(0.0).max(0.0);
        self.text_box = Some(TextBox {
            x: p.len("svg:x").unwrap_or(0.0),
            y: p.len("svg:y").unwrap_or(0.0),
            w: p.len("svg:width").unwrap_or(0.0).max(1.0),
            h: p.len("svg:height").unwrap_or(0.0).max(1.0),
            pad: [pad("fo:padding-left"), pad("fo:padding-top"), pad("fo:padding-right"), pad("fo:padding-bottom")],
            valign: match p.str("draw:textarea-vertical-align") {
                Some("middle") => VAlign::Middle,
                Some("bottom") => VAlign::Bottom,
                _ => VAlign::Top,
            },
            columns: p.num("fo:column-count").map_or(1, |c| (c.max(1.0) as usize).min(20)),
            gap: p.len("fo:column-gap").unwrap_or(0.0).max(0.0),
            rotate: p.num("librevenge:rotate").unwrap_or(0.0),
            paras: Vec::new(),
        });
    }

    fn end_text(&mut self) {
        self.close_para();
        let Some(tb) = self.text_box.take() else { return };
        let text = paras_text(&tb.paras);
        if self.scan {
            *self.story_counts.entry(hash(&text)).or_default() += 1;
            return;
        }
        if let Some(page) = self.out() {
            if !text.trim().is_empty() && tb.rotate.abs() < 0.01 {
                page.keep_clear(tb.x, tb.y, tb.x + tb.w, tb.y + tb.h);
            }
            page.body.push(Chunk::Text(Box::new(tb)));
        }
    }

    /// Lays out a text box of `page`, keeping clear of `keepouts`.
    fn lay_out_text(&mut self, tb: &TextBox, keepouts: &[Keepout], page: &mut PageOut) -> String {
        let inner_w = (tb.w - tb.pad[0] - tb.pad[2]).max(1.0);
        let inner_h = (tb.h - tb.pad[1] - tb.pad[3]).max(1.0);
        let frame = Frame {
            x: tb.x + tb.pad[0],
            y: tb.y + tb.pad[1],
            width: inner_w,
            height: inner_h,
            columns: tb.columns,
            gap: tb.gap,
        };
        // Rotated boxes are laid out unrotated: objects do not push them.
        let keepouts = if tb.rotate.abs() < 0.01 { keepouts } else { &[] };
        // Linked text boxes: libmspub gives every box of a chain the whole
        // story, so a box whose text matches an earlier one that ran out of
        // room carries on where that one stopped.
        let text = paras_text(&tb.paras);
        let key = hash(&text);
        let seen = self.stories.get(&key).copied();
        let from = match seen {
            Some(Some(cursor)) => cursor,
            // The whole story already fitted in an earlier box: a long story
            // repeated is a chain with nothing left for this box; a short one
            // (a running header) is shown again.
            Some(None) if text.chars().count() > 300 => return String::new(),
            _ => Cursor::default(),
        };
        let fit = Fit::Clip(tb.pad[3] + 2.0);
        let mut laid = textlayout::layout(&tb.paras, frame, tb.valign, self.fonts, from, fit, keepouts, 1.0);
        let in_chain = self.story_counts.get(&key).copied().unwrap_or(1) > 1;
        if laid.end.is_some_and(|end| end.piece > 0) && !in_chain {
            // A box of its own cut off in mid-paragraph: Publisher showed
            // that paragraph whole, so our stand-in fonts or line breaks are
            // larger. Shrink the text until it fits rather than hide part of
            // it. (Whole paragraphs past the end are left hidden, as in
            // Publisher: they are often leftovers.)
            let mut shrink = 0.95;
            while shrink >= 0.595 {
                let attempt = textlayout::layout(&tb.paras, frame, tb.valign, self.fonts, from, fit, keepouts, shrink);
                let fits = attempt.end.is_none();
                laid = attempt;
                if fits {
                    break;
                }
                shrink -= 0.05;
            }
        }
        self.stories.insert(key, laid.end);
        let centre = (tb.x + tb.w / 2.0, tb.y + tb.h / 2.0);
        let svg = runs_svg(&laid.runs, tb.rotate, centre);
        if seen.is_none() && !text.trim().is_empty() {
            page.text.push_str(&text);
            page.text.push('\n');
        }
        if laid.overflow {
            page.notes.overflowing_boxes += 1;
        }
        for fam in laid.substituted {
            if !page.notes.substituted_fonts.contains(&fam) {
                page.notes.substituted_fonts.push(fam);
            }
        }
        svg
    }

    fn start_table(&mut self, p: &Props) {
        self.close_para();
        self.end_text();
        self.end_table();
        let columns = p
            .vec("librevenge:table-columns")
            .into_iter()
            .map(|c| Props(c).len("style:column-width").unwrap_or(36.0).max(0.0))
            .collect();
        self.table = Some(Table {
            x: p.len("svg:x").unwrap_or(0.0),
            y: p.len("svg:y").unwrap_or(0.0),
            w: p.len("svg:width").unwrap_or(0.0),
            h: p.len("svg:height").unwrap_or(0.0),
            rotate: p.num("librevenge:rotate").unwrap_or(0.0),
            columns,
            rows: Vec::new(),
            cells: Vec::new(),
        });
    }

    fn end_table(&mut self) {
        self.close_para();
        if let Some(cell) = self.cell.take() {
            if let Some(t) = &mut self.table {
                t.cells.push(cell);
            }
        }
        let Some(mut t) = self.table.take() else { return };
        let cols = t.columns.len().max(t.cells.iter().map(|c| c.col + c.col_span).max().unwrap_or(0));
        if t.columns.len() < cols {
            let each = if cols > 0 { t.w / cols as f32 } else { 0.0 };
            t.columns.resize(cols, each);
        }
        let rows = t.rows.len().max(t.cells.iter().map(|c| c.row + c.row_span).max().unwrap_or(0));
        t.rows.resize(rows, 0.0);
        // Scale the given column widths to the table's width when they
        // disagree (they are stored separately in the file).
        let sum: f32 = t.columns.iter().sum();
        if t.w > 1.0 && sum > 1.0 && (sum - t.w).abs() > 1.0 {
            let k = t.w / sum;
            for c in &mut t.columns {
                *c *= k;
            }
        }
        // Rows grow to fit their text.
        let pad = 0.04 * 72.0;
        let mut laid_cells = Vec::new();
        for cell in &t.cells {
            let w: f32 = t.columns[cell.col..(cell.col + cell.col_span).min(t.columns.len())].iter().sum();
            let frame = Frame {
                x: 0.0,
                y: 0.0,
                width: (w - 2.0 * pad).max(1.0),
                height: 100_000.0,
                columns: 1,
                gap: 0.0,
            };
            let laid = textlayout::layout(&cell.paras, frame, VAlign::Top, self.fonts, Cursor::default(), Fit::Grow, &[], 1.0);
            if cell.row_span == 1 && cell.row < t.rows.len() {
                t.rows[cell.row] = t.rows[cell.row].max(laid.height + 2.0 * pad);
            }
            laid_cells.push(laid);
        }
        let col_x: Vec<f32> = std::iter::once(0.0)
            .chain(t.columns.iter().scan(0.0, |acc, w| {
                *acc += w;
                Some(*acc)
            }))
            .collect();
        let row_y: Vec<f32> = std::iter::once(0.0)
            .chain(t.rows.iter().scan(0.0, |acc, h| {
                *acc += h;
                Some(*acc)
            }))
            .collect();
        let mut runs = Vec::new();
        let mut text = String::new();
        let mut last_row = None;
        for (cell, laid) in t.cells.iter().zip(laid_cells) {
            let dx = t.x + col_x.get(cell.col).copied().unwrap_or(0.0) + pad;
            let dy = t.y + row_y.get(cell.row).copied().unwrap_or(0.0) + pad;
            for mut run in laid.runs {
                run.x += dx;
                run.y += dy;
                runs.push(run);
            }
            if last_row.is_some_and(|r| r != cell.row) {
                text.push('\n');
            } else if last_row.is_some() {
                text.push('\t');
            }
            last_row = Some(cell.row);
            text.push_str(paras_text(&cell.paras).trim_end_matches('\n').replace('\n', " ").as_str());
        }
        let centre = (t.x + t.w / 2.0, t.y + t.h / 2.0);
        let svg = runs_svg(&runs, t.rotate, centre);
        if let Some(page) = self.out() {
            page.keep_clear(t.x, t.y, t.x + t.w, t.y + t.h);
            page.write(&svg);
            if !text.trim().is_empty() {
                page.text.push_str(&text);
                page.text.push_str("\n\n");
            }
        }
    }
}

fn paras_text(paras: &[Para]) -> String {
    let mut out = String::new();
    for p in paras {
        out.push_str(p.plain_text().trim_end());
        out.push('\n');
    }
    out
}

/// `svg:clip-path` from libmspub: "M x y L x y ... Z" in inches.
fn clip_path_points(clip: &str) -> Option<String> {
    let mut out = String::new();
    let mut tokens = clip.split_whitespace();
    while let Some(t) = tokens.next() {
        match t {
            "M" | "L" => {
                let x: f32 = tokens.next()?.parse().ok()?;
                let y: f32 = tokens.next()?.parse().ok()?;
                let _ = write!(out, "{t}{} {} ", f(x * 72.0), f(y * 72.0));
            }
            "Z" => out.push('Z'),
            _ => return None,
        }
    }
    (!out.is_empty()).then_some(out)
}

fn dash_array(s: &Props, width: f32) -> Option<String> {
    let dist = s.len("draw:distance").filter(|d| *d > 0.0).unwrap_or(width * 2.0);
    let mut parts = Vec::new();
    for i in 1..=2 {
        let count = s.num(&format!("draw:dots{i}")).unwrap_or(0.0) as usize;
        let len = s.len(&format!("draw:dots{i}-length")).filter(|l| *l > 0.0).unwrap_or(width);
        for _ in 0..count.min(10) {
            parts.push(f(len));
            parts.push(f(dist));
        }
    }
    (!parts.is_empty()).then(|| parts.join(" "))
}

fn gradient_def(s: &Props, id: &str, defs: &mut String) {
    let mut stops: Vec<(f32, String, f32)> = s
        .vec("svg:linearGradient")
        .into_iter()
        .filter_map(|stop| {
            let p = Props(stop);
            Some((
                p.str("svg:offset").and_then(percent).unwrap_or(0.0).clamp(0.0, 1.0),
                p.str("svg:stop-color").and_then(color)?,
                p.str("svg:stop-opacity").and_then(percent).unwrap_or(1.0).clamp(0.0, 1.0),
            ))
        })
        .collect();
    if stops.is_empty() {
        let c = s.str("draw:fill-color").and_then(color).unwrap_or_else(|| "#ffffff".into());
        stops.push((0.0, c.clone(), 1.0));
        stops.push((1.0, c, 1.0));
    }
    stops.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut stop_svg = String::new();
    for (o, c, a) in &stops {
        let _ = write!(stop_svg, "<stop offset=\"{}\" stop-color=\"{c}\" stop-opacity=\"{}\"/>", f(*o), f(*a));
    }
    match s.str("libmspub:shade") {
        Some("center") | Some("shape") => {
            let (cx, cy) = match s.str("libmspub:shade-ref-point") {
                Some("top-left") => (0.0, 0.0),
                Some("top-right") => (1.0, 0.0),
                Some("bottom-left") => (0.0, 1.0),
                Some("bottom-right") => (1.0, 1.0),
                _ => (0.5, 0.5),
            };
            let r = if (cx, cy) == (0.5, 0.5) { 0.71 } else { 1.42 };
            let _ = writeln!(
                defs,
                "<radialGradient id=\"{id}\" cx=\"{cx}\" cy=\"{cy}\" r=\"{r}\" fx=\"{cx}\" fy=\"{cy}\">{stop_svg}</radialGradient>"
            );
        }
        _ => {
            // ODF angle: 0 runs top to bottom; positive turns counter-clockwise.
            let a = s.num("draw:angle").unwrap_or(0.0).to_radians();
            let (dx, dy) = (-a.sin() * 0.5, a.cos() * 0.5);
            let _ = writeln!(
                defs,
                "<linearGradient id=\"{id}\" x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\">{stop_svg}</linearGradient>",
                f(0.5 - dx),
                f(0.5 - dy),
                f(0.5 + dx),
                f(0.5 + dy)
            );
        }
    }
}

/// Size in points of a picture held in a data URI (at 96 dpi).
fn picture_size_pt(uri: &str) -> Option<(f32, f32)> {
    let data = uri.split_once(";base64,")?.1;
    let bytes = B64.decode(data.as_bytes()).ok()?;
    let reader = image::ImageReader::new(std::io::Cursor::new(bytes)).with_guessed_format().ok()?;
    let (w, h) = reader.into_dimensions().ok()?;
    Some((w as f32 * 0.75, h as f32 * 0.75))
}

fn runs_svg(runs: &[textlayout::Run], rotate: f32, centre: (f32, f32)) -> String {
    if runs.is_empty() {
        return String::new();
    }
    let mut out = String::new();
    let rotated = rotate.abs() > 0.01;
    if rotated {
        let _ = writeln!(out, "<g transform=\"rotate({} {} {})\">", f(-rotate), f(centre.0), f(centre.1));
    }
    for run in runs {
        let text = run.text.trim_end_matches(' ');
        if text.is_empty() {
            continue;
        }
        let st = &run.style;
        let mut attrs = format!(
            "x=\"{}\" y=\"{}\" font-family=\"'{}'\" font-size=\"{}\"",
            f(run.x),
            f(run.y),
            esc(&run.face.family),
            f(run.size)
        );
        if st.bold {
            attrs.push_str(" font-weight=\"bold\"");
        }
        let k = run.face.stretch;
        if (k - 1.0).abs() > 0.001 {
            // A stand-in for a condensed font, narrowed to its width.
            let _ = write!(attrs, " transform=\"matrix({} 0 0 1 {} 0)\"", f(k), f(run.x * (1.0 - k)));
        }
        if st.italic {
            attrs.push_str(" font-style=\"italic\"");
        }
        if st.shadow {
            let _ = writeln!(
                out,
                "<g transform=\"translate({} {})\"><text {attrs} fill=\"#a0a0a0\" xml:space=\"preserve\">{}</text></g>",
                f(run.size * 0.06),
                f(run.size * 0.06),
                esc(text)
            );
        }
        let paint = if st.outline {
            format!("fill=\"none\" stroke=\"{}\" stroke-width=\"{}\"", st.color, f(run.size * 0.03))
        } else {
            format!("fill=\"{}\"", st.color)
        };
        let _ = writeln!(out, "<text {attrs} {paint} xml:space=\"preserve\">{}</text>", esc(text));
        let m = run.metrics;
        let thick = (m.underline_thickness * run.size).max(0.4);
        let width = run.width.max(0.0);
        if st.underline {
            let y = run.y - m.underline_pos * run.size;
            let _ = writeln!(out, "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" fill=\"{}\"/>", f(run.x), f(y), f(width), f(thick), st.color);
            if st.double_underline {
                let _ = writeln!(
                    out,
                    "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" fill=\"{}\"/>",
                    f(run.x),
                    f(y + thick * 2.0),
                    f(width),
                    f(thick),
                    st.color
                );
            }
        }
        if st.strike {
            let y = run.y - m.strike_pos * run.size;
            let _ = writeln!(out, "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" fill=\"{}\"/>", f(run.x), f(y), f(width), f(thick), st.color);
        }
    }
    if rotated {
        out.push_str("</g>\n");
    }
    out
}

pub fn from_events(json: &str, fonts: &Fonts) -> Result<Document, String> {
    let events: Vec<Event> = serde_json::from_str(json).map_err(|e| e.to_string())?;
    let mut scan = Walker::new(fonts);
    scan.scan = true;
    for ev in &events {
        scan.event(ev);
    }
    scan.end_page();
    let mut walker = Walker::new(fonts);
    walker.story_counts = scan.story_counts;
    for ev in &events {
        walker.event(ev);
    }
    walker.end_page();
    Ok(Document { pages: walker.pages })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_librevenge_lengths_and_numbers() {
        assert_eq!(length_pt("1in"), Some(72.0));
        assert_eq!(length_pt("12pt"), Some(12.0));
        assert_eq!(length_pt("240*"), Some(12.0));
        assert_eq!(length_pt("0.5"), Some(36.0));
        assert_eq!(length_pt("x"), None);
        assert_eq!(number("-90.0000in"), Some(-90.0));
        assert_eq!(number("45"), Some(45.0));
        assert_eq!(percent("125.0000%"), Some(1.25));
        assert_eq!(percent("12pt"), None);
        assert_eq!(color("#00FF7f").as_deref(), Some("#00ff7f"));
        assert_eq!(color("red"), None);
    }

    #[test]
    fn escapes_text_for_svg() {
        assert_eq!(esc("a < b & \"c\""), "a &lt; b &amp; &quot;c&quot;");
        assert_eq!(esc("bell\u{7}"), "bell");
        assert_eq!(f(1.5000), "1.5");
        assert_eq!(f(-0.0001), "0");
        assert_eq!(f(2.0), "2");
    }

    #[test]
    fn clip_paths_are_converted_from_inches() {
        assert_eq!(clip_path_points("M 1.000000 0.500000 L 2 1 Z").as_deref(), Some("M72 36 L144 72 Z"));
        assert_eq!(clip_path_points("Q 1 2"), None);
    }

    #[test]
    fn dashes_follow_the_dot_counts() {
        let mut m = Map::new();
        m.insert("draw:dots1".into(), Value::String("2".into()));
        m.insert("draw:dots1-length".into(), Value::String("0.0417in".into()));
        m.insert("draw:distance".into(), Value::String("0.0278in".into()));
        let dash = dash_array(&Props(&m), 1.0).unwrap();
        assert_eq!(dash, "3.002 2.002 3.002 2.002");
    }

    fn sample(name: &str) -> Document {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/samples").join(name);
        open(&path, &Fonts::default()).unwrap_or_else(|e| panic!("{name}: {e}"))
    }

    #[test]
    fn opens_publisher_2003_samples_with_their_text() {
        let doc = sample("Sample.pub");
        assert_eq!(doc.pages.len(), 2);
        assert!((doc.pages[0].width - 595.28).abs() < 0.5, "A4 width");
        assert!(doc.pages[0].text.contains("This is some text on the first page"));
        assert!(doc.pages[1].text.contains("P2 table left\tP2 table right"));
        assert!(doc.pages[0].svg.contains("font-family=\"'Times New Roman'\""));
    }

    #[test]
    fn opens_publisher_98_and_2000_samples() {
        for name in ["Sample98.pub", "Sample2000.pub"] {
            let doc = sample(name);
            assert_eq!(doc.pages.len(), 3, "{name}");
            assert!(doc.text().contains("This is some text on the first page"), "{name}");
        }
    }

    #[test]
    fn opens_a_newsletter_with_pictures() {
        let doc = sample("SampleNewsletter.pub");
        assert!(doc.pages.len() >= 4);
        let pictures: usize = doc.pages.iter().map(|p| p.svg.matches("<image").count()).sum();
        assert!(pictures > 0);
        let missing: usize = doc.pages.iter().map(|p| p.notes.missing_pictures).sum();
        assert_eq!(missing, 0);
    }

    #[test]
    fn rejects_other_files() {
        assert_eq!(from_bytes(b"not a publication", &Fonts::default()).unwrap_err(), OpenError::NotPublisher);
    }
}
