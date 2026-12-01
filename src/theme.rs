//! The app's look: colours for light and dark, type, spacing, fonts and the
//! few painted pieces (cards, buttons, pills, icons, progress, the segmented
//! control). Everything visual that is not layout lives here, so the window
//! code in `app.rs` only says what goes where.
//!
//! The build stage owns this file: pick the app's own accent (the six
//! `accent*`/`on_accent` values in each palette), add the painted pieces the
//! app needs, and delete the ones it does not use. The contrast test at the
//! bottom must keep passing.

#![allow(dead_code)]

use std::path::PathBuf;
use std::sync::Arc;

use crate::i18n::Lang;

use eframe::egui::{
    self, Color32, CornerRadius, FontFamily, FontId, Pos2, Rect, Sense, Shape, Stroke,
    StrokeKind, TextStyle, Theme, Vec2, pos2, vec2,
};

/// Corner radius of cards.
pub const CARD_RADIUS: u8 = 12;
/// Corner radius of buttons, inputs and the segmented control.
pub const CONTROL_RADIUS: u8 = 8;
/// Height of buttons and single-line controls.
pub const CONTROL_HEIGHT: f32 = 32.0;
/// Height of the main button.
pub const PRIMARY_HEIGHT: f32 = 44.0;
/// Text sizes.
pub const BODY_SIZE: f32 = 14.5;
pub const SMALL_SIZE: f32 = 12.5;
pub const TITLE_SIZE: f32 = 20.0;

/// Font family for headings and the main button. Always defined; it falls
/// back to the regular face when Segoe UI Semibold is missing.
pub fn semibold() -> FontFamily {
    FontFamily::Name("semibold".into())
}

pub fn body() -> FontId {
    FontId::new(BODY_SIZE, FontFamily::Proportional)
}

pub fn small() -> FontId {
    FontId::new(SMALL_SIZE, FontFamily::Proportional)
}

pub fn title() -> FontId {
    FontId::new(TITLE_SIZE, semibold())
}

#[derive(Clone, Copy, Debug)]
pub struct Palette {
    /// Window background.
    pub bg: Color32,
    /// Cards and inputs.
    pub surface: Color32,
    /// A row under the pointer.
    pub hover: Color32,
    pub border: Color32,
    pub text: Color32,
    pub muted: Color32,
    /// Fills: the main button, the selected segment, progress.
    pub accent: Color32,
    /// Accent-coloured text, dark enough to read on surfaces and on
    /// `accent_soft`.
    pub accent_text: Color32,
    /// Text on an accent fill.
    pub on_accent: Color32,
    /// Accent at low strength, for tiles, pills and highlights.
    pub accent_soft: Color32,
    /// Resting fill of secondary buttons.
    pub control: Color32,
    pub control_hover: Color32,
    /// Unchecked boxes, progress tracks and the segmented control's track.
    pub track: Color32,
    pub success: Color32,
    pub success_soft: Color32,
    pub warn: Color32,
    pub warn_soft: Color32,
    pub error: Color32,
    pub error_soft: Color32,
    /// Behind the pages in the viewer.
    pub canvas: Color32,
    /// Outline of a page on the canvas.
    pub page_edge: Color32,
}

const fn hex(rgb: u32) -> Color32 {
    Color32::from_rgb((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8)
}

const LIGHT: Palette = Palette {
    bg: hex(0xF5F6F8),
    surface: hex(0xFFFFFF),
    hover: hex(0xF3F6FB),
    border: hex(0xE2E5EB),
    text: hex(0x1A1C22),
    muted: hex(0x5F6471),
    accent: hex(0xB8205E),
    accent_text: hex(0x9C1A50),
    on_accent: hex(0xFFFFFF),
    accent_soft: hex(0xFBE8F0),
    control: hex(0xFFFFFF),
    control_hover: hex(0xEFF1F5),
    track: hex(0xE9EBF0),
    success: hex(0x17794A),
    success_soft: hex(0xE5F4EC),
    warn: hex(0x8F5600),
    warn_soft: hex(0xFBF0DC),
    error: hex(0xC0302E),
    error_soft: hex(0xFCEBEA),
    canvas: hex(0xE9EBEF),
    page_edge: hex(0xC9CDD5),
};

const DARK: Palette = Palette {
    bg: hex(0x121318),
    surface: hex(0x1B1D24),
    hover: hex(0x22252E),
    border: hex(0x2C2F3A),
    text: hex(0xEAECF1),
    muted: hex(0x989DAB),
    accent: hex(0xF07AAA),
    accent_text: hex(0xF7A6C8),
    on_accent: hex(0x1C0A12),
    accent_soft: hex(0x3A1828),
    control: hex(0x23262F),
    control_hover: hex(0x2C303B),
    track: hex(0x2E313C),
    success: hex(0x5CCB8F),
    success_soft: hex(0x1B3328),
    warn: hex(0xE5AE55),
    warn_soft: hex(0x3A2E19),
    error: hex(0xFF8A85),
    error_soft: hex(0x3E2226),
    canvas: hex(0x0C0D11),
    page_edge: hex(0x3A3E4A),
};

pub fn palette(ctx: &egui::Context) -> Palette {
    match ctx.theme() {
        Theme::Dark => DARK,
        Theme::Light => LIGHT,
    }
}

fn visuals(p: Palette, mut v: egui::Visuals) -> egui::Visuals {
    let radius = CornerRadius::same(CONTROL_RADIUS);
    v.panel_fill = p.bg;
    v.window_fill = p.surface;
    v.window_stroke = Stroke::new(1.0, p.border);
    v.window_corner_radius = CornerRadius::same(CARD_RADIUS);
    v.menu_corner_radius = CornerRadius::same(CONTROL_RADIUS);
    v.extreme_bg_color = p.surface;
    v.faint_bg_color = p.bg;
    v.hyperlink_color = p.accent_text;
    v.warn_fg_color = p.warn;
    v.error_fg_color = p.error;
    v.selection.bg_fill = p.accent;
    v.selection.stroke = Stroke::new(1.0, p.on_accent);
    v.slider_trailing_fill = true;
    v.handle_shape = egui::style::HandleShape::Circle;

    let w = &mut v.widgets;
    w.noninteractive.bg_fill = p.surface;
    w.noninteractive.weak_bg_fill = p.surface;
    w.noninteractive.bg_stroke = Stroke::new(1.0, p.border);
    w.noninteractive.fg_stroke = Stroke::new(1.0, p.text);
    w.noninteractive.corner_radius = radius;

    w.inactive.bg_fill = p.track;
    w.inactive.weak_bg_fill = p.control;
    w.inactive.bg_stroke = Stroke::new(1.0, p.border);
    w.inactive.fg_stroke = Stroke::new(1.0, p.text);
    w.inactive.corner_radius = radius;

    w.hovered.bg_fill = p.control_hover;
    w.hovered.weak_bg_fill = p.control_hover;
    w.hovered.bg_stroke = Stroke::new(1.0, p.accent);
    w.hovered.fg_stroke = Stroke::new(1.5, p.text);
    w.hovered.corner_radius = radius;
    w.hovered.expansion = 0.0;

    w.active.bg_fill = p.accent_soft;
    w.active.weak_bg_fill = p.accent_soft;
    w.active.bg_stroke = Stroke::new(1.0, p.accent);
    w.active.fg_stroke = Stroke::new(1.5, p.text);
    w.active.corner_radius = radius;
    w.active.expansion = 0.0;

    w.open.bg_fill = p.control_hover;
    w.open.weak_bg_fill = p.control_hover;
    w.open.bg_stroke = Stroke::new(1.0, p.accent);
    w.open.fg_stroke = Stroke::new(1.0, p.text);
    w.open.corner_radius = radius;
    v
}

/// Colours, type sizes and spacing. Call once at start.
pub fn apply(ctx: &egui::Context) {
    ctx.set_visuals_of(Theme::Light, visuals(LIGHT, egui::Visuals::light()));
    ctx.set_visuals_of(Theme::Dark, visuals(DARK, egui::Visuals::dark()));
    ctx.all_styles_mut(|style| {
        style.spacing.item_spacing = Vec2::new(8.0, 8.0);
        style.spacing.button_padding = Vec2::new(12.0, 6.0);
        style.spacing.interact_size.y = CONTROL_HEIGHT;
        style.spacing.slider_width = 150.0;
        style.spacing.icon_width = 18.0;
        style.spacing.combo_width = 110.0;
        for (text_style, size) in [
            (TextStyle::Body, BODY_SIZE),
            (TextStyle::Button, BODY_SIZE),
            (TextStyle::Small, 12.0),
            (TextStyle::Heading, TITLE_SIZE),
        ] {
            style
                .text_styles
                .insert(text_style, FontId::new(size, FontFamily::Proportional));
        }
    });
}

/// Uses Windows' Segoe UI for the interface, so the app looks at home, with
/// Windows' East Asian fonts behind it so file names in any script show.
/// egui's built-in fonts stay as the last fallback.
pub fn install_fonts(ctx: &egui::Context, languages: &[Lang]) {
    let fonts_dir = PathBuf::from(std::env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".into()))
        .join("Fonts");
    let mut fonts = egui::FontDefinitions::default();
    let add = |fonts: &mut egui::FontDefinitions, file: &str, shift: f32| -> bool {
        if fonts.font_data.contains_key(file) {
            return true;
        }
        let Ok(bytes) = std::fs::read(fonts_dir.join(file)) else {
            return false;
        };
        // The shift puts mixed text ("3枚", "IMG_1.pub") on one baseline:
        // some of these fonts sit higher on the line than the Latin font.
        let data = egui::FontData::from_owned(bytes).tweak(egui::FontTweak {
            y_offset_factor: shift,
            ..Default::default()
        });
        fonts.font_data.insert(file.to_owned(), Arc::new(data));
        true
    };

    let mut regular = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    if add(&mut fonts, "segoeui.ttf", 0.0) {
        regular.insert(0, "segoeui.ttf".to_owned());
    }
    let mut strong = regular.clone();
    if add(&mut fonts, "seguisb.ttf", 0.0) {
        strong.insert(0, "seguisb.ttf".to_owned());
    }
    // The display language's fonts first, then the general fallbacks.
    for lang in languages {
        let found = lang.system_fonts().iter().find(|(file, shift)| add(&mut fonts, file, *shift));
        if let Some((file, _)) = found {
            for list in [&mut regular, &mut strong] {
                if !list.iter().any(|name| name == file) {
                    list.push((*file).to_owned());
                }
            }
        }
    }
    for file in ["YuGothR.ttc", "msyh.ttc", "malgun.ttf"] {
        if add(&mut fonts, file, 0.0) {
            if regular.iter().any(|name| name == file) {
                continue;
            }
            regular.push(file.to_owned());
            strong.push(file.to_owned());
        }
    }
    fonts.families.insert(FontFamily::Proportional, regular);
    fonts.families.insert(semibold(), strong);
    ctx.set_fonts(fonts);
}

/// A rounded panel that groups related things.
pub fn card(p: Palette) -> egui::Frame {
    egui::Frame::new()
        .fill(p.surface)
        .stroke(Stroke::new(1.0, p.border))
        .corner_radius(CARD_RADIUS)
        .inner_margin(egui::Margin::symmetric(16, 12))
}

/// A small heading above a group of controls.
pub fn section_label(ui: &mut egui::Ui, text: &str, p: Palette) {
    ui.label(
        egui::RichText::new(text)
            .family(semibold())
            .size(SMALL_SIZE)
            .color(p.muted),
    );
}

/// The one filled button on the screen: the thing to press next.
pub fn primary_button<'a>(p: Palette, text: impl Into<String>, enabled: bool, width: f32) -> egui::Button<'a> {
    let label = egui::RichText::new(text)
        .family(semibold())
        .size(15.5)
        .color(if enabled { p.on_accent } else { p.muted });
    egui::Button::new(label)
        .fill(if enabled { p.accent } else { p.track })
        .stroke(Stroke::NONE)
        .corner_radius(10)
        .min_size(Vec2::new(width, PRIMARY_HEIGHT))
}

/// A quiet bordered button for everything that is not the next step.
pub fn secondary_button<'a>(p: Palette, text: impl Into<String>) -> egui::Button<'a> {
    egui::Button::new(egui::RichText::new(text).color(p.text))
        .fill(p.control)
        .stroke(Stroke::new(1.0, p.border))
        .corner_radius(CONTROL_RADIUS)
        .min_size(Vec2::new(0.0, CONTROL_HEIGHT))
}

/// A one-line text cut to `width` with an ellipsis.
pub fn truncated(
    painter: &egui::Painter,
    text: &str,
    font: FontId,
    color: Color32,
    width: f32,
) -> Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::simple_singleline(text.to_owned(), font, color);
    job.wrap = egui::text::TextWrapping::truncate_at_width(width.max(1.0));
    painter.layout_job(job)
}

/// A small rounded label such as a status, laid out like a widget.
pub fn pill(ui: &mut egui::Ui, text: &str, fg: Color32, bg: Color32) -> egui::Response {
    let max = ui.available_width().max(40.0);
    let galley = truncated(ui.painter(), text, FontId::new(12.0, semibold()), fg, max - 20.0);
    let (rect, response) = ui.allocate_exact_size(vec2(galley.size().x + 20.0, 24.0), Sense::hover());
    ui.painter().rect_filled(rect, 12, bg);
    ui.painter().galley(rect.center() - galley.size() / 2.0, galley, fg);
    response
}

/// Icons drawn with lines, so they never depend on a font having a glyph.
/// Never put emoji or symbol characters in labels: draw the icon here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    Close,
    Folder,
    ChevronLeft,
    ChevronRight,
    Plus,
    Minus,
    Check,
    Warning,
    Alert,
    Page,
    Picture,
    Text,
    Copy,
    Clock,
}

pub fn paint_icon(painter: &egui::Painter, centre: Pos2, icon: Icon, color: Color32) {
    let stroke = Stroke::new(1.6, color);
    let c = centre;
    match icon {
        Icon::Close => {
            let d = 4.5;
            painter.line_segment([c + vec2(-d, -d), c + vec2(d, d)], stroke);
            painter.line_segment([c + vec2(d, -d), c + vec2(-d, d)], stroke);
        }
        Icon::Plus => {
            let d = 5.0;
            painter.line_segment([c + vec2(-d, 0.0), c + vec2(d, 0.0)], stroke);
            painter.line_segment([c + vec2(0.0, -d), c + vec2(0.0, d)], stroke);
        }
        Icon::Minus => {
            let d = 5.0;
            painter.line_segment([c + vec2(-d, 0.0), c + vec2(d, 0.0)], stroke);
        }
        Icon::ChevronLeft | Icon::ChevronRight => {
            let s = if icon == Icon::ChevronLeft { 1.0 } else { -1.0 };
            let points = vec![c + vec2(2.5 * s, -5.0), c + vec2(-2.5 * s, 0.0), c + vec2(2.5 * s, 5.0)];
            painter.add(Shape::line(points, Stroke::new(1.8, color)));
        }
        Icon::Check => {
            let points = vec![c + vec2(-4.5, 0.5), c + vec2(-1.5, 3.5), c + vec2(4.5, -3.5)];
            painter.add(Shape::line(points, Stroke::new(1.8, color)));
        }
        Icon::Folder => {
            let body = Rect::from_center_size(c + vec2(0.0, 1.0), vec2(14.0, 10.0));
            painter.rect_stroke(body, 2, stroke, StrokeKind::Middle);
            let tab = [
                body.left_top(),
                body.left_top() + vec2(0.0, -2.5),
                body.left_top() + vec2(5.0, -2.5),
                body.left_top() + vec2(6.5, 0.0),
            ];
            painter.add(Shape::line(tab.to_vec(), stroke));
        }
        Icon::Warning => {
            let points = vec![c + vec2(0.0, -6.0), c + vec2(6.5, 5.0), c + vec2(-6.5, 5.0)];
            painter.add(Shape::closed_line(points, Stroke::new(1.4, color)));
            painter.line_segment([c + vec2(0.0, -2.0), c + vec2(0.0, 1.5)], Stroke::new(1.5, color));
            painter.circle_filled(c + vec2(0.0, 3.4), 0.9, color);
        }
        Icon::Alert => {
            painter.circle_stroke(c, 6.0, Stroke::new(1.4, color));
            painter.line_segment([c + vec2(0.0, -3.2), c + vec2(0.0, 0.8)], Stroke::new(1.5, color));
            painter.circle_filled(c + vec2(0.0, 3.0), 0.9, color);
        }
        Icon::Clock => {
            painter.circle_stroke(c, 6.0, Stroke::new(1.4, color));
            painter.add(Shape::line(vec![c + vec2(0.0, -3.5), c, c + vec2(2.5, 1.5)], Stroke::new(1.4, color)));
        }
        Icon::Page | Icon::Text => {
            // A sheet with a folded corner; with lines for text.
            let r = Rect::from_center_size(c, vec2(11.0, 14.0));
            let fold = 3.5;
            let outline = vec![
                r.left_top(),
                r.right_top() - vec2(fold, 0.0),
                r.right_top() + vec2(0.0, fold),
                r.right_bottom(),
                r.left_bottom(),
            ];
            painter.add(Shape::closed_line(outline, Stroke::new(1.4, color)));
            painter.add(Shape::line(
                vec![r.right_top() - vec2(fold, 0.0), r.right_top() + vec2(-fold, fold), r.right_top() + vec2(0.0, fold)],
                Stroke::new(1.2, color),
            ));
            if icon == Icon::Text {
                for i in 0..3 {
                    let y = r.top() + 6.0 + i as f32 * 2.6;
                    painter.line_segment([pos2(r.left() + 2.5, y), pos2(r.right() - 2.5, y)], Stroke::new(1.1, color));
                }
            }
        }
        Icon::Picture => {
            let r = Rect::from_center_size(c, vec2(14.0, 11.0));
            painter.rect_stroke(r, 2, Stroke::new(1.4, color), StrokeKind::Middle);
            let hills = vec![
                r.left_bottom() + vec2(1.5, -1.5),
                r.left_bottom() + vec2(5.0, -5.5),
                r.left_bottom() + vec2(8.0, -3.0),
                r.left_bottom() + vec2(10.0, -5.0),
                r.right_bottom() + vec2(-1.5, -1.5),
            ];
            painter.add(Shape::line(hills, Stroke::new(1.3, color)));
            painter.circle_filled(r.left_top() + vec2(4.0, 3.5), 1.4, color);
        }
        Icon::Copy => {
            let back = Rect::from_min_size(c + vec2(-5.5, -6.0), vec2(8.5, 10.0));
            let front = back.translate(vec2(3.0, 2.5));
            painter.rect_stroke(back, 1.5, Stroke::new(1.3, color), StrokeKind::Middle);
            painter.rect_filled(front.expand(0.8), 1.5, Color32::TRANSPARENT);
            painter.rect_stroke(front, 1.5, Stroke::new(1.3, color), StrokeKind::Middle);
        }
    }
}

/// A round, borderless icon button with a soft hover disc.
pub fn icon_button(ui: &mut egui::Ui, icon: Icon, p: Palette) -> egui::Response {
    let enabled = ui.is_enabled();
    let (rect, response) = ui.allocate_exact_size(vec2(28.0, 28.0), if enabled { Sense::click() } else { Sense::hover() });
    if !enabled {
        paint_icon(ui.painter(), rect.center(), icon, p.muted.gamma_multiply(0.5));
        return response;
    }
    let hot = ui
        .ctx()
        .animate_bool_with_time(response.id, response.hovered(), 0.12);
    if hot > 0.0 {
        ui.painter()
            .circle_filled(rect.center(), rect.width() / 2.0, p.track.gamma_multiply(hot));
    }
    let color = if response.hovered() { p.text } else { p.muted };
    paint_icon(ui.painter(), rect.center(), icon, color);
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// A rounded progress track. `None` is an unknown amount: a short segment
/// sweeps along the track instead.
pub fn progress_track(painter: &egui::Painter, rect: Rect, fraction: Option<f32>, time: f64, p: Palette) {
    let radius = rect.height() / 2.0;
    painter.rect_filled(rect, radius, p.track);
    let fill = match fraction {
        Some(f) => Rect::from_min_size(rect.min, vec2(rect.width() * f.clamp(0.0, 1.0), rect.height())),
        None => {
            let span = rect.width() * 0.3;
            let t = (time * 0.8).fract() as f32;
            let left = rect.left() - span + (rect.width() + span) * t;
            Rect::from_x_y_ranges(left.max(rect.left())..=(left + span).min(rect.right()), rect.y_range())
        }
    };
    if fill.width() > 0.5 {
        painter.rect_filled(fill, radius, p.accent);
    }
}

/// Choices side by side on one track; the chosen one is filled with the
/// accent, which slides when the choice changes. Returns the newly chosen
/// index, if any.
pub fn segmented(ui: &mut egui::Ui, id: egui::Id, labels: &[&str], selected: usize, p: Palette) -> Option<usize> {
    let width = ui.available_width();
    // Segments are as wide as their labels (so a long label gets more room);
    // a label still too long wraps onto more lines and the track grows to
    // fit it, rather than cutting the label short.
    let natural: Vec<f32> = labels
        .iter()
        .map(|l| ui.painter().layout_no_wrap(l.to_string(), FontId::new(13.5, semibold()), p.text).size().x + 16.0)
        .collect();
    let total: f32 = natural.iter().sum::<f32>().max(1.0);
    let share = |i: usize| natural[i] / total;
    let galleys: Vec<_> = labels
        .iter()
        .enumerate()
        .map(|(i, label)| {
            let color = if i == selected { p.on_accent } else { p.text };
            let cell_text_w = ((width - 6.0) * share(i) - 12.0).max(1.0);
            let mut job = egui::text::LayoutJob::simple(label.to_string(), FontId::new(13.5, semibold()), color, cell_text_w);
            job.wrap.max_rows = 3;
            job.halign = egui::Align::Center;
            ui.painter().layout_job(job)
        })
        .collect();
    let tallest = galleys.iter().map(|g| g.size().y).fold(0.0, f32::max);
    let height = CONTROL_HEIGHT.max(tallest + 14.0);
    let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    let enabled = ui.is_enabled();
    ui.painter().rect_filled(rect, CONTROL_RADIUS, p.track);
    let inner = rect.shrink(3.0);
    let mut lefts = Vec::with_capacity(labels.len() + 1);
    let mut x = inner.left();
    for i in 0..labels.len() {
        lefts.push(x);
        x += inner.width() * share(i);
    }
    lefts.push(inner.right());
    // A `selected` past the end shows no choice (e.g. a custom zoom).
    let any = selected < labels.len();
    let slide = ui.ctx().animate_value_with_time(id, selected.min(labels.len().saturating_sub(1)) as f32, 0.15);
    if any {
        let lo = (slide.floor() as usize).min(labels.len() - 1);
        let hi = (lo + 1).min(labels.len() - 1);
        let t = slide - lo as f32;
        let left = lefts[lo] + (lefts[hi] - lefts[lo]) * t;
        let w = (lefts[lo + 1] - lefts[lo]) * (1.0 - t) + (lefts[hi + 1] - lefts[hi]) * t;
        let knob = Rect::from_min_size(pos2(left, inner.top()), vec2(w, inner.height()));
        let knob_fill = if enabled { p.accent } else { p.muted };
        ui.painter().rect_filled(knob, CONTROL_RADIUS - 2, knob_fill);
    }
    let mut chosen = None;
    for i in 0..labels.len() {
        let cell = Rect::from_min_max(pos2(lefts[i], inner.top()), pos2(lefts[i + 1], inner.bottom()));
        let response = ui.interact(cell, id.with(i), Sense::click());
        if response.clicked() && i != selected {
            chosen = Some(i);
        }
        let on = i == selected;
        if response.hovered() && !on {
            ui.painter().rect_filled(cell, CONTROL_RADIUS - 2, p.surface.gamma_multiply(0.7));
        }
        let fg = if on { p.on_accent } else { p.text };
        let galley = galleys[i].clone();
        // Centre the text's own bounds: with centred rows the galley's
        // rect starts left of its origin.
        let at = cell.center() - galley.rect.center().to_vec2();
        ui.painter().galley(at, galley, fg);
        let _ = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    }
    chosen
}

/// A checkbox with squarer corners than the buttons: at this size the
/// button radius would make it look like a radio button.
pub fn checkbox(ui: &mut egui::Ui, checked: &mut bool, text: impl Into<egui::WidgetText>) -> egui::Response {
    ui.scope(|ui| {
        let widgets = &mut ui.visuals_mut().widgets;
        for state in [&mut widgets.inactive, &mut widgets.hovered, &mut widgets.active] {
            state.corner_radius = CornerRadius::same(5);
        }
        ui.checkbox(checked, text)
    })
    .inner
}

/// A secondary button with an icon before its text.
pub fn icon_text_button(ui: &mut egui::Ui, icon: Icon, text: &str, p: Palette) -> egui::Response {
    let font = body();
    let galley = ui.painter().layout_no_wrap(text.to_owned(), font, p.text);
    let size = vec2(galley.size().x + 12.0 + 16.0 + 8.0 + 12.0, CONTROL_HEIGHT);
    let enabled = ui.is_enabled();
    let (rect, response) = ui.allocate_exact_size(size, if enabled { Sense::click() } else { Sense::hover() });
    let hovered = enabled && response.hovered();
    let fill = if hovered { p.control_hover } else { p.control };
    let painter = ui.painter();
    painter.rect(rect, CONTROL_RADIUS, fill, Stroke::new(1.0, if hovered { p.accent } else { p.border }), StrokeKind::Inside);
    let fg = if enabled { p.text } else { p.muted };
    paint_icon(painter, pos2(rect.left() + 12.0 + 8.0, rect.center().y), icon, fg);
    painter.galley(pos2(rect.left() + 12.0 + 16.0 + 8.0, rect.center().y - galley.size().y / 2.0), galley, fg);
    if enabled {
        response.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        response
    }
}

/// A plain text link in the accent colour.
pub fn link(ui: &mut egui::Ui, text: &str, p: Palette) -> egui::Response {
    let galley = ui.painter().layout_no_wrap(text.to_owned(), small(), p.accent_text);
    let (rect, response) = ui.allocate_exact_size(galley.size(), Sense::click());
    let hovered = response.hovered();
    ui.painter().galley(rect.min, galley, p.accent_text);
    if hovered {
        let y = rect.bottom() - 1.0;
        ui.painter().line_segment([pos2(rect.left(), y), pos2(rect.right(), y)], Stroke::new(1.0, p.accent_text));
    }
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// How a status looks: icon, text colour, fill.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Waiting,
    Working,
    Done,
    Failed,
    Warning,
}

pub fn status_look(p: Palette, status: Status) -> (Icon, Color32, Color32) {
    match status {
        Status::Waiting => (Icon::Clock, p.muted, p.track),
        Status::Working => (Icon::Clock, p.accent_text, p.accent_soft),
        Status::Done => (Icon::Check, p.success, p.success_soft),
        Status::Failed => (Icon::Alert, p.error, p.error_soft),
        Status::Warning => (Icon::Warning, p.warn, p.warn_soft),
    }
}

/// A status pill with its icon, laid out like a widget.
pub fn status_pill(ui: &mut egui::Ui, status: Status, text: &str, p: Palette) -> egui::Response {
    let (icon, fg, bg) = status_look(p, status);
    let max = ui.available_width().max(60.0);
    let galley = truncated(ui.painter(), text, FontId::new(12.0, semibold()), fg, max - 34.0);
    let (rect, response) = ui.allocate_exact_size(vec2(galley.size().x + 34.0, 24.0), Sense::hover());
    ui.painter().rect_filled(rect, 12, bg);
    paint_icon(ui.painter(), pos2(rect.left() + 14.0, rect.center().y), icon, fg);
    ui.painter().galley(pos2(rect.left() + 24.0, rect.center().y - galley.size().y / 2.0), galley, fg);
    response
}

/// A small toggle button for a preset value (selected one is tinted).
pub fn chip(ui: &mut egui::Ui, text: &str, selected: bool, p: Palette) -> egui::Response {
    let fg = if selected { p.accent_text } else { p.text };
    let galley = ui.painter().layout_no_wrap(text.to_owned(), body(), fg);
    let (rect, response) = ui.allocate_exact_size(vec2(galley.size().x + 24.0, CONTROL_HEIGHT), Sense::click());
    let hovered = response.hovered();
    let (fill, edge) = if selected {
        (p.accent_soft, p.accent)
    } else if hovered {
        (p.control_hover, p.accent)
    } else {
        (p.control, p.border)
    };
    ui.painter().rect(rect, CONTROL_RADIUS, fill, Stroke::new(1.0, edge), StrokeKind::Inside);
    ui.painter().galley(rect.center() - galley.size() / 2.0, galley, fg);
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// A file in a list: page icon, name (and a reason under it when it
/// failed), status pill on the right.
pub fn file_row(ui: &mut egui::Ui, name: &str, reason: Option<&str>, status: Status, status_text: &str, p: Palette) {
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 44.0), Sense::hover());
    if resp.hovered() {
        ui.painter().rect_filled(rect, CONTROL_RADIUS, p.hover);
    }
    let painter = ui.painter();
    paint_icon(painter, pos2(rect.left() + 14.0, rect.center().y), Icon::Page, p.muted);
    let pill_w = 180.0;
    let room = rect.width() - 40.0 - pill_w;
    let galley = truncated(painter, name, body(), p.text, room);
    match reason {
        Some(why) => {
            let why = truncated(painter, why, small(), p.error, room);
            let top = rect.center().y - (galley.size().y + why.size().y) / 2.0;
            let gh = galley.size().y;
            painter.galley(pos2(rect.left() + 32.0, top), galley, p.text);
            painter.galley(pos2(rect.left() + 32.0, top + gh), why, p.error);
        }
        None => {
            painter.galley(pos2(rect.left() + 32.0, rect.center().y - galley.size().y / 2.0), galley, p.text);
        }
    }
    let (icon, fg, bg) = status_look(p, status);
    let text = truncated(painter, status_text, FontId::new(12.0, semibold()), fg, pill_w - 40.0);
    let pill = Rect::from_min_size(pos2(rect.right() - 8.0 - text.size().x - 34.0, rect.center().y - 12.0), vec2(text.size().x + 34.0, 24.0));
    painter.rect_filled(pill, 12, bg);
    paint_icon(painter, pos2(pill.left() + 14.0, pill.center().y), icon, fg);
    painter.galley(pos2(pill.left() + 24.0, pill.center().y - text.size().y / 2.0), text, fg);
}

/// A page on the viewer canvas: white sheet with a thin edge. The picture
/// goes inside.
pub fn page_sheet(painter: &egui::Painter, rect: Rect, p: Palette) {
    painter.rect_filled(rect, 0, Color32::WHITE);
    painter.rect_stroke(rect, 0, Stroke::new(1.0, p.page_edge), StrokeKind::Outside);
}

/// A thumbnail's frame; the current page gets an accent ring.
pub fn thumb_frame(painter: &egui::Painter, rect: Rect, current: bool, hovered: bool, p: Palette) {
    let stroke = if current {
        Stroke::new(2.5, p.accent)
    } else if hovered {
        Stroke::new(1.5, p.muted)
    } else {
        Stroke::new(1.0, p.page_edge)
    };
    painter.rect_stroke(rect, 2, stroke, StrokeKind::Outside);
}

/// Thickness of the rules between the bars, the side panel and the canvas.
pub const RULE: f32 = 1.0;

pub fn rule_below(painter: &egui::Painter, rect: Rect, p: Palette) {
    painter.line_segment([rect.left_bottom(), rect.right_bottom()], Stroke::new(RULE, p.border));
}

pub fn rule_above(painter: &egui::Painter, rect: Rect, p: Palette) {
    painter.line_segment([rect.left_top(), rect.right_top()], Stroke::new(RULE, p.border));
}

pub fn rule_right(painter: &egui::Painter, rect: Rect, p: Palette) {
    painter.line_segment([rect.right_top(), rect.right_bottom()], Stroke::new(RULE, p.border));
}

/// Width of the thumbnail column.
pub const THUMB_PANEL: f32 = 168.0;
/// Width of a thumbnail picture.
pub const THUMB_WIDTH: f32 = 112.0;
/// Margin around a page on the canvas.
pub const CANVAS_MARGIN: f32 = 24.0;

/// The empty-state motif: a Publisher page (two columns, a picture, a
/// headline) turning into a PDF.
pub fn paint_motif(painter: &egui::Painter, centre: Pos2, p: Palette) {
    let sheet = Rect::from_center_size(centre + vec2(-26.0, 0.0), vec2(76.0, 98.0));
    let fold = 16.0;
    let outline = vec![
        sheet.left_top(),
        sheet.right_top() - vec2(fold, 0.0),
        sheet.right_top() + vec2(0.0, fold),
        sheet.right_bottom(),
        sheet.left_bottom(),
    ];
    painter.add(Shape::convex_polygon(outline.clone(), p.surface, Stroke::NONE));
    painter.add(Shape::closed_line(outline, Stroke::new(2.0, p.muted)));
    painter.add(Shape::line(
        vec![sheet.right_top() - vec2(fold, 0.0), sheet.right_top() + vec2(-fold, fold), sheet.right_top() + vec2(0.0, fold)],
        Stroke::new(2.0, p.muted),
    ));
    // Headline, picture and two columns of text.
    let l = sheet.left() + 10.0;
    painter.rect_filled(Rect::from_min_size(pos2(l, sheet.top() + 12.0), vec2(38.0, 7.0)), 2, p.accent);
    painter.rect_filled(Rect::from_min_size(pos2(l, sheet.top() + 26.0), vec2(24.0, 20.0)), 2, p.accent_soft);
    painter.rect_stroke(Rect::from_min_size(pos2(l, sheet.top() + 26.0), vec2(24.0, 20.0)), 2, Stroke::new(1.5, p.accent), StrokeKind::Inside);
    for i in 0..3 {
        let y = sheet.top() + 28.0 + i as f32 * 7.0;
        painter.line_segment([pos2(l + 30.0, y), pos2(sheet.right() - 10.0, y)], Stroke::new(2.0, p.track));
    }
    for i in 0..5 {
        let y = sheet.top() + 56.0 + i as f32 * 7.0;
        painter.line_segment([pos2(l, y), pos2(l + 24.0, y)], Stroke::new(2.0, p.track));
        painter.line_segment([pos2(l + 30.0, y), pos2(sheet.right() - 10.0, y)], Stroke::new(2.0, p.track));
    }
    // The arrow and the PDF sheet it becomes.
    let arrow_y = centre.y + 8.0;
    let ax = sheet.right() + 8.0;
    painter.line_segment([pos2(ax, arrow_y), pos2(ax + 22.0, arrow_y)], Stroke::new(2.2, p.accent));
    painter.add(Shape::line(
        vec![pos2(ax + 16.0, arrow_y - 6.0), pos2(ax + 22.0, arrow_y), pos2(ax + 16.0, arrow_y + 6.0)],
        Stroke::new(2.2, p.accent),
    ));
    let pdf = Rect::from_center_size(pos2(ax + 52.0, arrow_y), vec2(38.0, 48.0));
    painter.rect_filled(pdf, 4, p.accent);
    for i in 0..3 {
        let y = pdf.top() + 14.0 + i as f32 * 8.0;
        painter.line_segment([pos2(pdf.left() + 8.0, y), pos2(pdf.right() - 8.0, y)], Stroke::new(2.0, p.on_accent));
    }
}

/// WCAG 2 contrast ratio between two colours (1 to 21).
#[cfg(test)]
fn contrast(a: Color32, b: Color32) -> f32 {
    fn channel(c: u8) -> f32 {
        let c = c as f32 / 255.0;
        if c <= 0.03928 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    }
    fn luminance(c: Color32) -> f32 {
        0.2126 * channel(c.r()) + 0.7152 * channel(c.g()) + 0.0722 * channel(c.b())
    }
    let (la, lb) = (luminance(a), luminance(b));
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn contrast_of_known_pairs() {
        assert!((contrast(Color32::BLACK, Color32::WHITE) - 21.0).abs() < 0.01);
        assert!((contrast(Color32::WHITE, Color32::WHITE) - 1.0).abs() < 0.01);
    }

    /// Every text colour reaches WCAG AA (4.5:1) on what it is drawn on.
    #[test]
    fn text_is_readable_in_both_palettes() {
        for (name, p) in [("light", LIGHT), ("dark", DARK)] {
            let pairs = [
                ("text/bg", p.text, p.bg),
                ("text/surface", p.text, p.surface),
                ("text/hover", p.text, p.hover),
                ("text/track", p.text, p.track),
                ("muted/bg", p.muted, p.bg),
                ("muted/surface", p.muted, p.surface),
                ("muted/hover", p.muted, p.hover),
                ("muted/track", p.muted, p.track),
                ("on_accent/accent", p.on_accent, p.accent),
                ("accent_text/surface", p.accent_text, p.surface),
                ("accent_text/accent_soft", p.accent_text, p.accent_soft),
                ("success/surface", p.success, p.surface),
                ("warn/surface", p.warn, p.surface),
                ("error/surface", p.error, p.surface),
                ("success/success_soft", p.success, p.success_soft),
                ("warn/warn_soft", p.warn, p.warn_soft),
                ("error/error_soft", p.error, p.error_soft),
                ("text/control", p.text, p.control),
            ];
            for (pair, fg, bg) in pairs {
                let ratio = contrast(fg, bg);
                assert!(ratio >= 4.5, "{name} {pair}: {ratio:.2}");
            }
        }
    }
}
