//! The fonts pages are laid out and drawn with: Windows' installed fonts,
//! loaded once into a `fontdb` database shared by text layout (which needs
//! glyph widths to wrap lines) and by resvg/svg2pdf (which draw the glyphs),
//! so both agree on which face a family name means.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

use resvg::usvg::fontdb::{self, Database, Family, Query, Stretch, Style, Weight};

/// The shared font database, loaded on first use.
pub fn database() -> Arc<Database> {
    static DB: OnceLock<Arc<Database>> = OnceLock::new();
    DB.get_or_init(|| {
        let mut db = Database::new();
        db.load_system_fonts();
        db.set_serif_family("Times New Roman");
        db.set_sans_serif_family("Arial");
        db.set_monospace_family("Courier New");
        Arc::new(db)
    })
    .clone()
}

/// Vertical metrics of a face, as fractions of the font size, the way GDI
/// (and so Publisher) measures them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VMetrics {
    pub ascent: f32,
    pub descent: f32,
    /// Extra space Windows adds between lines of this font.
    pub gap: f32,
    pub underline_pos: f32,
    pub underline_thickness: f32,
    pub strike_pos: f32,
}

impl Default for VMetrics {
    fn default() -> Self {
        Self {
            ascent: 0.9,
            descent: 0.22,
            gap: 0.0,
            underline_pos: -0.1,
            underline_thickness: 0.05,
            strike_pos: 0.26,
        }
    }
}

struct FaceInfo {
    metrics: VMetrics,
    /// Advance widths, in em, of the characters looked up so far (`None`:
    /// the face has no glyph for it).
    advances: HashMap<char, Option<f32>>,
}

/// A resolved face: what to write into the SVG (`family`, `weight`,
/// `italic`) and the id to measure it with.
#[derive(Clone, Debug, PartialEq)]
pub struct Resolved {
    pub id: fontdb::ID,
    /// The family name as installed, to write into the SVG.
    pub family: String,
    /// True when the requested family is not installed and a similar one
    /// stands in for it.
    pub substituted: bool,
    /// Horizontal scale that brings a stand-in to the original's width.
    pub stretch: f32,
}

/// Measures text. Cheap to clone; caches per face.
#[derive(Clone)]
pub struct Fonts {
    db: Arc<Database>,
    faces: Arc<Mutex<HashMap<fontdb::ID, FaceInfo>>>,
    resolved: Arc<Mutex<HashMap<(String, bool, bool), Option<Resolved>>>>,
}

impl Default for Fonts {
    fn default() -> Self {
        Self::new(database())
    }
}

/// Families that look like serif faces, for choosing a stand-in.
fn looks_serif(n: &str) -> bool {
    [
        "times", "roman", "garamond", "georgia", "serif", "cambria", "bodoni", "baskerville", "palatino",
        "century schoolbook", "caslon", "minion", "goudy", "bookman", "book antiqua", "sylfaen", "perpetua",
        "bell mt", "californian", "constantia", "old style", "elephant", "rockwell", "centaur", "footlight",
        "modern no", "high tower", "bernard", "baskerville", "didot", "jenson", "plantin", "sabon",
    ]
    .iter()
    .any(|k| n.contains(k))
        && !n.contains("sans")
}

/// Width of a condensed face relative to the regular face standing in
/// for it (Arial Narrow is 82% of Arial).
const CONDENSED: f32 = 0.82;

/// Fonts to try, in order, when `name` is not installed, with the
/// horizontal scale that makes the stand-in about as wide as the original.
pub fn stand_ins(name: &str) -> Vec<(&'static str, f32)> {
    let n = name.to_ascii_lowercase();
    let condensed = ["cond", "narrow", "compressed", "compact"].iter().any(|k| n.contains(k));
    let k = if condensed { CONDENSED } else { 1.0 };
    let rules: &[(&[&str], &[&str])] = &[
        (&["courier", "mono", "consol", "typewriter", "lucida console"], &["Courier New", "Consolas"]),
        (&["script", "brush", "hand", "kristen", "comic", "chalk", "bradley", "vivaldi", "freestyle"], &["Segoe Script", "Segoe Print", "Comic Sans MS"]),
        (&["franklin gothic"], &["Franklin Gothic Medium", "Arial"]),
        (&["gill sans", "tw cen", "myriad", "frutiger", "optima", "trebuchet", "lucida sans"], &["Calibri", "Segoe UI", "Arial"]),
        (&["century gothic", "futura", "avant garde", "eras"], &["Verdana", "Segoe UI"]),
        (&["arial", "helvetica", "univers", "swiss", "news gothic"], &["Arial"]),
        (&["book antiqua", "palatino"], &["Palatino Linotype", "Times New Roman"]),
        (&["garamond", "goudy", "caslon", "minion", "jenson"], &["Times New Roman"]),
        (&["rockwell", "elephant", "bodoni", "bookman", "century schoolbook", "clarendon"], &["Georgia", "Cambria", "Times New Roman"]),
        (&["impact", "haettenschweiler", "anton"], &["Impact"]),
        (&["symbol"], &["Symbol"]),
        (&["wingdings", "webdings", "dingbat"], &["Wingdings", "Webdings", "Segoe UI Symbol"]),
    ];
    let mut out: Vec<(&'static str, f32)> = Vec::new();
    for (keys, fonts) in rules {
        if keys.iter().any(|key| n.contains(key)) {
            out.extend(fonts.iter().map(|f| (*f, k)));
            break;
        }
    }
    let generic: &[&str] = if looks_serif(&n) {
        &["Times New Roman", "Georgia", "Cambria"]
    } else {
        &["Arial", "Segoe UI", "Tahoma"]
    };
    out.extend(generic.iter().map(|f| (*f, k)));
    out
}

/// Fonts that cover scripts the requested face lacks (East Asian, symbols).
const FALLBACKS: &[&str] = &[
    "Segoe UI", "Arial", "Yu Gothic", "Microsoft YaHei", "Malgun Gothic", "Microsoft JhengHei",
    "Segoe UI Symbol", "Segoe UI Emoji", "Nirmala UI", "Ebrima", "Leelawadee UI", "Gadugi",
];

impl Fonts {
    pub fn new(db: Arc<Database>) -> Self {
        Self {
            db,
            faces: Arc::default(),
            resolved: Arc::default(),
        }
    }

    pub fn db(&self) -> Arc<Database> {
        self.db.clone()
    }

    fn query(&self, family: &str, bold: bool, italic: bool) -> Option<fontdb::ID> {
        let families = [Family::Name(family)];
        let id = self.db.query(&Query {
            families: &families,
            weight: if bold { Weight::BOLD } else { Weight::NORMAL },
            stretch: Stretch::Normal,
            style: if italic { Style::Italic } else { Style::Normal },
        })?;
        // fontdb matches family names exactly but case-sensitively; it also
        // returns a face of the family even if the style differs, which is
        // what we want.
        Some(id)
    }

    fn installed_name(&self, family: &str) -> Option<String> {
        let lower = family.to_lowercase();
        self.db.faces().find_map(|face| {
            face.families
                .iter()
                .find(|(name, _)| name.to_lowercase() == lower)
                .map(|(name, _)| name.clone())
        })
    }

    /// The face to use for `family` in the given style.
    pub fn resolve(&self, family: &str, bold: bool, italic: bool) -> Option<Resolved> {
        let key = (family.to_owned(), bold, italic);
        if let Some(hit) = self.resolved.lock().unwrap().get(&key) {
            return hit.clone();
        }
        let mut result = None;
        let candidates: Vec<(String, f32, bool)> = match self.installed_name(family.trim()) {
            Some(name) => vec![(name, 1.0, false)],
            None => stand_ins(family).into_iter().map(|(f, k)| (f.to_owned(), k, true)).collect(),
        };
        let fallbacks = FALLBACKS.iter().map(|f| (f.to_string(), 1.0, true));
        for (name, stretch, substituted) in candidates.into_iter().chain(fallbacks) {
            if let Some(id) = self.query(&name, bold, italic) {
                result = Some(Resolved {
                    id,
                    family: name,
                    substituted,
                    stretch,
                });
                break;
            }
        }
        if result.is_none() {
            // Any face at all (a machine with no fonts is not a real case,
            // but never panic over it).
            if let Some(face) = self.db.faces().next() {
                let family = face.families.first().map(|f| f.0.clone()).unwrap_or_default();
                result = Some(Resolved {
                    id: face.id,
                    family,
                    substituted: true,
                    stretch: 1.0,
                });
            }
        }
        self.resolved.lock().unwrap().insert(key, result.clone());
        result
    }

    fn with_info<R>(&self, id: fontdb::ID, f: impl FnOnce(&mut FaceInfo) -> R) -> R {
        let mut faces = self.faces.lock().unwrap();
        if let Some(info) = faces.get_mut(&id) {
            return f(info);
        }
        let metrics = self
            .db
            .with_face_data(id, |data, index| ttf_parser::Face::parse(data, index).ok().map(|face| metrics_of(&face)))
            .flatten()
            .unwrap_or_default();
        let info = faces.entry(id).or_insert(FaceInfo {
            metrics,
            advances: HashMap::new(),
        });
        f(info)
    }

    pub fn metrics(&self, id: fontdb::ID) -> VMetrics {
        self.with_info(id, |info| info.metrics)
    }

    /// Advance width of `c` in em, or `None` if the face has no glyph.
    pub fn advance(&self, id: fontdb::ID, c: char) -> Option<f32> {
        if let Some(hit) = self.with_info(id, |info| info.advances.get(&c).copied()) {
            return hit;
        }
        let value = self
            .db
            .with_face_data(id, |data, index| {
                let face = ttf_parser::Face::parse(data, index).ok()?;
                let glyph = face.glyph_index(c)?;
                let advance = face.glyph_hor_advance(glyph)? as f32;
                Some(advance / face.units_per_em() as f32)
            })
            .flatten();
        self.with_info(id, |info| {
            info.advances.insert(c, value);
        });
        value
    }

    /// Width of `text` at `size` points in face `id`, falling back to other
    /// installed fonts for characters the face lacks (as the renderer does).
    pub fn width(&self, id: fontdb::ID, text: &str, size: f32) -> f32 {
        let mut em = 0.0;
        for c in text.chars() {
            if c.is_control() {
                continue;
            }
            em += self.advance(id, c).or_else(|| self.fallback_advance(c)).unwrap_or(0.5);
        }
        em * size
    }

    fn fallback_advance(&self, c: char) -> Option<f32> {
        FALLBACKS.iter().find_map(|name| {
            let id = self.query(name, false, false)?;
            self.advance(id, c)
        })
    }
}

fn metrics_of(face: &ttf_parser::Face) -> VMetrics {
    let upem = face.units_per_em() as f32;
    // GDI: ascent/descent from OS/2 usWinAscent/usWinDescent; external
    // leading from hhea, less what the win metrics already include.
    let (ascent, descent) = match face.tables().os2 {
        Some(os2) if os2.windows_ascender() > 0 => (
            os2.windows_ascender() as f32,
            os2.windows_descender().unsigned_abs() as f32,
        ),
        _ => (face.ascender() as f32, -(face.descender() as f32)),
    };
    let hhea_total = face.ascender() as f32 - face.descender() as f32 + face.line_gap() as f32;
    let gap = (hhea_total - (ascent + descent)).max(0.0);
    let underline = face.underline_metrics();
    let strike = face.strikeout_metrics();
    VMetrics {
        ascent: ascent / upem,
        descent: descent / upem,
        gap: gap / upem,
        underline_pos: underline.map_or(-0.1, |m| m.position as f32 / upem),
        underline_thickness: underline.map_or(0.05, |m| (m.thickness as f32 / upem).max(0.02)),
        strike_pos: strike.map_or(0.26, |m| m.position as f32 / upem),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stand_ins_follow_the_look_of_the_missing_font() {
        assert_eq!(stand_ins("Garamond")[0], ("Times New Roman", 1.0));
        assert_eq!(stand_ins("Gill Sans MT")[0], ("Calibri", 1.0));
        assert_eq!(stand_ins("Franklin Gothic Book")[0], ("Franklin Gothic Medium", 1.0));
        assert_eq!(stand_ins("Courier")[0], ("Courier New", 1.0));
        assert_eq!(stand_ins("Arial Narrow")[0], ("Arial", CONDENSED));
        assert_eq!(stand_ins("Rockwell Condensed")[0], ("Georgia", CONDENSED));
        assert_eq!(stand_ins("Brush Script MT")[0], ("Segoe Script", 1.0));
        assert_eq!(stand_ins("Some Odd Serif")[0], ("Times New Roman", 1.0));
        assert_eq!(stand_ins("Zapfino Display")[0], ("Arial", 1.0));
    }

    #[test]
    fn measures_installed_fonts() {
        let fonts = Fonts::default();
        let arial = fonts.resolve("arial", false, false).expect("Arial is on every Windows");
        assert_eq!(arial.family, "Arial");
        assert!(!arial.substituted);
        let w = fonts.width(arial.id, "Hello", 10.0);
        assert!(w > 20.0 && w < 30.0, "{w}");
        let m = fonts.metrics(arial.id);
        assert!(m.ascent > 0.8 && m.ascent < 1.0, "{m:?}");
        let missing = fonts.resolve("No Such Font Anywhere", true, false).unwrap();
        assert!(missing.substituted);
    }
}
