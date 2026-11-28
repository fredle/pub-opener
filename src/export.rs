//! Turning pages into pixels, PDF, picture files and text, and converting a
//! whole folder.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use pdf_writer::{Content, Finish, Name, Pdf, Rect, Ref, TextStr};
use resvg::{tiny_skia, usvg};

use crate::fonts::{self, Fonts};
use crate::pubdoc::{self, Document, Page};

fn options() -> usvg::Options<'static> {
    usvg::Options {
        fontdb: fonts::database(),
        ..Default::default()
    }
}

pub fn tree(page: &Page) -> Result<usvg::Tree, String> {
    usvg::Tree::from_str(&page.svg, &options()).map_err(|e| e.to_string())
}

/// Pixel size of a page at `dpi`.
pub fn pixel_size(page: &Page, dpi: f32) -> (u32, u32) {
    let k = dpi / 72.0;
    (((page.width * k).round() as u32).max(1), ((page.height * k).round() as u32).max(1))
}

/// The page drawn at `dpi`, as straight (not premultiplied) RGBA.
pub fn render(page: &Page, dpi: f32) -> Result<(u32, u32, Vec<u8>), String> {
    let tree = tree(page)?;
    let (w, h) = pixel_size(page, dpi);
    let mut pixmap = tiny_skia::Pixmap::new(w, h).ok_or("The page is too large to draw at this size.")?;
    pixmap.fill(tiny_skia::Color::WHITE);
    let sx = w as f32 / tree.size().width();
    let sy = h as f32 / tree.size().height();
    resvg::render(&tree, tiny_skia::Transform::from_scale(sx, sy), &mut pixmap.as_mut());
    let mut rgba = pixmap.take();
    // Opaque page: premultiplied equals straight, but be exact anyway.
    for px in rgba.chunks_exact_mut(4) {
        let a = px[3] as u32;
        if a > 0 && a < 255 {
            for c in &mut px[..3] {
                *c = ((*c as u32 * 255 + a / 2) / a).min(255) as u8;
            }
        }
    }
    Ok((w, h, rgba))
}

/// Largest DPI that keeps a page under ~60 megapixels.
pub fn max_dpi(page: &Page) -> f32 {
    let area_in = (page.width / 72.0) * (page.height / 72.0);
    (60_000_000.0 / area_in.max(0.01)).sqrt().min(1200.0)
}

/// All pages as one PDF. Shapes and text stay vector; text stays
/// selectable; pictures are embedded.
pub fn pdf_bytes(doc: &Document, title: &str) -> Result<Vec<u8>, String> {
    let mut alloc = Ref::new(1);
    let catalog = alloc.bump();
    let tree_id = alloc.bump();
    let info_id = alloc.bump();
    let mut pdf = Pdf::new();
    let mut page_ids = Vec::new();
    let mut chunks = Vec::new();
    for page in &doc.pages {
        let tree = tree(page)?;
        let (chunk, svg_ref) =
            svg2pdf::to_chunk(&tree, svg2pdf::ConversionOptions::default()).map_err(|e| format!("{e:?}"))?;
        let mut map = HashMap::new();
        let chunk = chunk.renumber(|old| *map.entry(old).or_insert_with(|| alloc.bump()));
        let svg_ref = *map.get(&svg_ref).ok_or("PDF conversion lost a page")?;
        let page_id = alloc.bump();
        let content_id = alloc.bump();
        page_ids.push(page_id);
        chunks.push((page_id, content_id, svg_ref, chunk, page.width, page.height));
    }
    pdf.catalog(catalog).pages(tree_id);
    pdf.pages(tree_id).kids(page_ids.iter().copied()).count(page_ids.len() as i32);
    pdf.document_info(info_id).title(TextStr(title)).producer(TextStr("PUB Opener"));
    let name = Name(b"P0");
    for (page_id, content_id, svg_ref, chunk, w, h) in chunks {
        let mut p = pdf.page(page_id);
        p.media_box(Rect::new(0.0, 0.0, w, h));
        p.parent(tree_id);
        p.contents(content_id);
        p.resources().x_objects().pair(name, svg_ref);
        p.finish();
        let mut content = Content::new();
        content.transform([w, 0.0, 0.0, h, 0.0, 0.0]).x_object(name);
        pdf.stream(content_id, &content.finish());
        pdf.extend(&chunk);
    }
    Ok(pdf.finish())
}

pub fn save_pdf(doc: &Document, path: &Path) -> Result<(), String> {
    let title = path.file_stem().and_then(|s| s.to_str()).unwrap_or("Publication");
    let bytes = pdf_bytes(doc, title)?;
    write_atomic(path, &bytes)
}

/// Writes through a temporary file so a failed save never leaves half a file
/// where a good one was.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let tmp = path.with_extension("tmp-pubopener");
    std::fs::write(&tmp, bytes).map_err(|e| describe_io(&e))?;
    std::fs::rename(&tmp, path).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        describe_io(&e)
    })
}

pub fn describe_io(e: &std::io::Error) -> String {
    match e.kind() {
        std::io::ErrorKind::PermissionDenied => {
            "Windows would not let the app write there. The file may be open in another program.".into()
        }
        std::io::ErrorKind::NotFound => "The folder no longer exists.".into(),
        _ => e.to_string(),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum PictureFormat {
    #[default]
    Png,
    Jpg,
}

impl PictureFormat {
    pub fn extension(self) -> &'static str {
        match self {
            PictureFormat::Png => "png",
            PictureFormat::Jpg => "jpg",
        }
    }
}

pub fn encode(w: u32, h: u32, rgba: Vec<u8>, format: PictureFormat) -> Result<Vec<u8>, String> {
    let image = image::RgbaImage::from_raw(w, h, rgba).ok_or("bad image size")?;
    let mut out = std::io::Cursor::new(Vec::new());
    match format {
        PictureFormat::Png => image.write_to(&mut out, image::ImageFormat::Png).map_err(|e| e.to_string())?,
        PictureFormat::Jpg => {
            let rgb = image::DynamicImage::ImageRgba8(image).to_rgb8();
            let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 92);
            enc.encode_image(&rgb).map_err(|e| e.to_string())?;
        }
    }
    Ok(out.into_inner())
}

/// File names for page pictures: `name.png` for one page, else
/// `name-page-1.png`, `name-page-2.png`...
pub fn picture_paths(dir: &Path, stem: &str, pages: &[usize], total: usize, format: PictureFormat) -> Vec<PathBuf> {
    let ext = format.extension();
    pages
        .iter()
        .map(|&i| {
            if total == 1 {
                dir.join(format!("{stem}.{ext}"))
            } else {
                let width = total.to_string().len();
                dir.join(format!("{stem}-page-{:0width$}.{ext}", i + 1))
            }
        })
        .collect()
}

pub fn save_text(doc: &Document, path: &Path) -> Result<(), String> {
    // UTF-8 with a byte order mark, so Notepad and Excel read it right.
    let mut bytes = vec![0xEF, 0xBB, 0xBF];
    bytes.extend_from_slice(doc.text().as_bytes());
    write_atomic(path, &bytes)
}

// ----------------------------------------------------------------- batches

/// Every .pub file in `dir` and its subfolders, sorted.
pub fn find_publications(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&d) else { continue };
        for entry in entries.flatten() {
            let path = entry.path();
            let Ok(kind) = entry.file_type() else { continue };
            if kind.is_dir() {
                stack.push(path);
            } else if is_publication(&path) {
                out.push(path);
            }
        }
    }
    out.sort();
    out
}

pub fn is_publication(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("pub"))
}

/// Where the PDF for `source` goes: beside it, or in `out_dir` keeping the
/// subfolder it had under `root`.
pub fn pdf_target(source: &Path, root: Option<&Path>, out_dir: Option<&Path>) -> PathBuf {
    let name = source.with_extension("pdf");
    let file = name.file_name().map(PathBuf::from).unwrap_or_else(|| PathBuf::from("output.pdf"));
    match out_dir {
        None => name,
        Some(out) => {
            let sub = root
                .and_then(|r| source.parent()?.strip_prefix(r).ok())
                .map(Path::to_path_buf)
                .unwrap_or_default();
            out.join(sub).join(file)
        }
    }
}

/// `path`, or `name (2).ext`, `name (3).ext`... if it is taken: a batch
/// never overwrites a file that is already there.
pub fn unique_path(path: &Path) -> PathBuf {
    if !path.exists() {
        return path.to_path_buf();
    }
    let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let ext = path.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
    let dir = path.parent().map(Path::to_path_buf).unwrap_or_default();
    (2..10_000)
        .map(|n| dir.join(format!("{stem} ({n}){ext}")))
        .find(|p| !p.exists())
        .unwrap_or_else(|| path.to_path_buf())
}

/// Converts one file to PDF at `target` (or a free name beside it).
/// Returns the page count.
pub fn convert_file(source: &Path, target: &Path, fonts: &Fonts) -> Result<usize, String> {
    let doc = pubdoc::open(source, fonts).map_err(|e| e.to_string())?;
    if let Some(parent) = target.parent() {
        std::fs::create_dir_all(parent).map_err(|e| describe_io(&e))?;
    }
    save_pdf(&doc, &unique_path(target))?;
    Ok(doc.pages.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(name: &str) -> Document {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/samples").join(name);
        pubdoc::open(&path, &Fonts::default()).unwrap()
    }

    #[test]
    fn names_page_pictures() {
        let dir = Path::new("C:\\out");
        let one = picture_paths(dir, "flyer", &[0], 1, PictureFormat::Png);
        assert_eq!(one, [dir.join("flyer.png")]);
        let many = picture_paths(dir, "news", &[0, 11], 12, PictureFormat::Jpg);
        assert_eq!(many, [dir.join("news-page-01.jpg"), dir.join("news-page-12.jpg")]);
    }

    #[test]
    fn puts_batch_output_beside_or_under_the_chosen_folder() {
        let src = Path::new("C:\\docs\\club\\2019\\may.pub");
        assert_eq!(pdf_target(src, None, None), Path::new("C:\\docs\\club\\2019\\may.pdf"));
        assert_eq!(
            pdf_target(src, Some(Path::new("C:\\docs\\club")), Some(Path::new("D:\\pdf"))),
            Path::new("D:\\pdf\\2019\\may.pdf")
        );
    }

    #[test]
    fn renders_a_page_to_pixels() {
        let doc = sample("Sample.pub");
        let (w, h, rgba) = render(&doc.pages[0], 36.0).unwrap();
        assert_eq!((w, h), pixel_size(&doc.pages[0], 36.0));
        assert_eq!(rgba.len(), (w * h * 4) as usize);
        // White page with some dark text on it.
        assert!(rgba.chunks_exact(4).any(|p| p[0] < 100));
        assert!(rgba.chunks_exact(4).filter(|p| p[0] == 255).count() > (w * h / 2) as usize);
    }

    #[test]
    fn makes_a_pdf_with_every_page() {
        let doc = sample("Sample.pub");
        let pdf = pdf_bytes(&doc, "Sample").unwrap();
        assert!(pdf.starts_with(b"%PDF-"));
        let text = String::from_utf8_lossy(&pdf);
        assert_eq!(text.matches("/Type /Page\n").count() + text.matches("/Type /Page\r").count() + text.matches("/Type /Page ").count() + text.matches("/Type /Page/").count(), 2, "two pages");
    }

    #[test]
    fn encodes_png_and_jpg() {
        let rgba = vec![255u8; 4 * 4 * 4];
        let png = encode(4, 4, rgba.clone(), PictureFormat::Png).unwrap();
        assert!(png.starts_with(&[0x89, b'P', b'N', b'G']));
        let jpg = encode(4, 4, rgba, PictureFormat::Jpg).unwrap();
        assert!(jpg.starts_with(&[0xFF, 0xD8]));
    }

    #[test]
    fn never_overwrites_in_a_batch() {
        let dir = std::env::temp_dir().join(format!("pubopener-unique-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let target = dir.join("flyer.pdf");
        assert_eq!(unique_path(&target), target);
        std::fs::write(&target, b"x").unwrap();
        assert_eq!(unique_path(&target), dir.join("flyer (2).pdf"));
        std::fs::write(dir.join("flyer (2).pdf"), b"x").unwrap();
        assert_eq!(unique_path(&target), dir.join("flyer (3).pdf"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn converts_a_sample_file_to_pdf() {
        let dir = std::env::temp_dir().join(format!("pubopener-convert-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/samples/Sample98.pub");
        let pages = convert_file(&src, &dir.join("out/Sample98.pdf"), &Fonts::default()).unwrap();
        assert_eq!(pages, 3);
        let pdf = std::fs::read(dir.join("out/Sample98.pdf")).unwrap();
        assert!(pdf.starts_with(b"%PDF-"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn finds_publications_in_subfolders() {
        let dir = std::env::temp_dir().join(format!("pubopener-find-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("a/b")).unwrap();
        for f in ["one.pub", "a/two.PUB", "a/b/three.pub", "a/notes.txt"] {
            std::fs::write(dir.join(f), b"x").unwrap();
        }
        let found = find_publications(&dir);
        assert_eq!(found.len(), 3);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Writes every sample's pages as PNG (and a PDF) to target/render for
    /// looking at: `cargo test --release -- --ignored render_samples`.
    #[test]
    #[ignore]
    fn render_samples() {
        let out = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/render");
        std::fs::create_dir_all(&out).unwrap();
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/samples");
        for path in find_publications(&dir) {
            let stem = path.file_stem().unwrap().to_string_lossy().to_string();
            let doc = pubdoc::open(&path, &Fonts::default()).unwrap();
            for (i, page) in doc.pages.iter().enumerate() {
                let (w, h, rgba) = render(page, 100.0).unwrap();
                let png = encode(w, h, rgba, PictureFormat::Png).unwrap();
                std::fs::write(out.join(format!("{stem}-{}.png", i + 1)), png).unwrap();
                std::fs::write(out.join(format!("{stem}-{}.svg", i + 1)), &page.svg).unwrap();
                println!("{stem} page {}: {:?}", i + 1, page.notes);
            }
            save_pdf(&doc, &out.join(format!("{stem}.pdf"))).unwrap();
            std::fs::write(out.join(format!("{stem}.txt")), doc.text()).unwrap();
        }
    }
}
