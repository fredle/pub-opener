//! Lays out the text of a text box or table cell: wraps paragraphs into
//! lines with real font metrics, flows them through columns, aligns them and
//! returns positioned runs for the SVG writer.
//!
//! All lengths are in points.

use std::rc::Rc;

use crate::fonts::{Fonts, Resolved, VMetrics};

/// Default tab stops, every half inch.
const TAB_STOP: f32 = 36.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Align {
    #[default]
    Left,
    Center,
    Right,
    Justify,
}

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub enum LineHeight {
    /// The font's own line spacing.
    #[default]
    Single,
    /// A multiple of single spacing (1.0 is single).
    Multiple(f32),
    /// Exactly this many points.
    Exact(f32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Caps {
    #[default]
    Normal,
    Upper,
    Small,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SpanStyle {
    pub family: String,
    pub size: f32,
    pub bold: bool,
    pub italic: bool,
    /// `#rrggbb`
    pub color: String,
    pub underline: bool,
    pub double_underline: bool,
    pub strike: bool,
    /// Baseline shift as a fraction of the size (+ up, - down), and the size
    /// factor that goes with it (super- and subscript).
    pub shift: f32,
    pub scale: f32,
    pub caps: Caps,
    pub outline: bool,
    pub shadow: bool,
}

impl Default for SpanStyle {
    fn default() -> Self {
        Self {
            family: "Times New Roman".into(),
            size: 10.0,
            bold: false,
            italic: false,
            color: "#000000".into(),
            underline: false,
            double_underline: false,
            strike: false,
            shift: 0.0,
            scale: 1.0,
            caps: Caps::Normal,
            outline: false,
            shadow: false,
        }
    }
}

#[derive(Clone, Debug)]
pub enum Item {
    Text(Rc<SpanStyle>, String),
    Tab(Rc<SpanStyle>),
    Break(Rc<SpanStyle>),
}

#[derive(Clone, Debug, Default)]
pub struct Para {
    pub align: Align,
    pub margin_left: f32,
    pub margin_right: f32,
    pub space_before: f32,
    pub space_after: f32,
    /// First-line indent (negative for a hanging indent).
    pub indent: f32,
    pub line: LineHeight,
    pub items: Vec<Item>,
    /// Style of the paragraph mark: sets the height of an empty paragraph.
    pub mark: Option<Rc<SpanStyle>>,
}

impl Para {
    /// The paragraph's text, as one line.
    pub fn plain_text(&self) -> String {
        let mut out = String::new();
        for item in &self.items {
            match item {
                Item::Text(style, t) => out.push_str(&transform_case(t, style.caps)),
                Item::Tab(_) => out.push('\t'),
                Item::Break(_) => out.push('\n'),
            }
        }
        out
    }
}

/// Where the text goes.
#[derive(Clone, Copy, Debug, Default)]
pub struct Frame {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub columns: usize,
    pub gap: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum VAlign {
    #[default]
    Top,
    Middle,
    Bottom,
}

/// A position in a list of paragraphs: paragraph and piece (word or space)
/// within it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Cursor {
    pub para: usize,
    pub piece: usize,
}

/// A piece of text at a position, in one style.
#[derive(Clone, Debug)]
pub struct Run {
    pub x: f32,
    /// Baseline.
    pub y: f32,
    pub text: String,
    pub width: f32,
    pub style: Rc<SpanStyle>,
    pub face: Resolved,
    /// Effective font size (after super/subscript scaling).
    pub size: f32,
    pub metrics: VMetrics,
}

#[derive(Clone, Debug, Default)]
pub struct Laid {
    pub runs: Vec<Run>,
    /// Bottom of the last line, relative to the frame top.
    pub height: f32,
    /// True when text ran past the bottom of the last column.
    pub overflow: bool,
    /// Where the text that did not fit starts (for the next box of a chain).
    pub end: Option<Cursor>,
    /// Families that were not installed and drawn with a stand-in.
    pub substituted: Vec<String>,
}

pub fn transform_case(text: &str, caps: Caps) -> String {
    match caps {
        Caps::Normal => text.to_owned(),
        Caps::Upper | Caps::Small => text.to_uppercase(),
    }
}

fn is_cjk(c: char) -> bool {
    matches!(c as u32,
        0x2E80..=0x9FFF | 0xAC00..=0xD7AF | 0xF900..=0xFAFF | 0xFF00..=0xFFEF | 0x20000..=0x2FFFF)
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Kind {
    Word,
    Space,
    Tab,
    Break,
}

#[derive(Clone, Debug)]
struct Piece {
    /// Position in its paragraph's pieces.
    index: usize,
    kind: Kind,
    text: String,
    width: f32,
    style: Rc<SpanStyle>,
    face: Resolved,
    /// Drawn size (after super/subscript scaling).
    size: f32,
    /// Size the line height is measured from.
    line_size: f32,
    metrics: VMetrics,
}

/// Splits text into words and spaces; a line may break after a space or a
/// hyphen and between East Asian characters.
pub fn tokens(text: &str) -> Vec<(bool, String)> {
    let mut out: Vec<(bool, String)> = Vec::new();
    let mut cur = String::new();
    let mut cur_space = false;
    for c in text.chars() {
        let space = c == ' ' || c == '\u{3000}';
        if !cur.is_empty() && (space != cur_space || is_cjk(c) || (!space && cur.ends_with(|p: char| is_cjk(p)))) {
            out.push((cur_space, std::mem::take(&mut cur)));
        }
        cur_space = space;
        cur.push(c);
        if !space && c == '-' {
            out.push((false, std::mem::take(&mut cur)));
        }
    }
    if !cur.is_empty() {
        out.push((cur_space, cur));
    }
    out
}

struct Measurer<'a> {
    fonts: &'a Fonts,
    substituted: Vec<String>,
    /// Shrink-to-fit factor applied to every font size.
    shrink: f32,
}

impl Measurer<'_> {
    fn face(&mut self, style: &SpanStyle) -> Option<(Resolved, VMetrics)> {
        let face = self.fonts.resolve(&style.family, style.bold, style.italic)?;
        if face.substituted && !self.substituted.contains(&style.family) && !style.family.is_empty() {
            self.substituted.push(style.family.clone());
        }
        let metrics = self.fonts.metrics(face.id);
        Some((face, metrics))
    }

    fn pieces(&mut self, para: &Para) -> Vec<Piece> {
        let mut out = Vec::new();
        for item in &para.items {
            let style = match item {
                Item::Text(s, _) | Item::Tab(s) | Item::Break(s) => s.clone(),
            };
            let Some((face, metrics)) = self.face(&style) else { continue };
            let line_size = style.size * self.shrink;
            let size = line_size * style.scale;
            match item {
                Item::Text(_, text) => {
                    for (space, t) in tokens(text) {
                        let shown = transform_case(&t, style.caps);
                        let width = {
                            self.fonts.width(face.id, &shown, size)
                        } * face.stretch;
                        out.push(Piece {
                            index: out.len(),
                            kind: if space { Kind::Space } else { Kind::Word },
                            text: shown,
                            width,
                            style: style.clone(),
                            face: face.clone(),
                            size,
                            line_size,
                            metrics,
                        });
                    }
                }
                Item::Tab(_) | Item::Break(_) => out.push(Piece {
                    index: out.len(),
                    kind: if matches!(item, Item::Tab(_)) { Kind::Tab } else { Kind::Break },
                    text: String::new(),
                    width: 0.0,
                    style: style.clone(),
                    face,
                    size,
                    line_size,
                    metrics,
                }),
            }
        }
        out
    }
}

/// Splits a word too long for any line into pieces that fit.
fn split_long(piece: &Piece, max: f32, fonts: &Fonts) -> Vec<Piece> {
    let mut out = Vec::new();
    let mut cur = String::new();
    for c in piece.text.chars() {
        let mut next = cur.clone();
        next.push(c);
        let k = piece.face.stretch;
        if !cur.is_empty() && fonts.width(piece.face.id, &next, piece.size) * k > max {
            let width = fonts.width(piece.face.id, &cur, piece.size) * k;
            out.push(Piece {
                text: std::mem::take(&mut cur),
                width,
                ..piece.clone()
            });
            cur.push(c);
        } else {
            cur = next;
        }
    }
    if !cur.is_empty() {
        let width = fonts.width(piece.face.id, &cur, piece.size) * piece.face.stretch;
        out.push(Piece {
            text: cur,
            width,
            ..piece.clone()
        });
    }
    out
}

struct Line {
    pieces: Vec<(f32, Piece)>,
    /// Width up to the end of the last non-space piece.
    width: f32,
    first: bool,
    /// Last line of its paragraph, or ended by a manual line break.
    last: bool,
}

/// Line height parts of the pieces (ascent, descent, gap), or of the
/// paragraph mark for an empty line.
fn line_metrics<'a>(pieces: impl Iterator<Item = &'a Piece>, mark: Option<(f32, VMetrics)>) -> (f32, f32, f32) {
    let mut asc: f32 = 0.0;
    let mut desc: f32 = 0.0;
    let mut gap: f32 = 0.0;
    let mut any = false;
    for p in pieces {
        let size = p.line_size;
        asc = asc.max(p.metrics.ascent * size);
        desc = desc.max(p.metrics.descent * size);
        gap = gap.max(p.metrics.gap * size);
        any = true;
    }
    if !any {
        if let Some((size, m)) = mark {
            asc = m.ascent * size;
            desc = m.descent * size;
            gap = m.gap * size;
        } else {
            asc = 9.0;
            desc = 2.2;
        }
    }
    (asc, desc, gap)
}

/// Hands out the lines of one paragraph, each fitted to the width the
/// caller has at that height (text can wrap around other objects).
struct Breaker<'f> {
    queue: std::collections::VecDeque<Piece>,
    fonts: &'f Fonts,
    indent: f32,
    first: bool,
    done: bool,
    /// Index of the piece the next line starts at.
    next_start: usize,
    end: usize,
}

impl<'f> Breaker<'f> {
    fn new(pieces: Vec<Piece>, indent: f32, first: bool, fonts: &'f Fonts) -> Self {
        let next_start = pieces.first().map_or(0, |p| p.index);
        let end = pieces.last().map_or(0, |p| p.index + 1);
        Self {
            queue: pieces.into(),
            fonts,
            indent,
            first,
            done: false,
            next_start,
            end,
        }
    }

    /// The pieces the next line will most likely hold, for its height.
    fn upcoming(&self) -> impl Iterator<Item = &Piece> {
        self.queue.iter().take_while(|p| p.kind != Kind::Break).take(12)
    }

    fn next_line(&mut self, width: f32) -> Option<Line> {
        if self.done {
            return None;
        }
        let first = self.first;
        let indent = if first { self.indent } else { 0.0 };
        let limit = (width - indent).max(1.0);
        let mut cur: Vec<(f32, Piece)> = Vec::new();
        let mut x = 0.0f32;
        let mut content_w = 0.0f32;
        let mut last = true;
        let mut next_start = self.end;
        let mut finished_queue = true;
        while let Some(piece) = self.queue.pop_front() {
            match piece.kind {
                Kind::Break => {
                    next_start = piece.index + 1;
                    finished_queue = false;
                    break;
                }
                Kind::Tab => {
                    let abs = x + indent;
                    // A hanging indent is also the first tab stop.
                    let next = if first && self.indent < 0.0 && abs < 0.0 {
                        0.0
                    } else {
                        ((abs / TAB_STOP).floor() + 1.0) * TAB_STOP
                    } - indent;
                    let tab_w = (next - x).max(0.0);
                    if x + tab_w > limit && !cur.is_empty() {
                        next_start = piece.index;
                        self.queue.push_front(piece);
                        last = false;
                        finished_queue = false;
                        break;
                    }
                    cur.push((x, Piece { width: tab_w, ..piece }));
                    x += tab_w;
                    content_w = x;
                }
                Kind::Space => {
                    cur.push((x, piece.clone()));
                    x += piece.width;
                }
                Kind::Word => {
                    if x + piece.width > limit + 0.01 {
                        if cur.iter().any(|(_, p)| p.kind != Kind::Space) {
                            next_start = piece.index;
                            self.queue.push_front(piece);
                            last = false;
                            finished_queue = false;
                            break;
                        }
                        if piece.width > limit && piece.text.chars().count() > 1 {
                            let parts = split_long(&piece, limit - x, self.fonts);
                            if parts.len() > 1 {
                                let mut parts = parts.into_iter();
                                let head = parts.next().unwrap();
                                for p in parts.rev() {
                                    self.queue.push_front(p);
                                }
                                cur.push((x, head.clone()));
                                content_w = x + head.width;
                                next_start = piece.index;
                                last = false;
                                finished_queue = false;
                                break;
                            }
                        }
                    }
                    cur.push((x, piece.clone()));
                    x += piece.width;
                    content_w = x;
                }
            }
        }
        self.done = finished_queue;
        self.next_start = next_start;
        self.first = false;
        let mut line = Line {
            pieces: cur,
            width: content_w,
            first,
            last,
        };
        // Spaces at the very start of a wrapped line are not shown.
        if !first {
            let lead = line.pieces.iter().take_while(|(_, p)| p.kind == Kind::Space).count();
            if lead > 0 && line.pieces.len() > lead {
                let shift = line.pieces[lead].0;
                line.pieces.drain(..lead);
                for (px, _) in &mut line.pieces {
                    *px -= shift;
                }
                line.width -= shift;
            }
        }
        Some(line)
    }
}

/// How text that does not fit is treated.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Fit {
    /// Keep going below the frame (table cells grow to fit).
    Grow,
    /// Stop at the bottom of the last column, as Publisher does; a line may
    /// reach this far below it (our line breaks can differ a little).
    Clip(f32),
}

/// An area text keeps clear of (an object lying over the text box).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Keepout {
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
}

/// The part of `[left, right]` free of `keepouts` over the band
/// `[top, bottom]`, or `Err(y)` with the lowest bottom of the blocking areas
/// when too little is left.
fn free_span(left: f32, right: f32, top: f32, bottom: f32, keepouts: &[Keepout]) -> Result<(f32, f32), f32> {
    let (mut l, mut r) = (left, right);
    let mut blocked_until: f32 = f32::NEG_INFINITY;
    for k in keepouts {
        if k.y1 <= top || k.y0 >= bottom || k.x1 <= l || k.x0 >= r {
            continue;
        }
        blocked_until = blocked_until.max(k.y1);
        if k.x0 <= l + 1.0 {
            l = l.max(k.x1);
        } else if k.x1 >= r - 1.0 {
            r = r.min(k.x0);
        } else if k.x0 - l >= r - k.x1 {
            r = k.x0;
        } else {
            l = k.x1;
        }
    }
    let min = (0.25 * (right - left)).max(18.0).min(right - left);
    if r - l < min { Err(blocked_until) } else { Ok((l, r)) }
}

/// Lays out `paras` in `frame`, starting at `from` (the start, or where the
/// previous box of a chain stopped), keeping clear of `keepouts`. `shrink`
/// scales every font size (1.0 for none).
#[allow(clippy::too_many_arguments)]
pub fn layout(
    paras: &[Para],
    frame: Frame,
    valign: VAlign,
    fonts: &Fonts,
    from: Cursor,
    fit: Fit,
    keepouts: &[Keepout],
    shrink: f32,
) -> Laid {
    let mut m = Measurer {
        fonts,
        substituted: Vec::new(),
        shrink: shrink.clamp(0.05, 1.0),
    };
    let columns = frame.columns.max(1);
    let col_w = ((frame.width - frame.gap * (columns as f32 - 1.0)) / columns as f32).max(1.0);
    let slack = match fit {
        Fit::Grow => f32::INFINITY,
        Fit::Clip(s) => s.max(0.5),
    };
    let mut runs: Vec<Run> = Vec::new();
    let mut col = 0usize;
    let mut y = 0.0f32;
    let mut max_y = 0.0f32;
    let mut overflow = false;
    let mut end = None;
    let mut first_in_col = true;
    let mut placed_any = false;
    let mut wrapped = false;

    'paras: for (pi, para) in paras.iter().enumerate().skip(from.para) {
        let all = m.pieces(para);
        let resume = if pi == from.para { from.piece } else { 0 };
        let pieces: Vec<Piece> = all.iter().filter(|p| p.index >= resume).cloned().collect();
        if resume > 0 && pieces.is_empty() {
            continue;
        }
        let mark = para
            .mark
            .clone()
            .or_else(|| all.last().map(|p| p.style.clone()))
            .and_then(|s| m.face(&s).map(|(_, met)| (s.size * m.shrink, met)));
        let ml = para.margin_left.clamp(0.0, col_w * 0.9);
        let mr = para.margin_right.clamp(0.0, col_w * 0.9 - ml);
        let indent = para.indent.clamp(-ml, col_w * 0.9);
        let line_height = |natural: f32| match para.line {
            LineHeight::Single => natural,
            LineHeight::Multiple(f) => natural * f.clamp(0.1, 10.0),
            LineHeight::Exact(pt) => (pt * m.shrink).max(0.1),
        };
        let mut breaker = Breaker::new(pieces, indent, resume == 0, fonts);
        if !first_in_col && resume == 0 {
            y += para.space_before;
        }
        let mut guard = 0;
        while !breaker.done {
            guard += 1;
            if guard > 100_000 {
                break 'paras;
            }
            let (a, d, g) = line_metrics(breaker.upcoming(), mark);
            let estimate = line_height(a + d + g);
            if y + estimate > frame.height + 0.5 && !first_in_col {
                if col + 1 < columns {
                    col += 1;
                    y = 0.0;
                    first_in_col = true;
                } else {
                    overflow = true;
                    if y + estimate > frame.height + slack && placed_any {
                        end = Some(Cursor {
                            para: pi,
                            piece: breaker.next_start,
                        });
                        break 'paras;
                    }
                }
            }
            let col_x = frame.x + col as f32 * (col_w + frame.gap);
            let left = col_x + ml;
            let right = col_x + col_w - mr;
            let (l, r) = match free_span(left, right, frame.y + y, frame.y + y + estimate, keepouts) {
                Ok(span) => span,
                Err(below) => {
                    // Nothing usable beside the object: carry on under it.
                    wrapped = true;
                    let next = (below - frame.y).max(y + 1.0);
                    if next > frame.height + slack && !first_in_col && col + 1 < columns {
                        col += 1;
                        y = 0.0;
                        first_in_col = true;
                    } else {
                        y = next;
                        if y > frame.height + slack && matches!(fit, Fit::Clip(_)) {
                            overflow = true;
                            if placed_any {
                                end = Some(Cursor {
                                    para: pi,
                                    piece: breaker.next_start,
                                });
                            }
                            break 'paras;
                        }
                    }
                    continue;
                }
            };
            if (l - left).abs() > 0.01 || (r - right).abs() > 0.01 {
                wrapped = true;
            }
            let Some(line) = breaker.next_line(r - l) else { break };
            let (asc, desc, gap) = line_metrics(line.pieces.iter().map(|(_, p)| p), mark);
            let natural = asc + desc + gap;
            let height = line_height(natural);
            let baseline = if height >= natural {
                y + (height - natural) + asc
            } else {
                y + asc * height / natural
            };
            let start = l + if line.first { indent } else { 0.0 };
            let avail = r - l - if line.first { indent } else { 0.0 };
            let extra = (avail - line.width).max(0.0);
            let (offset, stretch) = match para.align {
                Align::Left => (0.0, 0.0),
                Align::Center => (extra / 2.0, 0.0),
                Align::Right => (extra, 0.0),
                Align::Justify => {
                    let spaces = gaps_to_stretch(&line);
                    if line.last || spaces == 0 {
                        (0.0, 0.0)
                    } else {
                        (0.0, extra / spaces as f32)
                    }
                }
            };
            emit_line(&line, start + offset, frame.y + baseline, stretch, &mut runs);
            y += height;
            max_y = max_y.max(y);
            first_in_col = false;
            placed_any = true;
        }
        y += para.space_after;
    }

    let mut laid = Laid {
        runs,
        height: max_y,
        overflow,
        end,
        substituted: m.substituted,
    };
    if columns == 1 && !overflow && !wrapped {
        let free = (frame.height - max_y).max(0.0);
        let shift = match valign {
            VAlign::Top => 0.0,
            VAlign::Middle => free / 2.0,
            VAlign::Bottom => free,
        };
        for run in &mut laid.runs {
            run.y += shift;
        }
    }
    laid
}

/// Spaces inside the line (not trailing) that justification widens.
fn gaps_to_stretch(line: &Line) -> usize {
    let last_word = line.pieces.iter().rposition(|(_, p)| p.kind == Kind::Word);
    line.pieces
        .iter()
        .enumerate()
        .filter(|(i, (_, p))| p.kind == Kind::Space && last_word.is_some_and(|w| *i < w))
        .count()
}

fn emit_line(line: &Line, x0: f32, baseline: f32, stretch: f32, runs: &mut Vec<Run>) {
    let last_word = line.pieces.iter().rposition(|(_, p)| p.kind != Kind::Space);
    let mut widened = 0.0f32;
    let mut pending: Option<Run> = None;
    for (i, (px, piece)) in line.pieces.iter().enumerate() {
        if last_word.is_none_or(|w| i > w) {
            break; // trailing spaces
        }
        let x = x0 + px + widened;
        if piece.kind == Kind::Space && stretch > 0.0 {
            widened += stretch;
            if let Some(run) = pending.take() {
                runs.push(run);
            }
            continue;
        }
        if piece.kind == Kind::Tab {
            if let Some(run) = pending.take() {
                runs.push(run);
            }
            continue;
        }
        let shift = piece.style.shift * piece.line_size;
        let y = baseline - shift;
        if let Some(run) = &mut pending {
            if Rc::ptr_eq(&run.style, &piece.style) && (run.y - y).abs() < 0.01 {
                run.text.push_str(&piece.text);
                run.width = x + piece.width - run.x;
                continue;
            }
        }
        if let Some(run) = pending.take() {
            runs.push(run);
        }
        pending = Some(Run {
            x,
            y,
            text: piece.text.clone(),
            width: piece.width,
            style: piece.style.clone(),
            face: piece.face.clone(),
            size: piece.size,
            metrics: piece.metrics,
        });
    }
    if let Some(run) = pending {
        runs.push(run);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn para(text: &str, size: f32) -> Para {
        let style = Rc::new(SpanStyle {
            family: "Arial".into(),
            size,
            ..Default::default()
        });
        Para {
            items: vec![Item::Text(style.clone(), text.into())],
            mark: Some(style),
            ..Default::default()
        }
    }

    #[test]
    fn splits_words_spaces_and_east_asian_text() {
        let t: Vec<String> = tokens("one  two-way").into_iter().map(|(_, s)| s).collect();
        assert_eq!(t, ["one", "  ", "two-", "way"]);
        let t: Vec<String> = tokens("日本語").into_iter().map(|(_, s)| s).collect();
        assert_eq!(t, ["日", "本", "語"]);
    }

    #[test]
    fn wraps_to_the_frame_width() {
        let fonts = Fonts::default();
        let frame = Frame {
            width: 100.0,
            height: 500.0,
            columns: 1,
            ..Default::default()
        };
        let laid = layout(&[para("The quick brown fox jumps over the lazy dog again and again", 12.0)], frame, VAlign::Top, &fonts, Cursor::default(), Fit::Grow, &[], 1.0);
        let lines: std::collections::BTreeSet<i32> = laid.runs.iter().map(|r| r.y as i32).collect();
        assert!(lines.len() >= 3, "{lines:?}");
        for run in &laid.runs {
            assert!(run.x + run.width <= 100.5, "{run:?}");
        }
        assert!(!laid.overflow);
    }

    #[test]
    fn centres_and_right_aligns() {
        let fonts = Fonts::default();
        let frame = Frame {
            width: 200.0,
            height: 100.0,
            columns: 1,
            ..Default::default()
        };
        let mut p = para("Hi", 12.0);
        p.align = Align::Right;
        let laid = layout(&[p.clone()], frame, VAlign::Top, &fonts, Cursor::default(), Fit::Grow, &[], 1.0);
        let r = &laid.runs[0];
        assert!((r.x + r.width - 200.0).abs() < 0.5);
        p.align = Align::Center;
        let laid = layout(&[p], frame, VAlign::Bottom, &fonts, Cursor::default(), Fit::Grow, &[], 1.0);
        let r = &laid.runs[0];
        assert!(((r.x + r.width / 2.0) - 100.0).abs() < 0.5);
        assert!(r.y > 90.0);
    }

    #[test]
    fn flows_into_the_next_column_then_reports_overflow() {
        let fonts = Fonts::default();
        let frame = Frame {
            width: 210.0,
            height: 30.0,
            columns: 2,
            gap: 10.0,
            ..Default::default()
        };
        let text = "word ".repeat(60);
        let laid = layout(&[para(&text, 12.0)], frame, VAlign::Top, &fonts, Cursor::default(), Fit::Grow, &[], 1.0);
        assert!(laid.runs.iter().any(|r| r.x >= 110.0));
        assert!(laid.overflow);
        assert_eq!(laid.end, None);

        // Clipped: the rest is left for the next box, which picks it up.
        let first = layout(&[para(&text, 12.0)], frame, VAlign::Top, &fonts, Cursor::default(), Fit::Clip(1.0), &[], 1.0);
        let end = first.end.expect("text left over");
        assert!(end.piece > 0);
        assert!(first.runs.iter().all(|r| r.y <= 31.0));
        let second = layout(&[para(&text, 12.0)], frame, VAlign::Top, &fonts, end, Fit::Clip(1.0), &[], 1.0);
        let words = |l: &Laid| l.runs.iter().map(|r| r.text.split_whitespace().count()).sum::<usize>();
        assert!(words(&first) + words(&second) <= 60);
        assert!(words(&second) > 0);
    }

    #[test]
    fn text_keeps_clear_of_objects_over_it() {
        let fonts = Fonts::default();
        let frame = Frame {
            width: 200.0,
            height: 300.0,
            columns: 1,
            ..Default::default()
        };
        // Across the whole top: text starts below it.
        let band = Keepout { x0: -10.0, y0: -10.0, x1: 210.0, y1: 50.0 };
        let laid = layout(&[para("one two three", 12.0)], frame, VAlign::Top, &fonts, Cursor::default(), Fit::Grow, &[band], 1.0);
        assert!(laid.runs[0].y > 50.0);
        // On the left half: lines start to its right.
        let side = Keepout { x0: -10.0, y0: -10.0, x1: 100.0, y1: 50.0 };
        let laid = layout(&[para("one two three", 12.0)], frame, VAlign::Top, &fonts, Cursor::default(), Fit::Grow, &[side], 1.0);
        assert!(laid.runs[0].x >= 100.0 && laid.runs[0].y < 50.0);
    }

    #[test]
    fn free_span_narrows_or_blocks() {
        let k = [Keepout { x0: 0.0, y0: 0.0, x1: 40.0, y1: 20.0 }];
        assert_eq!(free_span(0.0, 100.0, 0.0, 10.0, &k), Ok((40.0, 100.0)));
        assert_eq!(free_span(0.0, 100.0, 30.0, 40.0, &k), Ok((0.0, 100.0)));
        let wide = [Keepout { x0: -5.0, y0: 0.0, x1: 90.0, y1: 20.0 }];
        assert_eq!(free_span(0.0, 100.0, 0.0, 10.0, &wide), Err(20.0));
    }

    #[test]
    fn shrinking_makes_text_smaller() {
        let fonts = Fonts::default();
        let frame = Frame {
            width: 300.0,
            height: 300.0,
            columns: 1,
            ..Default::default()
        };
        let full = layout(&[para("Shrink me", 20.0)], frame, VAlign::Top, &fonts, Cursor::default(), Fit::Grow, &[], 1.0);
        let half = layout(&[para("Shrink me", 20.0)], frame, VAlign::Top, &fonts, Cursor::default(), Fit::Grow, &[], 0.5);
        assert!((half.runs[0].width * 2.0 - full.runs[0].width).abs() < 0.5);
        assert!((half.runs[0].size - 10.0).abs() < 0.01);
    }

    #[test]
    fn line_spacing_multiplies_single_spacing() {
        let fonts = Fonts::default();
        let frame = Frame {
            width: 50.0,
            height: 500.0,
            columns: 1,
            ..Default::default()
        };
        let p = para("aaa bbb ccc ddd", 10.0);
        let single = layout(&[p.clone()], frame, VAlign::Top, &fonts, Cursor::default(), Fit::Grow, &[], 1.0);
        let mut double = p;
        double.line = LineHeight::Multiple(2.0);
        let double = layout(&[double], frame, VAlign::Top, &fonts, Cursor::default(), Fit::Grow, &[], 1.0);
        let step = |l: &Laid| l.runs[1].y - l.runs[0].y;
        assert!((step(&double) - 2.0 * step(&single)).abs() < 0.5);
    }
}
