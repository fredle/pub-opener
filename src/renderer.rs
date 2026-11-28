//! Draws pages into pictures on a background thread, so the window never
//! waits for a page. The page being looked at always goes first; thumbnails
//! fill in behind it.

use std::collections::VecDeque;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Condvar, Mutex};

use eframe::egui;

use crate::export;
use crate::pubdoc::Document;

pub struct Job {
    /// Which opened document this is for; results for an older one are
    /// dropped.
    pub generation: u64,
    pub doc: Arc<Document>,
    pub page: usize,
    /// Wanted width in pixels.
    pub width: u32,
    pub thumb: bool,
}

pub struct Rendered {
    pub generation: u64,
    pub page: usize,
    pub thumb: bool,
    pub image: Option<egui::ColorImage>,
}

type Queue = Arc<(Mutex<VecDeque<Job>>, Condvar)>;

pub struct Renderer {
    queue: Queue,
    results: Receiver<Rendered>,
}

/// The DPI that draws `page` `width` pixels wide.
pub fn dpi_for_width(doc: &Document, page: usize, width: u32) -> f32 {
    let w = doc.pages.get(page).map_or(612.0, |p| p.width).max(1.0);
    (width as f32 / w * 72.0).clamp(4.0, 1200.0)
}

impl Renderer {
    pub fn new(ctx: &egui::Context) -> Self {
        let queue: Queue = Arc::new((Mutex::new(VecDeque::new()), Condvar::new()));
        let (tx, results) = channel();
        let worker_queue = queue.clone();
        let ctx = ctx.clone();
        std::thread::Builder::new()
            .name("page renderer".into())
            .spawn(move || run(worker_queue, tx, ctx))
            .expect("start the page renderer");
        Self { queue, results }
    }

    /// Asks for a page picture. A page view replaces any page view still
    /// waiting and jumps the queue; thumbnails wait their turn.
    pub fn request(&self, job: Job) {
        let (lock, wake) = &*self.queue;
        let mut q = lock.lock().unwrap_or_else(|e| e.into_inner());
        if job.thumb {
            q.push_back(job);
        } else {
            q.retain(|j| j.thumb);
            q.push_front(job);
        }
        wake.notify_one();
    }

    /// Drops every waiting job (a new document was opened).
    pub fn clear(&self) {
        let (lock, _) = &*self.queue;
        lock.lock().unwrap_or_else(|e| e.into_inner()).clear();
    }

    pub fn finished(&self) -> Vec<Rendered> {
        self.results.try_iter().collect()
    }
}

fn run(queue: Queue, tx: Sender<Rendered>, ctx: egui::Context) {
    loop {
        let job = {
            let (lock, wake) = &*queue;
            let mut q = lock.lock().unwrap_or_else(|e| e.into_inner());
            loop {
                if let Some(job) = q.pop_front() {
                    break job;
                }
                q = wake.wait(q).unwrap_or_else(|e| e.into_inner());
            }
        };
        let image = render_image(&job.doc, job.page, job.width);
        let done = Rendered {
            generation: job.generation,
            page: job.page,
            thumb: job.thumb,
            image,
        };
        if tx.send(done).is_err() {
            return;
        }
        ctx.request_repaint();
    }
}

/// A page as an egui image `width` pixels wide (synchronously).
pub fn render_image(doc: &Document, page: usize, width: u32) -> Option<egui::ColorImage> {
    let p = doc.pages.get(page)?;
    let dpi = dpi_for_width(doc, page, width);
    let (w, h, rgba) = export::render(p, dpi).ok()?;
    Some(egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &rgba))
}
