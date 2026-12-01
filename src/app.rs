//! The window: an empty state to open a file or a folder, the page viewer
//! with saving as PDF, pictures and text, and the folder (batch) converter.
//! The footer with the auto-update toggle, the "What would make this
//! better?" link and the version is required on every factory app.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, channel};

use eframe::egui::{self, Align, Layout, Rect, RichText, Sense, Vec2, pos2, vec2};

use crate::export::{self, PictureFormat};
use crate::fonts::Fonts;
use crate::i18n::{Lang, Strings, fill};
use crate::license;
use crate::pubdoc::{self, Document, OpenError};
use crate::renderer::{self, Job, Renderer};
use crate::shots::Shots;
use crate::theme::{self, Icon, Status};

const WIDTH: f32 = 1180.0;
const HEIGHT: f32 = 780.0;
const MIN_WIDTH: f32 = 820.0;
const MIN_HEIGHT: f32 = 540.0;
/// How many scenes screenshot mode captures (see `show_scene`).
const SHOT_SCENES: usize = 4;
/// Height of the top bar.
const BAR_HEIGHT: f32 = 60.0;
/// Width of the side column on the folder screen.
const SIDE_COLUMN: f32 = 300.0;
/// Pictures: the resolutions offered, and the range allowed.
const DPI_PRESETS: [u32; 3] = [96, 150, 300];
const DPI_RANGE: std::ops::RangeInclusive<u32> = 36..=600;

/// The app's own icon for the title bar and taskbar, drawn by
/// `assets/make-icon.ps1`. Without it the window shows egui's logo.
fn window_icon() -> egui::IconData {
    egui::IconData {
        rgba: include_bytes!("../assets/icon-64.rgba").to_vec(),
        width: 64,
        height: 64,
    }
}

pub fn run(args: Vec<String>) -> eframe::Result<()> {
    let title = crate::settings::load().language.unwrap_or_else(Lang::system).strings().window_title;
    let viewport = egui::ViewportBuilder::default()
        .with_title(title)
        .with_inner_size([WIDTH, HEIGHT])
        .with_min_inner_size([MIN_WIDTH, MIN_HEIGHT])
        .with_drag_and_drop(true)
        .with_icon(window_icon());
    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };
    eframe::run_native(
        title,
        options,
        Box::new(move |cc| Ok(Box::new(App::new(&args, &cc.egui_ctx)))),
    )
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Zoom {
    FitPage,
    FitWidth,
    /// 1.0 is the page at its real size.
    Scale(f32),
}

/// Egui points per page point at 100% (a point is 1/72 inch, an egui point
/// 1/96 inch at 100% Windows scaling).
const REAL_SIZE: f32 = 96.0 / 72.0;
const ZOOM_STEPS: [f32; 11] = [0.25, 0.33, 0.5, 0.67, 0.75, 1.0, 1.25, 1.5, 2.0, 3.0, 4.0];

/// Next zoom step up or down from `current`.
fn zoom_step(current: f32, up: bool) -> f32 {
    if up {
        ZOOM_STEPS.iter().copied().find(|z| *z > current + 0.01).unwrap_or(ZOOM_STEPS[ZOOM_STEPS.len() - 1])
    } else {
        ZOOM_STEPS.iter().rev().copied().find(|z| *z < current - 0.01).unwrap_or(ZOOM_STEPS[0])
    }
}

/// Page scale (egui points per page point) for a zoom mode in `view`.
fn page_scale(zoom: Zoom, page: (f32, f32), view: Vec2) -> f32 {
    let room = (view - Vec2::splat(theme::CANVAS_MARGIN * 2.0)).max(Vec2::splat(40.0));
    match zoom {
        Zoom::FitPage => (room.x / page.0).min(room.y / page.1),
        Zoom::FitWidth => room.x / page.0,
        Zoom::Scale(s) => s * REAL_SIZE,
    }
}

struct Viewer {
    path: PathBuf,
    name: String,
    doc: Arc<Document>,
    generation: u64,
    page: usize,
    zoom: Zoom,
    thumbs: Vec<Option<egui::TextureHandle>>,
    /// The page picture on screen: page, pixel width.
    view: Option<(usize, u32, egui::TextureHandle)>,
    asked: Option<(usize, u32)>,
    scroll_thumb: bool,
    text_menu: bool,
}

enum FileState {
    Waiting,
    Working,
    Done { pages: usize },
    Failed(String),
    /// Left out by the free limit.
    Skipped,
}

struct BatchFile {
    path: PathBuf,
    shown: String,
    state: FileState,
}

struct Batch {
    /// The folder dropped or chosen (None for a list of loose files).
    root: Option<PathBuf>,
    files: Vec<BatchFile>,
    running: Option<(Receiver<(usize, FileState)>, Arc<AtomicBool>)>,
    finished: bool,
    /// Where the last run wrote (to open afterwards).
    out_dir: Option<PathBuf>,
}

impl Batch {
    fn count(&self, f: impl Fn(&FileState) -> bool) -> usize {
        self.files.iter().filter(|x| f(&x.state)).count()
    }
}

enum Screen {
    Home,
    Opening { name: String, rx: Receiver<Result<Document, OpenError>>, path: PathBuf },
    Failed { name: String, error: String },
    Viewer(Box<Viewer>),
    Batch(Box<Batch>),
}

/// Something being saved in the background.
struct Saving {
    /// How many pictures are being saved (0 when it is one file).
    pictures: usize,
    done: Arc<AtomicUsize>,
    total: usize,
    rx: Receiver<Result<PathBuf, String>>,
}

enum Notice {
    Saved { text: String, path: PathBuf },
    Copied,
    Failed(String),
}

struct PicturesDialog {
    all_pages: bool,
}

pub struct App {
    settings: crate::settings::Settings,
    version: String,
    shots: Option<Shots>,
    feedback: crate::feedback::Feedback,
    fonts: Fonts,
    renderer: Renderer,
    screen: Screen,
    saving: Option<Saving>,
    notice: Option<Notice>,
    pictures: Option<PicturesDialog>,
    generation: u64,
    licensed: bool,
    key_entry: String,
    lang: Lang,
    t: &'static Strings,
}

/// File name for display.
fn file_name(path: &Path) -> String {
    path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| path.display().to_string())
}

/// "4 pages", "1 page".
fn pages_text(n: usize, t: &Strings) -> String {
    if n == 1 { t.page_one.into() } else { fill(t.pages_n, &[("n", &n.to_string())]) }
}

/// "A4", "Letter" or "8.5 × 11 in".
fn paper_name(w: f32, h: f32) -> String {
    let (a, b) = (w.min(h), w.max(h));
    let near = |x: f32, y: f32| (a - x).abs() < 3.0 && (b - y).abs() < 3.0;
    if near(595.3, 841.9) {
        "A4".into()
    } else if near(419.5, 595.3) {
        "A5".into()
    } else if near(612.0, 792.0) {
        "Letter".into()
    } else if near(612.0, 1008.0) {
        "Legal".into()
    } else if near(841.9, 1190.6) {
        "A3".into()
    } else {
        format!("{:.1} × {:.1} in", w / 72.0, h / 72.0)
    }
}

fn show_in_folder(path: &Path) {
    let _ = std::process::Command::new("explorer").arg(format!("/select,{}", path.display())).spawn();
}

fn open_folder(path: &Path) {
    let _ = std::process::Command::new("explorer").arg(path).spawn();
}

impl App {
    fn new(args: &[String], ctx: &egui::Context) -> Self {
        theme::apply(ctx);
        let settings = crate::settings::load();
        // Screenshot mode can pick a language with `--lang xx`.
        let lang_arg = args.iter().position(|a| a == "--lang").and_then(|i| args.get(i + 1));
        let lang = match (args.iter().any(|a| a == "--shots"), lang_arg) {
            (true, Some(code)) => Lang::from_locale(code),
            _ => settings.language.unwrap_or_else(Lang::system),
        };
        theme::install_fonts(ctx, &[lang, Lang::system()]);
        // For checking both looks without changing Windows' setting.
        if let Some(theme) = crate::shots::theme_from_args(args) {
            ctx.set_theme(theme);
        }
        let shots = Shots::from_args(args);
        let licensed = license::verify(&settings.license_key).is_some();
        let mut app = Self {
            settings,
            version: crate::update::current_version(),
            shots,
            feedback: {
                let mut f = crate::feedback::Feedback::default();
                f.set_texts(lang.feedback_texts());
                f
            },
            fonts: Fonts::default(),
            renderer: Renderer::new(ctx),
            screen: Screen::Home,
            saving: None,
            notice: None,
            pictures: None,
            generation: 0,
            licensed,
            key_entry: String::new(),
            lang,
            t: lang.strings(),
        };
        if app.shots.is_some() {
            // Screenshots show the app as a new user first sees it.
            ctx.set_pixels_per_point(1.0);
            app.settings = crate::settings::Settings::default();
            app.version = env!("CARGO_PKG_VERSION").to_owned();
            app.licensed = false;
        } else {
            let files: Vec<PathBuf> = crate::shell::file_args(args).into_iter().map(PathBuf::from).collect();
            app.take_paths(files, ctx);
        }
        app
    }

    /// Saves settings, except in screenshot mode.
    fn save(&self) {
        if self.shots.is_none() {
            crate::settings::save(&self.settings);
        }
    }

    fn set_language(&mut self, lang: Lang, ctx: &egui::Context) {
        self.feedback.set_texts(lang.feedback_texts());
        self.lang = lang;
        self.t = lang.strings();
        theme::install_fonts(ctx, &[lang, Lang::system()]);
        ctx.send_viewport_cmd(egui::ViewportCommand::Title(self.t.window_title.to_owned()));
        self.settings.language = Some(lang);
        self.save();
    }

    // ------------------------------------------------------------ opening

    /// Files or folders from the command line, a drop or a dialog: one
    /// publication opens in the viewer; a folder or several files go to the
    /// folder converter.
    fn take_paths(&mut self, paths: Vec<PathBuf>, ctx: &egui::Context) {
        if paths.is_empty() {
            return;
        }
        if paths.len() == 1 && paths[0].is_file() {
            self.open(paths[0].clone(), ctx);
            return;
        }
        let mut files = Vec::new();
        for p in &paths {
            if p.is_dir() {
                files.extend(export::find_publications(p));
            } else if export::is_publication(p) {
                files.push(p.clone());
            }
        }
        let root = (paths.len() == 1 && paths[0].is_dir()).then(|| paths[0].clone());
        let base = root.clone().or_else(|| paths[0].parent().map(Path::to_path_buf));
        self.start_batch_screen(root, base, files);
    }

    fn start_batch_screen(&mut self, root: Option<PathBuf>, base: Option<PathBuf>, files: Vec<PathBuf>) {
        let files = files
            .into_iter()
            .map(|path| {
                let shown = base
                    .as_ref()
                    .and_then(|b| path.strip_prefix(b).ok())
                    .map(|p| p.display().to_string())
                    .unwrap_or_else(|| file_name(&path));
                BatchFile {
                    path,
                    shown,
                    state: FileState::Waiting,
                }
            })
            .collect();
        self.screen = Screen::Batch(Box::new(Batch {
            root,
            files,
            running: None,
            finished: false,
            out_dir: None,
        }));
    }

    fn open(&mut self, path: PathBuf, ctx: &egui::Context) {
        let (tx, rx) = channel();
        let fonts = self.fonts.clone();
        let p = path.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let result = pubdoc::open(&p, &fonts);
            let _ = tx.send(result);
            ctx.request_repaint();
        });
        self.notice = None;
        self.pictures = None;
        self.screen = Screen::Opening {
            name: file_name(&path),
            rx,
            path,
        };
    }

    fn show_document(&mut self, path: PathBuf, doc: Document) {
        self.renderer.clear();
        self.generation += 1;
        let n = doc.pages.len();
        let doc = Arc::new(doc);
        for page in 0..n {
            self.renderer.request(Job {
                generation: self.generation,
                doc: doc.clone(),
                page,
                width: (theme::THUMB_WIDTH * 2.0) as u32,
                thumb: true,
            });
        }
        self.settings.remember(&path.display().to_string());
        self.save();
        self.screen = Screen::Viewer(Box::new(Viewer {
            name: file_name(&path),
            path,
            doc,
            generation: self.generation,
            page: 0,
            zoom: if self.settings.fit_width { Zoom::FitWidth } else { Zoom::FitPage },
            thumbs: vec![None; n],
            view: None,
            asked: None,
            scroll_thumb: false,
            text_menu: false,
        }));
    }

    fn pick_file(&mut self, ctx: &egui::Context) {
        if let Some(path) = rfd::FileDialog::new()
            .set_title(self.t.open_file)
            .add_filter(self.t.filter_publisher, &["pub"])
            .pick_file()
        {
            self.open(path, ctx);
        }
    }

    fn pick_folder(&mut self, ctx: &egui::Context) {
        if let Some(dir) = rfd::FileDialog::new().set_title(self.t.folder_title).pick_folder() {
            self.take_paths(vec![dir], ctx);
        }
    }

    /// Picks up finished background work.
    fn poll(&mut self, ctx: &egui::Context) {
        if let Screen::Opening { rx, path, name } = &self.screen {
            if let Ok(result) = rx.try_recv() {
                let path = path.clone();
                match result {
                    Ok(doc) => self.show_document(path, doc),
                    Err(e) => {
                        self.screen = Screen::Failed {
                            name: name.clone(),
                            error: e.tag(),
                        }
                    }
                }
            }
        }
        for done in self.renderer.finished() {
            let Screen::Viewer(v) = &mut self.screen else { continue };
            if done.generation != v.generation {
                continue;
            }
            let Some(image) = done.image else { continue };
            let tex = ctx.load_texture(format!("page-{}-{}", done.page, done.thumb), image, egui::TextureOptions::LINEAR);
            if done.thumb {
                if let Some(slot) = v.thumbs.get_mut(done.page) {
                    *slot = Some(tex);
                }
            } else if let Some((page, width)) = v.asked {
                if page == done.page {
                    v.view = Some((page, width, tex));
                }
            }
        }
        if let Some(saving) = &self.saving {
            if let Ok(result) = saving.rx.try_recv() {
                let pictures = saving.pictures;
                self.notice = Some(match result {
                    Ok(path) => Notice::Saved {
                        text: if pictures == 0 {
                            fill(self.t.saved_file, &[("name", &file_name(&path))])
                        } else {
                            fill(self.t.saved_pictures, &[("n", &pictures.to_string())])
                        },
                        path,
                    },
                    Err(e) => Notice::Failed(e),
                });
                self.saving = None;
            }
        }
        if let (Screen::Batch(b), None) = (&mut self.screen, &self.shots) {
            let mut ended = false;
            if let Some((rx, _)) = &b.running {
                loop {
                    match rx.try_recv() {
                        Ok((i, state)) => {
                            if let Some(f) = b.files.get_mut(i) {
                                f.state = state;
                            }
                        }
                        Err(std::sync::mpsc::TryRecvError::Empty) => break,
                        Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                            ended = true;
                            break;
                        }
                    }
                }
            }
            if ended {
                b.running = None;
                b.finished = true;
                for f in &mut b.files {
                    if matches!(f.state, FileState::Working) {
                        f.state = FileState::Waiting;
                    }
                }
            }
        }
    }

    // ------------------------------------------------------------- saving

    fn save_pdf(&mut self, ctx: &egui::Context) {
        let Screen::Viewer(v) = &self.screen else { return };
        if self.saving.is_some() {
            return;
        }
        let stem = v.path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "Publication".into());
        let mut dialog = rfd::FileDialog::new()
            .set_title(self.t.save_as_pdf)
            .add_filter("PDF", &["pdf"])
            .set_file_name(format!("{stem}.pdf"));
        if let Some(dir) = v.path.parent() {
            dialog = dialog.set_directory(dir);
        }
        let Some(target) = dialog.save_file() else { return };
        let doc = v.doc.clone();
        let total = doc.pages.len();
        let (tx, rx) = channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let result = export::save_pdf(&doc, &target).map(|_| target);
            let _ = tx.send(result);
            ctx.request_repaint();
        });
        self.notice = None;
        self.saving = Some(Saving {
            pictures: 0,
            done: Arc::new(AtomicUsize::new(0)),
            total,
            rx,
        });
    }

    fn save_pictures(&mut self, all_pages: bool, ctx: &egui::Context) {
        let Screen::Viewer(v) = &self.screen else { return };
        let mut dialog = rfd::FileDialog::new().set_title(self.t.pictures_folder_title);
        if let Some(dir) = v.path.parent() {
            dialog = dialog.set_directory(dir);
        }
        let Some(dir) = dialog.pick_folder() else { return };
        let doc = v.doc.clone();
        let stem = v.path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "Page".into());
        let pages: Vec<usize> = if all_pages { (0..doc.pages.len()).collect() } else { vec![v.page] };
        let format = if self.settings.picture_format == "jpg" { PictureFormat::Jpg } else { PictureFormat::Png };
        let dpi = self.settings.picture_dpi.clamp(*DPI_RANGE.start(), *DPI_RANGE.end()) as f32;
        let targets = export::picture_paths(&dir, &stem, &pages, doc.pages.len(), format);
        let total = pages.len();
        let done = Arc::new(AtomicUsize::new(0));
        let counter = done.clone();
        let (tx, rx) = channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let mut result = Ok(targets.first().cloned().unwrap_or_default());
            for (page, target) in pages.iter().zip(&targets) {
                let page = &doc.pages[*page];
                let dpi = dpi.min(export::max_dpi(page));
                let saved = export::render(page, dpi)
                    .and_then(|(w, h, rgba)| export::encode(w, h, rgba, format))
                    .and_then(|bytes| export::write_atomic(target, &bytes));
                if let Err(e) = saved {
                    result = Err(e);
                    break;
                }
                counter.fetch_add(1, Ordering::Relaxed);
                ctx.request_repaint();
            }
            let _ = tx.send(result);
            ctx.request_repaint();
        });
        self.notice = None;
        self.saving = Some(Saving {
            pictures: if total == 1 { 0 } else { total },
            done,
            total,
            rx,
        });
    }

    fn save_text(&mut self) {
        let Screen::Viewer(v) = &self.screen else { return };
        let stem = v.path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "Publication".into());
        let mut dialog = rfd::FileDialog::new()
            .set_title(self.t.save_text_title)
            .add_filter(self.t.text, &["txt"])
            .set_file_name(format!("{stem}.txt"));
        if let Some(dir) = v.path.parent() {
            dialog = dialog.set_directory(dir);
        }
        let Some(target) = dialog.save_file() else { return };
        self.notice = Some(match export::save_text(&v.doc, &target) {
            Ok(()) => Notice::Saved {
                text: fill(self.t.saved_file, &[("name", &file_name(&target))]),
                path: target,
            },
            Err(e) => Notice::Failed(e),
        });
    }

    fn copy_text(&mut self) {
        let Screen::Viewer(v) = &self.screen else { return };
        self.notice = Some(match crate::clipboard::copy_text(&v.doc.text()) {
            Ok(()) => Notice::Copied,
            Err(e) => Notice::Failed(fill(self.t.copy_failed, &[("error", &self.t.error(&e))])),
        });
    }

    // -------------------------------------------------------------- batch

    fn start_batch(&mut self, ctx: &egui::Context) {
        let out_dir = if self.settings.batch_to_folder {
            let chosen = PathBuf::from(&self.settings.batch_folder);
            if self.settings.batch_folder.is_empty() || !chosen.is_dir() {
                match rfd::FileDialog::new().set_title(self.t.pdf_folder_title).pick_folder() {
                    Some(d) => {
                        self.settings.batch_folder = d.display().to_string();
                        self.save();
                        Some(d)
                    }
                    None => return,
                }
            } else {
                Some(chosen)
            }
        } else {
            None
        };
        let licensed = self.licensed;
        let Screen::Batch(b) = &mut self.screen else { return };
        let pending: Vec<usize> = b
            .files
            .iter()
            .enumerate()
            .filter(|(_, f)| !matches!(f.state, FileState::Done { .. }))
            .map(|(i, _)| i)
            .collect();
        let allowed = license::batch_allowance(pending.len(), licensed);
        for (n, &i) in pending.iter().enumerate() {
            b.files[i].state = if n < allowed { FileState::Waiting } else { FileState::Skipped };
        }
        let jobs: Vec<(usize, PathBuf, PathBuf)> = pending
            .iter()
            .take(allowed)
            .map(|&i| {
                let src = b.files[i].path.clone();
                let dst = export::pdf_target(&src, b.root.as_deref(), out_dir.as_deref());
                (i, src, dst)
            })
            .collect();
        b.out_dir = out_dir.or_else(|| b.root.clone()).or_else(|| b.files.first().and_then(|f| f.path.parent().map(Path::to_path_buf)));
        let stop = Arc::new(AtomicBool::new(false));
        let (tx, rx) = channel();
        let fonts = self.fonts.clone();
        let flag = stop.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            for (i, src, dst) in jobs {
                if flag.load(Ordering::Relaxed) {
                    break;
                }
                let _ = tx.send((i, FileState::Working));
                ctx.request_repaint();
                let state = match export::convert_file(&src, &dst, &fonts) {
                    Ok(pages) => FileState::Done { pages },
                    Err(e) => FileState::Failed(e),
                };
                if tx.send((i, state)).is_err() {
                    return;
                }
                ctx.request_repaint();
            }
        });
        b.running = Some((rx, stop));
        b.finished = false;
    }

    // ------------------------------------------------------------- scenes

    /// Puts the app into made-up state number `scene` (0-based) for a Store
    /// screenshot. Fill the window with believable content; start nothing
    /// real.
    fn show_scene(&mut self, scene: usize, ctx: &egui::Context) {
        self.notice = None;
        self.saving = None;
        self.pictures = None;
        match scene {
            0 | 1 => {
                let doc = crate::scenes::newsletter();
                self.show_document_now(PathBuf::from(r"C:\Users\Ann\Documents\Garden club\Spring newsletter.pub"), doc, ctx);
                if scene == 1 {
                    if let Screen::Viewer(v) = &mut self.screen {
                        v.page = 1;
                    }
                    self.pictures = Some(PicturesDialog { all_pages: true });
                    self.settings.picture_dpi = 300;
                } else {
                    self.notice = Some(Notice::Saved {
                        text: fill(self.t.saved_file, &[("name", "Spring newsletter.pdf")]),
                        path: PathBuf::new(),
                    });
                }
            }
            _ => {
                let root = PathBuf::from(r"C:\Users\Ann\Documents\St Mary's parish");
                let files: Vec<PathBuf> = crate::scenes::BATCH_FILES.iter().map(|(f, _)| root.join(f)).collect();
                self.start_batch_screen(Some(root.clone()), Some(root.clone()), files);
                let Screen::Batch(b) = &mut self.screen else { return };
                let running = scene == 2;
                for (i, f) in b.files.iter_mut().enumerate() {
                    let (_, pages) = crate::scenes::BATCH_FILES[i];
                    f.state = match pages {
                        _ if running && i == 7 => FileState::Working,
                        _ if running && i > 7 => FileState::Waiting,
                        Some(n) => FileState::Done { pages: n },
                        None => FileState::Failed(OpenError::Damaged.tag()),
                    };
                }
                b.finished = !running;
                b.out_dir = Some(root);
                if running {
                    let (_tx, rx) = channel();
                    b.running = Some((rx, Arc::new(AtomicBool::new(false))));
                }
            }
        }
    }

    /// Opens a made-up document with its thumbnails drawn up front, so a
    /// screenshot never shows a page still loading.
    fn show_document_now(&mut self, path: PathBuf, doc: Document, ctx: &egui::Context) {
        self.show_document(path, doc);
        self.renderer.clear();
        let Screen::Viewer(v) = &mut self.screen else { return };
        for i in 0..v.doc.pages.len() {
            if let Some(img) = renderer::render_image(&v.doc, i, (theme::THUMB_WIDTH * 2.0) as u32) {
                v.thumbs[i] = Some(ctx.load_texture(format!("thumb-{i}"), img, egui::TextureOptions::LINEAR));
            }
        }
    }

    // --------------------------------------------------------------- keys

    fn keys(&mut self, ctx: &egui::Context) {
        if self.shots.is_some() || ctx.memory(|m| m.focused().is_some()) || self.pictures.is_some() {
            return;
        }
        let (open, save, next, prev, first, last, zoom_in, zoom_out, fit) = ctx.input_mut(|i| {
            let ctrl = egui::Modifiers::COMMAND;
            (
                i.consume_key(ctrl, egui::Key::O),
                i.consume_key(ctrl, egui::Key::S),
                i.key_pressed(egui::Key::ArrowRight) || i.key_pressed(egui::Key::PageDown),
                i.key_pressed(egui::Key::ArrowLeft) || i.key_pressed(egui::Key::PageUp),
                i.key_pressed(egui::Key::Home),
                i.key_pressed(egui::Key::End),
                i.consume_key(ctrl, egui::Key::Plus) || i.consume_key(ctrl, egui::Key::Equals),
                i.consume_key(ctrl, egui::Key::Minus),
                i.consume_key(ctrl, egui::Key::Num0),
            )
        });
        if open {
            self.pick_file(ctx);
        }
        if save {
            self.save_pdf(ctx);
        }
        let ppp = ctx.pixels_per_point();
        let Screen::Viewer(v) = &mut self.screen else { return };
        let n = v.doc.pages.len();
        let before = v.page;
        if next && v.page + 1 < n {
            v.page += 1;
        }
        if prev && v.page > 0 {
            v.page -= 1;
        }
        if first {
            v.page = 0;
        }
        if last {
            v.page = n.saturating_sub(1);
        }
        if v.page != before {
            v.scroll_thumb = true;
        }
        if zoom_in || zoom_out {
            let current = current_zoom(v, ppp);
            v.zoom = Zoom::Scale(zoom_step(current, zoom_in));
        }
        if fit {
            v.zoom = Zoom::FitPage;
        }
    }

    fn take_drops(&mut self, ctx: &egui::Context) {
        let dropped: Vec<PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).filter(|p| !p.as_os_str().is_empty()).collect());
        if dropped.is_empty() || self.shots.is_some() {
            return;
        }
        let busy = matches!(&self.screen, Screen::Batch(b) if b.running.is_some());
        if !busy {
            self.take_paths(dropped, ctx);
        }
    }

    // ----------------------------------------------------------------- UI

    fn main_ui(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        match &self.screen {
            Screen::Home | Screen::Opening { .. } | Screen::Failed { .. } => self.home_ui(ui),
            Screen::Viewer(_) => self.viewer_ui(ui, &ctx),
            Screen::Batch(_) => self.batch_ui(ui, &ctx),
        }
        // Dragging files over the window: say what dropping does.
        let hovering = ctx.input(|i| !i.raw.hovered_files.is_empty());
        if hovering {
            let p = theme::palette(&ctx);
            let rect = ctx.content_rect().shrink(10.0);
            let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::new("drop")));
            painter.rect_filled(rect, theme::CARD_RADIUS, p.accent_soft.gamma_multiply(0.92));
            painter.rect_stroke(rect, theme::CARD_RADIUS, egui::Stroke::new(2.0, p.accent), egui::StrokeKind::Inside);
            painter.text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                self.t.drop_overlay,
                egui::FontId::new(theme::TITLE_SIZE, theme::semibold()),
                p.accent_text,
            );
        }
    }

    fn home_ui(&mut self, ui: &mut egui::Ui) {
        let p = theme::palette(ui.ctx());
        let ctx = ui.ctx().clone();
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(p.bg).inner_margin(egui::Margin::same(16)))
            .show(ui, |ui| {
                let avail = ui.available_size();
                let card_h = 280.0f32.min(avail.y);
                let recent: Vec<String> = self.settings.recent.iter().filter(|r| Path::new(r).is_file()).cloned().collect();
                let recent_h = if recent.is_empty() { 0.0 } else { 12.0 + 48.0 + recent.len() as f32 * 32.0 };
                let top = ((avail.y - card_h - recent_h) / 2.0 - 16.0).max(0.0);
                ui.add_space(top);
                let width = avail.x.min(760.0);
                let pad = (avail.x - width) / 2.0;
                ui.horizontal(|ui| {
                    ui.add_space(pad);
                    ui.vertical(|ui| {
                        ui.set_width(width);
                        theme::card(p).show(ui, |ui| {
                            ui.set_width(width - 32.0);
                            ui.set_min_height(card_h - 24.0);
                            ui.horizontal(|ui| {
                                let (motif, _) = ui.allocate_exact_size(vec2(240.0, card_h - 24.0), Sense::hover());
                                theme::paint_motif(ui.painter(), motif.center(), p);
                                ui.add_space(16.0);
                                ui.vertical(|ui| {
                                    ui.add_space(40.0);
                                    self.home_message(ui, &ctx, p);
                                });
                            });
                        });
                        if !recent.is_empty() {
                            ui.add_space(12.0);
                            theme::card(p).show(ui, |ui| {
                                ui.set_width(width - 32.0);
                                theme::section_label(ui, self.t.recent_files, p);
                                for r in &recent {
                                    let path = PathBuf::from(r);
                                    if recent_row(ui, &path, p).clicked() {
                                        self.open(path, &ctx);
                                    }
                                }
                            });
                        }
                    });
                });
            });
    }

    fn home_message(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, p: theme::Palette) {
        enum Next {
            None,
            File,
            Folder,
        }
        let mut next = Next::None;
        let t = self.t;
        match &self.screen {
            Screen::Opening { name, .. } => {
                ui.label(RichText::new(fill(t.opening, &[("name", name)])).font(theme::title()).color(p.text));
                ui.add_space(8.0);
                ui.label(RichText::new(t.reading_pages).color(p.muted));
                ui.add_space(16.0);
                let (rect, _) = ui.allocate_exact_size(vec2(320.0, 6.0), Sense::hover());
                theme::progress_track(ui.painter(), rect, None, ui.input(|i| i.time), p);
                ctx.request_repaint();
            }
            Screen::Failed { name, error } => {
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(vec2(20.0, 28.0), Sense::hover());
                    theme::paint_icon(ui.painter(), r.center(), Icon::Alert, p.error);
                    ui.label(RichText::new(fill(t.cant_open, &[("name", name)])).font(theme::title()).color(p.text));
                });
                ui.add_space(8.0);
                ui.add(egui::Label::new(RichText::new(t.error(error)).color(p.muted)).wrap());
                ui.add_space(20.0);
                ui.horizontal(|ui| {
                    if ui.add(theme::primary_button(p, t.open_another, true, 200.0)).clicked() {
                        next = Next::File;
                    }
                    ui.add_space(8.0);
                    if ui.add(theme::secondary_button(p, t.convert_folder).min_size(vec2(0.0, theme::PRIMARY_HEIGHT))).clicked() {
                        next = Next::Folder;
                    }
                });
            }
            _ => {
                ui.label(RichText::new(t.open_file).font(theme::title()).color(p.text));
                ui.add_space(8.0);
                ui.add(
                    egui::Label::new(
                        RichText::new(t.home_hint).color(p.muted),
                    )
                    .wrap(),
                );
                ui.add_space(20.0);
                ui.horizontal(|ui| {
                    if ui.add(theme::primary_button(p, t.open_file, true, 220.0)).clicked() {
                        next = Next::File;
                    }
                    ui.add_space(8.0);
                    if ui.add(theme::secondary_button(p, t.convert_folder).min_size(vec2(0.0, theme::PRIMARY_HEIGHT))).clicked() {
                        next = Next::Folder;
                    }
                });
                ui.add_space(14.0);
                ui.label(RichText::new(t.home_note).font(theme::small()).color(p.muted));
            }
        }
        match next {
            Next::File => self.pick_file(ctx),
            Next::Folder => self.pick_folder(ctx),
            Next::None => {}
        }
    }

    // ------------------------------------------------------------- viewer

    fn viewer_bar(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let p = theme::palette(ctx);
        let Screen::Viewer(v) = &self.screen else { return };
        let name = v.name.clone();
        let t = self.t;
        let first = &v.doc.pages[0];
        let detail = format!("{}  ·  {}", pages_text(v.doc.pages.len(), t), paper_name(first.width, first.height));
        let menu_open = v.text_menu;
        let mut action = None;
        let mut text_rect = Rect::NOTHING;
        ui.horizontal_centered(|ui| {
            let (r, _) = ui.allocate_exact_size(vec2(20.0, 28.0), Sense::hover());
            theme::paint_icon(ui.painter(), r.center(), Icon::Page, p.accent);
            ui.vertical(|ui| {
                ui.add_space(2.0);
                let g = theme::truncated(ui.painter(), &name, egui::FontId::new(15.0, theme::semibold()), p.text, 300.0);
                let (r, _) = ui.allocate_exact_size(g.size(), Sense::hover());
                ui.painter().galley(r.min, g, p.text);
                ui.label(RichText::new(detail).font(theme::small()).color(p.muted));
            });
            ui.add_space(16.0);
            self.status_area(ui, p);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let busy = self.saving.is_some();
                if ui.add_enabled(!busy, theme::primary_button(p, t.save_as_pdf, !busy, 150.0)).on_hover_text("Ctrl+S").clicked() {
                    action = Some("pdf");
                }
                ui.add_space(4.0);
                let text_resp = ui.add_enabled_ui(!busy, |ui| theme::icon_text_button(ui, Icon::Text, t.text, p)).inner;
                text_rect = text_resp.rect;
                if text_resp.clicked() {
                    action = Some("text-menu");
                }
                if ui.add_enabled_ui(!busy, |ui| theme::icon_text_button(ui, Icon::Picture, t.pictures, p)).inner.clicked() {
                    action = Some("pictures");
                }
                if theme::icon_text_button(ui, Icon::Folder, t.open, p).on_hover_text("Ctrl+O").clicked() {
                    action = Some("open");
                }
            });
        });
        if menu_open && action.is_none() {
            let area = egui::Area::new(egui::Id::new("text-menu"))
                .order(egui::Order::Foreground)
                .fixed_pos(pos2(text_rect.right() - 210.0, text_rect.bottom() + 6.0))
                .show(ctx, |ui| {
                    theme::card(p).inner_margin(egui::Margin::same(6)).show(ui, |ui| {
                        ui.set_width(198.0);
                        if menu_row(ui, Icon::Copy, t.copy_all_text, p).clicked() {
                            action = Some("copy");
                        }
                        if menu_row(ui, Icon::Text, t.save_txt, p).clicked() {
                            action = Some("txt");
                        }
                    });
                });
            let pointer = ctx.input(|i| i.pointer.interact_pos()).unwrap_or_default();
            let clicked_away = ctx.input(|i| i.pointer.any_click()) && !area.response.rect.contains(pointer) && !text_rect.contains(pointer);
            if (clicked_away || ctx.input(|i| i.key_pressed(egui::Key::Escape))) && action.is_none() {
                self.close_text_menu();
            }
        }
        match action {
            Some("pdf") => self.save_pdf(ctx),
            Some("pictures") => self.pictures = Some(PicturesDialog { all_pages: true }),
            Some("open") => self.pick_file(ctx),
            Some("text-menu") => {
                if let Screen::Viewer(v) = &mut self.screen {
                    v.text_menu = !v.text_menu;
                }
            }
            Some("copy") => {
                self.close_text_menu();
                self.copy_text();
            }
            Some("txt") => {
                self.close_text_menu();
                self.save_text();
            }
            _ => {}
        }
    }

    fn close_text_menu(&mut self) {
        if let Screen::Viewer(v) = &mut self.screen {
            v.text_menu = false;
        }
    }

    /// Saving progress or the result of the last save, in the top bar where
    /// the user just clicked.
    fn status_area(&mut self, ui: &mut egui::Ui, p: theme::Palette) {
        let t = self.t;
        if let Some(s) = &self.saving {
            let done = s.done.load(Ordering::Relaxed);
            let label = if s.total > 1 && done > 0 {
                fill(t.saving_n, &[("a", &done.min(s.total).to_string()), ("b", &s.total.to_string())])
            } else {
                t.saving.to_owned()
            };
            theme::status_pill(ui, Status::Working, &label, p);
            let (rect, _) = ui.allocate_exact_size(vec2(120.0, 6.0), Sense::hover());
            let fraction = (s.total > 1 && done > 0).then(|| done as f32 / s.total as f32);
            theme::progress_track(ui.painter(), rect, fraction, ui.input(|i| i.time), p);
            ui.ctx().request_repaint();
            return;
        }
        let mut dismiss = false;
        match &self.notice {
            Some(Notice::Saved { text, path }) => {
                theme::status_pill(ui, Status::Done, text, p);
                if theme::link(ui, t.show_in_folder, p).clicked() {
                    show_in_folder(path);
                }
                if theme::icon_button(ui, Icon::Close, p).on_hover_text(t.dismiss).clicked() {
                    dismiss = true;
                }
            }
            Some(Notice::Copied) => {
                theme::status_pill(ui, Status::Done, t.text_copied, p);
            }
            Some(Notice::Failed(e)) => {
                let e = &t.error(e);
                theme::status_pill(ui, Status::Failed, t.not_saved, p);
                let g = theme::truncated(ui.painter(), e, theme::small(), p.error, 260.0);
                let (r, resp) = ui.allocate_exact_size(g.size(), Sense::hover());
                ui.painter().galley(r.min, g, p.error);
                resp.on_hover_text(e);
                if theme::icon_button(ui, Icon::Close, p).on_hover_text(t.dismiss).clicked() {
                    dismiss = true;
                }
            }
            None => {}
        }
        if dismiss {
            self.notice = None;
        }
    }

    fn viewer_ui(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let p = theme::palette(ctx);
        let bar = egui::Panel::top("viewer-bar")
            .frame(egui::Frame::new().fill(p.surface).inner_margin(egui::Margin::symmetric(16, 8)))
            .exact_size(BAR_HEIGHT)
            .show(ui, |ui| self.viewer_bar(ui, ctx));
        theme::rule_below(ui.painter(), bar.response.rect, p);
        let thumbs = egui::Panel::left("thumbs")
            .frame(egui::Frame::new().fill(p.surface).inner_margin(egui::Margin::symmetric(0, 12)))
            .exact_size(theme::THUMB_PANEL)
            .resizable(false)
            .show(ui, |ui| self.thumbs_ui(ui, p));
        theme::rule_right(ui.painter(), thumbs.response.rect, p);
        let tools = egui::Panel::bottom("view-tools")
            .frame(egui::Frame::new().fill(p.surface).inner_margin(egui::Margin::symmetric(16, 8)))
            .show(ui, |ui| self.view_tools(ui, p));
        theme::rule_above(ui.painter(), tools.response.rect, p);
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(p.canvas))
            .show(ui, |ui| self.canvas_ui(ui, ctx, p));
        self.pictures_dialog(ctx, p);
    }

    fn thumbs_ui(&mut self, ui: &mut egui::Ui, p: theme::Palette) {
        let Screen::Viewer(v) = &mut self.screen else { return };
        let mut chosen = None;
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            ui.vertical_centered(|ui| {
                for (i, page) in v.doc.pages.iter().enumerate() {
                    let w = theme::THUMB_WIDTH;
                    let h = w * page.height / page.width.max(1.0);
                    let (rect, resp) = ui.allocate_exact_size(vec2(w, h), Sense::click());
                    let current = i == v.page;
                    theme::page_sheet(ui.painter(), rect, p);
                    if let Some(Some(tex)) = v.thumbs.get(i) {
                        ui.painter().image(tex.id(), rect, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), egui::Color32::WHITE);
                    }
                    theme::thumb_frame(ui.painter(), rect, current, resp.hovered(), p);
                    if page.notes.needs_warning() {
                        let c = rect.right_top() + vec2(-12.0, 12.0);
                        ui.painter().circle_filled(c, 10.0, p.warn_soft);
                        theme::paint_icon(ui.painter(), c, Icon::Warning, p.warn);
                    }
                    if current && v.scroll_thumb {
                        resp.scroll_to_me(Some(Align::Center));
                        v.scroll_thumb = false;
                    }
                    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        chosen = Some(i);
                    }
                    ui.add_space(4.0);
                    let color = if current { p.accent_text } else { p.muted };
                    ui.label(RichText::new((i + 1).to_string()).font(theme::small()).color(color));
                    ui.add_space(8.0);
                }
            });
        });
        if let Some(i) = chosen {
            v.page = i;
        }
    }

    fn view_tools(&mut self, ui: &mut egui::Ui, p: theme::Palette) {
        let ppp = ui.ctx().pixels_per_point();
        let t = self.t;
        let Screen::Viewer(v) = &mut self.screen else { return };
        let n = v.doc.pages.len();
        let mut fit_width = None;
        ui.horizontal_centered(|ui| {
            ui.add_enabled_ui(v.page > 0, |ui| {
                if theme::icon_button(ui, Icon::ChevronLeft, p).on_hover_text(t.prev_page_tip).clicked() {
                    v.page -= 1;
                    v.scroll_thumb = true;
                }
            });
            let label = ui.painter().layout_no_wrap(fill(t.page_of, &[("a", &(v.page + 1).to_string()), ("b", &n.to_string())]), theme::body(), p.text);
            let (r, _) = ui.allocate_exact_size(vec2(label.size().x.max(84.0), 24.0), Sense::hover());
            ui.painter().galley(r.center() - label.size() / 2.0, label, p.text);
            ui.add_enabled_ui(v.page + 1 < n, |ui| {
                if theme::icon_button(ui, Icon::ChevronRight, p).on_hover_text(t.next_page_tip).clicked() {
                    v.page += 1;
                    v.scroll_thumb = true;
                }
            });
            ui.add_space(16.0);
            let selected = match v.zoom {
                Zoom::FitPage => 0,
                Zoom::FitWidth => 1,
                Zoom::Scale(_) => 2,
            };
            ui.scope(|ui| {
                ui.set_width(220.0);
                if let Some(i) = theme::segmented(ui, egui::Id::new("fit"), &[t.whole_page, t.page_width], selected, p) {
                    v.zoom = if i == 0 { Zoom::FitPage } else { Zoom::FitWidth };
                    fit_width = Some(i == 1);
                }
            });
            ui.add_space(8.0);
            let current = current_zoom(v, ppp);
            if theme::icon_button(ui, Icon::Minus, p).on_hover_text(t.zoom_out_tip).clicked() {
                v.zoom = Zoom::Scale(zoom_step(current, false));
            }
            let g = ui.painter().layout_no_wrap(format!("{:.0}%", current * 100.0), theme::body(), p.text);
            let (r, _) = ui.allocate_exact_size(vec2(48.0, 24.0), Sense::hover());
            ui.painter().galley(r.center() - g.size() / 2.0, g, p.text);
            if theme::icon_button(ui, Icon::Plus, p).on_hover_text(t.zoom_in_tip).clicked() {
                v.zoom = Zoom::Scale(zoom_step(current, true));
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let page = &v.doc.pages[v.page];
                if page.notes.missing_pictures > 0 {
                    let n = page.notes.missing_pictures;
                    let text = fill(t.pictures_missing, &[("n", &n.to_string())]);
                    theme::status_pill(ui, Status::Warning, &text, p).on_hover_text(t.pictures_missing_tip);
                }
                let fonts = v.doc.substituted_fonts();
                if !fonts.is_empty() {
                    let note = fill(t.fonts_replaced, &[("n", &fonts.len().to_string())]);
                    theme::pill(ui, &note, p.muted, p.track)
                        .on_hover_text(fill(t.fonts_replaced_tip, &[("fonts", &fonts.join(", "))]));
                }
                ui.add(
                    egui::Label::new(
                        RichText::new(t.redraw_note)
                            .font(theme::small())
                            .color(p.muted),
                    )
                    .truncate(),
                )
                .on_hover_text(t.redraw_note);
            });
        });
        if let Some(w) = fit_width {
            self.settings.fit_width = w;
            self.save();
        }
    }

    fn canvas_ui(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, p: theme::Palette) {
        let Screen::Viewer(v) = &mut self.screen else { return };
        let page = &v.doc.pages[v.page];
        let view = ui.available_size();
        let scale = page_scale(v.zoom, (page.width, page.height), view);
        let size = vec2(page.width * scale, page.height * scale);
        // Ask for a picture matching the screen pixels (rounded, so small
        // resizes do not redraw).
        let ppp = ctx.pixels_per_point();
        let want = ((size.x * ppp / 32.0).round() * 32.0).clamp(64.0, 8000.0) as u32;
        let have = v.view.as_ref().filter(|(pg, _, _)| *pg == v.page).map(|(_, w, _)| *w);
        if v.asked != Some((v.page, want)) && have != Some(want) {
            self.renderer.request(Job {
                generation: v.generation,
                doc: v.doc.clone(),
                page: v.page,
                width: want,
                thumb: false,
            });
            v.asked = Some((v.page, want));
        }
        if self.shots.is_some() && have != Some(want) {
            // Screenshots: draw the page now rather than a moment later.
            if let Some(img) = renderer::render_image(&v.doc, v.page, want) {
                v.view = Some((v.page, want, ctx.load_texture("page-now", img, egui::TextureOptions::LINEAR)));
            }
        }
        egui::ScrollArea::both().auto_shrink([false, false]).show(ui, |ui| {
            let total = vec2(size.x + theme::CANVAS_MARGIN * 2.0, size.y + theme::CANVAS_MARGIN * 2.0).max(view);
            let (area, _) = ui.allocate_exact_size(total, Sense::hover());
            let rect = Rect::from_center_size(pos2(area.center().x, area.top() + total.y / 2.0), size);
            theme::page_sheet(ui.painter(), rect, p);
            let tex = v
                .view
                .as_ref()
                .filter(|(pg, _, _)| *pg == v.page)
                .map(|(_, _, t)| t.id())
                .or_else(|| v.thumbs.get(v.page).and_then(|t| t.as_ref()).map(|t| t.id()));
            if let Some(id) = tex {
                ui.painter().image(id, rect, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), egui::Color32::WHITE);
            }
        });
    }

    fn pictures_dialog(&mut self, ctx: &egui::Context, p: theme::Palette) {
        let t = self.t;
        let Some(dialog) = &mut self.pictures else { return };
        let Screen::Viewer(v) = &self.screen else { return };
        let n = v.doc.pages.len();
        let page = &v.doc.pages[v.page];
        let mut save = None;
        let mut close = false;
        let modal = egui::Modal::new(egui::Id::new("pictures"))
            .frame(theme::card(p).inner_margin(egui::Margin::same(20)))
            .show(ctx, |ui| {
                ui.set_width(400.0);
                ui.label(RichText::new(t.save_pictures_title).font(theme::title()).color(p.text));
                ui.add_space(16.0);
                theme::section_label(ui, t.format_label, p);
                let fmt = usize::from(self.settings.picture_format == "jpg");
                if let Some(i) = theme::segmented(ui, egui::Id::new("format"), &["PNG", "JPG"], fmt, p) {
                    self.settings.picture_format = if i == 1 { "jpg".into() } else { "png".into() };
                }
                ui.add_space(12.0);
                theme::section_label(ui, t.resolution, p);
                ui.horizontal(|ui| {
                    ui.add_sized(
                        vec2(96.0, theme::CONTROL_HEIGHT),
                        egui::DragValue::new(&mut self.settings.picture_dpi).range(DPI_RANGE).speed(2.0).suffix(" dpi"),
                    );
                    ui.add_space(8.0);
                    for preset in DPI_PRESETS {
                        if theme::chip(ui, &preset.to_string(), self.settings.picture_dpi == preset, p).clicked() {
                            self.settings.picture_dpi = preset;
                        }
                    }
                });
                let (w, h) = export::pixel_size(page, self.settings.picture_dpi as f32);
                ui.add(
                    egui::Label::new(
                        RichText::new(fill(t.pixel_hint, &[("w", &w.to_string()), ("h", &h.to_string())]))
                            .font(theme::small())
                            .color(p.muted),
                    )
                    .wrap(),
                );
                ui.add_space(12.0);
                if n > 1 {
                    theme::section_label(ui, t.pages, p);
                    let all = fill(t.all_pages, &[("n", &n.to_string())]);
                    let this = fill(t.page_only, &[("n", &(v.page + 1).to_string())]);
                    if let Some(i) = theme::segmented(ui, egui::Id::new("which"), &[all.as_str(), this.as_str()], usize::from(!dialog.all_pages), p) {
                        dialog.all_pages = i == 0;
                    }
                    ui.add_space(16.0);
                }
                ui.horizontal(|ui| {
                    if ui.add(theme::primary_button(p, t.choose_folder_save, true, 230.0)).clicked() {
                        save = Some(dialog.all_pages || n == 1);
                    }
                    ui.add_space(8.0);
                    if ui.add(theme::secondary_button(p, t.cancel).min_size(vec2(0.0, theme::PRIMARY_HEIGHT))).clicked() {
                        close = true;
                    }
                });
            });
        if modal.should_close() {
            close = true;
        }
        if let Some(all) = save {
            self.pictures = None;
            self.save();
            self.save_pictures(all, ctx);
        } else if close {
            self.pictures = None;
            self.save();
        }
    }

    // -------------------------------------------------------------- batch

    fn batch_ui(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let p = theme::palette(ctx);
        let bar = egui::Panel::top("batch-bar")
            .frame(egui::Frame::new().fill(p.surface).inner_margin(egui::Margin::symmetric(16, 8)))
            .exact_size(BAR_HEIGHT)
            .show(ui, |ui| self.batch_bar(ui, ctx, p));
        theme::rule_below(ui.painter(), bar.response.rect, p);
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(p.bg).inner_margin(egui::Margin::same(16)))
            .show(ui, |ui| {
                let h = ui.available_height();
                ui.horizontal_top(|ui| {
                    let list_w = ui.available_width() - SIDE_COLUMN - 12.0;
                    ui.vertical(|ui| {
                        ui.set_width(list_w);
                        theme::card(p).show(ui, |ui| {
                            ui.set_width(list_w - 32.0);
                            ui.set_max_height(h - 24.0);
                            self.batch_list(ui, p);
                        });
                    });
                    ui.add_space(12.0);
                    ui.vertical(|ui| {
                        ui.set_width(SIDE_COLUMN);
                        self.batch_side(ui, ctx, p);
                    });
                });
            });
    }

    fn batch_bar(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, p: theme::Palette) {
        let t = self.t;
        let Screen::Batch(b) = &self.screen else { return };
        let title = b.root.as_ref().map(|r| file_name(r)).unwrap_or_else(|| t.files_to_convert.into());
        let n = b.files.len();
        let running = b.running.is_some();
        let pending = b.count(|s| !matches!(s, FileState::Done { .. }));
        let finished = b.finished;
        let has_output = b.out_dir.is_some() && b.count(|s| matches!(s, FileState::Done { .. })) > 0;
        let out_dir = b.out_dir.clone();
        let mut action = None;
        ui.horizontal_centered(|ui| {
            let (r, _) = ui.allocate_exact_size(vec2(20.0, 28.0), Sense::hover());
            theme::paint_icon(ui.painter(), r.center(), Icon::Folder, p.accent);
            ui.vertical(|ui| {
                ui.add_space(2.0);
                let g = theme::truncated(ui.painter(), &title, egui::FontId::new(15.0, theme::semibold()), p.text, 360.0);
                let (r, _) = ui.allocate_exact_size(g.size(), Sense::hover());
                ui.painter().galley(r.min, g, p.text);
                let detail = fill(t.batch_detail, &[("n", &n.to_string())]);
                ui.label(RichText::new(detail).font(theme::small()).color(p.muted));
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if running {
                    if ui.add(theme::secondary_button(p, t.stop).min_size(vec2(96.0, theme::PRIMARY_HEIGHT))).clicked() {
                        action = Some("stop");
                    }
                } else if finished && has_output {
                    if ui.add(theme::primary_button(p, t.open_the_folder, true, 200.0)).clicked() {
                        action = Some("open-out");
                    }
                } else if pending > 0 {
                    let label = if pending == 1 { t.convert_one_file.to_owned() } else { fill(t.convert_n_files, &[("n", &pending.to_string())]) };
                    if ui.add(theme::primary_button(p, label, true, 230.0)).clicked() {
                        action = Some("start");
                    }
                }
                ui.add_space(4.0);
                ui.add_enabled_ui(!running, |ui| {
                    if theme::icon_text_button(ui, Icon::Page, t.open_a_file, p).clicked() {
                        action = Some("file");
                    }
                    if theme::icon_text_button(ui, Icon::Folder, t.another_folder, p).clicked() {
                        action = Some("folder");
                    }
                });
            });
        });
        match action {
            Some("stop") => {
                if let Screen::Batch(b) = &self.screen {
                    if let Some((_, stop)) = &b.running {
                        stop.store(true, Ordering::Relaxed);
                    }
                }
            }
            Some("start") => self.start_batch(ctx),
            Some("file") => self.pick_file(ctx),
            Some("folder") => self.pick_folder(ctx),
            Some("open-out") => {
                if let Some(dir) = out_dir {
                    open_folder(&dir);
                }
            }
            _ => {}
        }
    }

    fn batch_list(&mut self, ui: &mut egui::Ui, p: theme::Palette) {
        let t = self.t;
        let Screen::Batch(b) = &self.screen else { return };
        theme::section_label(ui, t.files, p);
        if b.files.is_empty() {
            ui.add_space(24.0);
            ui.label(RichText::new(t.no_pub_files).color(p.muted));
            return;
        }
        egui::ScrollArea::vertical().auto_shrink([false, true]).show(ui, |ui| {
            for f in &b.files {
                let (status, text) = match &f.state {
                    FileState::Waiting => (Status::Waiting, t.waiting.to_owned()),
                    FileState::Working => (Status::Working, t.converting.to_owned()),
                    FileState::Done { pages } => (Status::Done, format!("{}  ·  {}", t.done, pages_text(*pages, t))),
                    FileState::Failed(_) => (Status::Failed, t.failed.to_owned()),
                    FileState::Skipped => (Status::Waiting, t.next_batch.to_owned()),
                };
                let reason = match &f.state {
                    FileState::Failed(r) => Some(t.error(r)),
                    _ => None,
                };
                theme::file_row(ui, &f.shown, reason.as_deref(), status, &text, p);
            }
        });
    }

    fn batch_side(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, p: theme::Palette) {
        let t = self.t;
        let Screen::Batch(b) = &self.screen else { return };
        let running = b.running.is_some();
        let total = b.files.len();
        let done = b.count(|s| matches!(s, FileState::Done { .. }));
        let failed = b.count(|s| matches!(s, FileState::Failed(_)));
        let skipped = b.count(|s| matches!(s, FileState::Skipped));
        let finished = b.finished;
        let mut choose_folder = false;
        let mut retry = false;
        // Where the PDFs go.
        theme::card(p).show(ui, |ui| {
            ui.set_width(SIDE_COLUMN - 32.0);
            theme::section_label(ui, t.save_the_pdfs, p);
            ui.add_enabled_ui(!running, |ui| {
                let sel = usize::from(self.settings.batch_to_folder);
                if let Some(i) = theme::segmented(ui, egui::Id::new("where"), &[t.beside_each, t.in_one_folder], sel, p) {
                    self.settings.batch_to_folder = i == 1;
                }
            });
            ui.add_space(4.0);
            if self.settings.batch_to_folder {
                let folder = if self.settings.batch_folder.is_empty() {
                    t.choose_when_start.to_owned()
                } else {
                    self.settings.batch_folder.clone()
                };
                let g = theme::truncated(ui.painter(), &folder, theme::small(), p.muted, SIDE_COLUMN - 32.0);
                let (r, _) = ui.allocate_exact_size(g.size(), Sense::hover());
                ui.painter().galley(r.min, g, p.muted);
                ui.add_enabled_ui(!running, |ui| {
                    if ui.add(theme::secondary_button(p, t.choose_folder)).clicked() {
                        choose_folder = true;
                    }
                });
            } else {
                ui.add(
                    egui::Label::new(RichText::new(t.each_pdf_named).font(theme::small()).color(p.muted))
                        .wrap(),
                );
            }
        });
        ui.add_space(12.0);
        // Progress and results.
        theme::card(p).show(ui, |ui| {
            ui.set_width(SIDE_COLUMN - 32.0);
            theme::section_label(ui, t.progress, p);
            let attempted = total - skipped;
            let fraction = if attempted == 0 { 0.0 } else { (done + failed) as f32 / attempted as f32 };
            let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 8.0), Sense::hover());
            theme::progress_track(ui.painter(), rect, Some(fraction), 0.0, p);
            ui.add_space(4.0);
            let line = if running || finished {
                fill(t.converted_of, &[("a", &done.to_string()), ("b", &attempted.to_string())])
            } else {
                t.not_started.to_owned()
            };
            ui.label(RichText::new(line).color(p.text));
            if failed > 0 {
                let text = fill(t.unreadable_files, &[("n", &failed.to_string())]);
                ui.label(RichText::new(text).font(theme::small()).color(p.error));
            }
            if finished && failed + skipped > 0 && !running {
                ui.add_space(4.0);
                if theme::link(ui, t.try_remaining, p).clicked() {
                    retry = true;
                }
            }
            if running {
                ctx.request_repaint_after(std::time::Duration::from_millis(250));
            }
        });
        // The free limit, only once a paid tier exists.
        if license::paid_tier_enabled() && !self.licensed {
            ui.add_space(12.0);
            self.unlock_card(ui, p, skipped);
        }
        if choose_folder {
            if let Some(d) = rfd::FileDialog::new().set_title(self.t.pdf_folder_title).pick_folder() {
                self.settings.batch_folder = d.display().to_string();
            }
            self.save();
        }
        if retry {
            self.start_batch(ctx);
        }
    }

    fn unlock_card(&mut self, ui: &mut egui::Ui, p: theme::Palette, skipped: usize) {
        let t = self.t;
        theme::card(p).show(ui, |ui| {
            ui.set_width(SIDE_COLUMN - 32.0);
            theme::section_label(ui, t.free_version, p);
            let note = fill(t.free_note, &[("n", &license::FREE_BATCH.to_string())]);
            ui.label(RichText::new(note).font(theme::small()).color(p.muted));
            if skipped > 0 {
                ui.label(RichText::new(fill(t.left_for_next, &[("n", &skipped.to_string())])).font(theme::small()).color(p.warn));
            }
            if theme::link(ui, t.buy_unlimited, p).clicked() {
                let _ = std::process::Command::new("explorer").arg(license::BUY_URL).spawn();
            }
            ui.add_space(4.0);
            ui.add(egui::TextEdit::singleline(&mut self.key_entry).hint_text(t.paste_key).desired_width(f32::INFINITY));
            if !self.key_entry.trim().is_empty() {
                match license::verify(&self.key_entry) {
                    Some(email) => {
                        self.settings.license_key = self.key_entry.trim().to_owned();
                        self.licensed = true;
                        self.save();
                        theme::status_pill(ui, Status::Done, &fill(t.unlocked_for, &[("email", &email)]), p);
                    }
                    None => {
                        theme::status_pill(ui, Status::Failed, t.bad_key, p);
                    }
                }
            }
        });
    }

    fn footer(&mut self, ui: &mut egui::Ui) {
        let p = theme::palette(ui.ctx());
        let t = self.t;
        ui.horizontal(|ui| {
            let mut auto_update = self.settings.auto_update;
            let label = egui::RichText::new(t.auto_update).font(theme::small()).color(p.muted);
            if theme::checkbox(ui, &mut auto_update, label)
                .on_hover_text(t.auto_update_hint)
                .changed()
            {
                self.settings.auto_update = auto_update;
                self.save();
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(
                    egui::RichText::new(format!("v{}", self.version))
                        .font(theme::small())
                        .color(p.muted),
                );
                ui.add_space(8.0);
                self.feedback.link(ui);
                let mut chosen = self.lang;
                egui::ComboBox::from_id_salt("language")
                    .selected_text(RichText::new(self.lang.name()).font(theme::small()))
                    .show_ui(ui, |ui| {
                        for lang in Lang::ALL {
                            ui.selectable_value(&mut chosen, lang, lang.name());
                        }
                    })
                    .response
                    .on_hover_text(t.language);
                if chosen != self.lang {
                    self.set_language(chosen, ui.ctx());
                }
            });
        });
    }
}

/// The zoom shown for the viewer now, as a fraction of real size.
fn current_zoom(v: &Viewer, ppp: f32) -> f32 {
    match v.zoom {
        Zoom::Scale(s) => s,
        _ => v
            .view
            .as_ref()
            .map(|(page, w, _)| *w as f32 / ppp / REAL_SIZE / v.doc.pages[*page].width.max(1.0))
            .unwrap_or(1.0),
    }
}

fn menu_row(ui: &mut egui::Ui, icon: Icon, text: &str, p: theme::Palette) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), theme::CONTROL_HEIGHT), Sense::click());
    if resp.hovered() {
        ui.painter().rect_filled(rect, theme::CONTROL_RADIUS, p.hover);
    }
    theme::paint_icon(ui.painter(), pos2(rect.left() + 16.0, rect.center().y), icon, p.text);
    let g = ui.painter().layout_no_wrap(text.to_owned(), theme::body(), p.text);
    ui.painter().galley(pos2(rect.left() + 34.0, rect.center().y - g.size().y / 2.0), g, p.text);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn recent_row(ui: &mut egui::Ui, path: &Path, p: theme::Palette) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 32.0), Sense::click());
    if resp.hovered() {
        ui.painter().rect_filled(rect, theme::CONTROL_RADIUS, p.hover);
    }
    theme::paint_icon(ui.painter(), pos2(rect.left() + 14.0, rect.center().y), Icon::Page, p.muted);
    let name = theme::truncated(ui.painter(), &file_name(path), theme::body(), p.text, rect.width() * 0.45);
    let name_w = name.size().x;
    ui.painter().galley(pos2(rect.left() + 32.0, rect.center().y - name.size().y / 2.0), name, p.text);
    let dir = path.parent().map(|d| d.display().to_string()).unwrap_or_default();
    let room = rect.width() - 48.0 - name_w - 16.0;
    let dir = theme::truncated(ui.painter(), &dir, theme::small(), p.muted, room);
    ui.painter().galley(pos2(rect.left() + 44.0 + name_w, rect.center().y - dir.size().y / 2.0), dir, p.muted);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

impl eframe::App for App {
    fn ui(&mut self, ui_root: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui_root.ctx().clone();
        if let Some(scene) = self.shots.as_mut().and_then(|shots| shots.drive(&ctx, SHOT_SCENES)) {
            self.show_scene(scene, &ctx);
        }
        self.poll(&ctx);
        self.take_drops(&ctx);
        self.keys(&ctx);
        let p = theme::palette(&ctx);
        egui::Panel::bottom("footer")
            .frame(egui::Frame::new().fill(p.bg).inner_margin(egui::Margin::symmetric(16, 8)))
            .show(ui_root, |ui| self.footer(ui));
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(p.bg))
            .show(ui_root, |ui| self.main_ui(ui));
        self.feedback.show(&ctx, &self.version, self.shots.is_some());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zoom_steps_up_and_down() {
        assert_eq!(zoom_step(1.0, true), 1.25);
        assert_eq!(zoom_step(1.0, false), 0.75);
        assert_eq!(zoom_step(0.8, false), 0.75);
        assert_eq!(zoom_step(4.0, true), 4.0);
        assert_eq!(zoom_step(0.25, false), 0.25);
    }

    #[test]
    fn fit_modes_fill_the_view() {
        let view = vec2(848.0, 1048.0);
        let page = (612.0, 792.0);
        let fit = page_scale(Zoom::FitPage, page, view);
        assert!((page.1 * fit - 1000.0).abs() < 0.5);
        let width = page_scale(Zoom::FitWidth, page, view);
        assert!((page.0 * width - 800.0).abs() < 0.5);
        assert!((page_scale(Zoom::Scale(1.0), page, view) - REAL_SIZE).abs() < 1e-6);
    }

    #[test]
    fn names_paper_sizes() {
        assert_eq!(paper_name(595.28, 841.89), "A4");
        assert_eq!(paper_name(841.89, 595.28), "A4");
        assert_eq!(paper_name(612.0, 792.0), "Letter");
        assert_eq!(paper_name(720.0, 540.0), "10.0 × 7.5 in");
        let t = Lang::En.strings();
        assert_eq!(pages_text(1, t), "1 page");
        assert_eq!(pages_text(3, t), "3 pages");
    }
}
