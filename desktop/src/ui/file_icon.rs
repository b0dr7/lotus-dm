use eframe::egui::{self, Align2, Color32, CornerRadius, FontId, Rect};

use crate::ui::theme::Palette;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Video,
    Audio,
    Archive,
    App,
    Image,
    Doc,
    Other,
}

fn ext_of(name: &str) -> &str {
    if let Some((stem, ext)) = name.rsplit_once('.') {
        if !stem.is_empty() && ext.len() <= 8 && !ext.contains(['/', '\\']) {
            return ext;
        }
    }
    ""
}

fn kind_of(name: &str) -> Kind {
    let ext = ext_of(name).to_ascii_lowercase();
    match ext.as_str() {
        "mp4" | "mkv" | "avi" | "mov" | "flv" | "webm" | "m4v" | "mpg" | "mpeg" | "ts" => {
            Kind::Video
        }
        "mp3" | "flac" | "wav" | "ogg" | "oga" | "m4a" | "aac" | "opus" | "wma" => Kind::Audio,
        "zip" | "rar" | "7z" | "tar" | "gz" | "bz2" | "xz" | "zst" | "iso" => Kind::Archive,
        "exe" | "msi" | "dll" | "apk" | "deb" | "rpm" | "dmg" | "bat" | "cmd" | "msp" => Kind::App,
        "png" | "jpg" | "jpeg" | "gif" | "svg" | "bmp" | "webp" | "ico" | "heic" => Kind::Image,
        "pdf" | "txt" | "doc" | "docx" | "xls" | "xlsx" | "ppt" | "pptx" | "csv" | "md"
        | "epub" => Kind::Doc,
        _ => Kind::Other,
    }
}

fn label_of(name: &str) -> String {
    let ext = ext_of(name);
    if ext.is_empty() || ext.len() > 4 {
        "FILE".to_string()
    } else {
        ext.to_ascii_uppercase()
    }
}

/// (glyph colour, chip background). Gold stays reserved for accents, so each
/// family gets its own muted hue, darkened when the theme is light.
fn colors(kind: Kind, p: &Palette) -> (Color32, Color32) {
    let light = (p.bg.r() as u32 + p.bg.g() as u32 + p.bg.b() as u32) > 384;
    let (r, g, b) = match kind {
        Kind::Video if light => (0x3D, 0x63, 0xA8),
        Kind::Video => (0x7E, 0xA8, 0xF0),
        Kind::Audio if light => (0x7A, 0x4F, 0xA8),
        Kind::Audio => (0xC0, 0x8C, 0xE8),
        Kind::Archive if light => (0xA8, 0x5F, 0x28),
        Kind::Archive => (0xE0, 0x9B, 0x5A),
        Kind::App if light => (0x2E, 0x8B, 0x57),
        Kind::App => (0x63, 0xC1, 0x8B),
        Kind::Image if light => (0xB0, 0x3F, 0x78),
        Kind::Image => (0xE8, 0x83, 0xB0),
        Kind::Doc if light => (0x2F, 0x77, 0x99),
        Kind::Doc => (0x6F, 0xB8, 0xD8),
        Kind::Other => return (p.muted, p.surface2),
    };
    (
        Color32::from_rgb(r, g, b),
        Color32::from_rgba_unmultiplied(r, g, b, 40),
    )
}

/// Rounded chip showing the file extension, colour-coded by family.
pub fn draw(ui: &mut egui::Ui, rect: Rect, name: &str, p: &Palette) {
    let (fg, bg) = colors(kind_of(name), p);
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(10), bg);
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        label_of(name),
        FontId::proportional(10.5),
        fg,
    );
}

/// Chip for directory rows in the site explorer.
pub fn draw_dir(ui: &mut egui::Ui, rect: Rect, p: &Palette) {
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(10), p.surface2);
    painter.rect(
        rect,
        CornerRadius::same(10),
        Color32::TRANSPARENT,
        egui::Stroke::new(1.0_f32, p.border),
        egui::StrokeKind::Inside,
    );
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        "DIR",
        FontId::proportional(10.0),
        p.muted,
    );
}
