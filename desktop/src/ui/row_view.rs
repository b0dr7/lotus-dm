use std::collections::HashMap;
use std::sync::mpsc::Sender;
use std::sync::Arc;

use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontId, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2,
};

use crate::core::queue::{host_of, DownloadJob, JobStatus, Priority};
use crate::core::settings::Lang;
use crate::engine::{Control, Event};
use crate::ui::file_icon;
use crate::ui::format;
use crate::ui::row_buttons;
use crate::ui::theme::Palette;

const ROW_H: f32 = 96.0;
const PAD: f32 = 12.0;
const ICON: f32 = 34.0;

/// One download card:
///   icon · name · status chip          (top line)
///   host · quality                     (second line)
///   progress text · action buttons     (band)
///   floor progress bar · percent       (bottom edge)
pub fn row(
    ui: &mut egui::Ui,
    job: &DownloadJob,
    lang: Lang,
    p: &Palette,
    error_color: Color32,
    selected: bool,
    controls: &mut HashMap<String, Arc<Control>>,
    tx: &Sender<Event>,
) -> bool {
    let width = ui.available_width().max(0.0);
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, ROW_H), Sense::click());

    let fill = if selected { p.surface2 } else { p.surface };
    ui.painter().rect_filled(rect, CornerRadius::same(12), fill);
    let border = if selected {
        Stroke::new(1.0_f32, p.accent)
    } else if response.hovered() {
        Stroke::new(1.0_f32, p.hover)
    } else {
        Stroke::new(1.0_f32, p.border)
    };
    ui.painter().rect(
        rect,
        CornerRadius::same(12),
        Color32::TRANSPARENT,
        border,
        StrokeKind::Inside,
    );

    let left = rect.left() + PAD;
    let right = rect.right() - PAD;
    let text_left = left + ICON + 12.0;

    let icon_rect = Rect::from_min_size(Pos2::new(left, rect.top() + 11.0), Vec2::splat(ICON));
    file_icon::draw(ui, icon_rect, &job.filename, p);

    let painter = ui.painter();

    // status chip, centred on the name line
    let (chip_fg, chip_bg) = chip_colors(job.status, p, error_color);
    let chip_galley = painter.layout_no_wrap(
        status_label(job).to_string(),
        FontId::proportional(12.0),
        chip_fg,
    );
    let chip_size = chip_galley.size() + Vec2::new(14.0, 6.0);
    let chip_rect = Rect::from_min_size(
        Pos2::new(right - chip_size.x, rect.top() + 26.0 - chip_size.y / 2.0),
        chip_size,
    );
    painter.rect_filled(chip_rect, CornerRadius::same(11), chip_bg);
    painter.galley(chip_rect.min + Vec2::new(7.0, 3.0), chip_galley, chip_fg);

    // priority marker between the name and the chip; the name clips before it
    let mut name_right = chip_rect.left() - 8.0;
    if job.priority != Priority::Normal {
        let (text, color) = match job.priority {
            Priority::High => ("HIGH", p.accent),
            Priority::Low => ("LOW", p.muted),
            Priority::Normal => ("", p.muted),
        };
        let galley = painter.layout_no_wrap(text.to_string(), FontId::proportional(10.0), color);
        let x = (name_right - galley.size().x).max(text_left);
        painter.galley(
            Pos2::new(x, chip_rect.center().y - galley.size().y / 2.0),
            galley,
            color,
        );
        name_right = (x - 8.0).max(text_left);
    }

    // file name, clipped before the chip
    let name_clip = Rect::from_min_max(
        Pos2::new(text_left, rect.top()),
        Pos2::new(name_right.max(text_left), rect.top() + 40.0),
    );
    painter.with_clip_rect(name_clip).text(
        Pos2::new(text_left, rect.top() + 26.0),
        Align2::LEFT_CENTER,
        &job.filename,
        FontId::proportional(14.0),
        p.text,
    );

    // source line
    let host_text = if job.quality.is_some() {
        format!(
            "{}  ·  {}",
            host_of(&job.url),
            job.quality.as_deref().unwrap_or("")
        )
    } else {
        host_of(&job.url)
    };
    let host_text = if job.tag.is_empty() {
        host_text
    } else {
        format!("{host_text}  ·  {}", job.tag)
    };
    painter
        .with_clip_rect(Rect::from_min_max(
            Pos2::new(text_left, rect.top() + 40.0),
            Pos2::new(right, rect.top() + 54.0),
        ))
        .text(
            Pos2::new(text_left, rect.top() + 47.0),
            Align2::LEFT_CENTER,
            host_text,
            FontId::proportional(12.0),
            p.muted,
        );

    // action band: progress text on the left, buttons on the right
    let band_y = rect.top() + 56.0;
    let buttons_w = row_buttons::draw_buttons(ui, job, lang, band_y, right, p, controls, tx);
    let painter = ui.painter();
    let meta_right = (right - buttons_w - 12.0).max(text_left);
    let meta_clip = Rect::from_min_max(
        Pos2::new(text_left, band_y),
        Pos2::new(meta_right, band_y + 24.0),
    );
    let meta_pos = Pos2::new(text_left, band_y + 12.0);
    if job.status == JobStatus::Failed {
        if let Some(error) = &job.error {
            painter.with_clip_rect(meta_clip).text(
                meta_pos,
                Align2::LEFT_CENTER,
                error,
                FontId::proportional(12.0),
                error_color,
            );
        }
    } else {
        let meta = format::progress_line(
            job.received_bytes,
            job.total_bytes,
            job.speed_bps,
            job.status == JobStatus::Running,
        );
        painter.with_clip_rect(meta_clip).text(
            meta_pos,
            Align2::LEFT_CENTER,
            meta,
            FontId::proportional(12.0),
            p.muted,
        );
    }

    // floor progress bar + percent
    let percent_w = draw_percent(ui, job, right, rect.bottom() - 7.0, p);
    draw_progress_bar(
        ui,
        job,
        left,
        right - percent_w - 10.0,
        rect.bottom() - 10.0,
        p,
    );

    response.clicked()
}

fn draw_percent(
    ui: &mut egui::Ui,
    job: &DownloadJob,
    right: f32,
    center_y: f32,
    p: &Palette,
) -> f32 {
    let text = format::percent_text(job.received_bytes, job.total_bytes);
    let galley = ui
        .painter()
        .layout_no_wrap(text, FontId::proportional(11.5), p.muted);
    let width = galley.size().x;
    ui.painter().galley(
        Pos2::new(right - width, center_y - galley.size().y / 2.0),
        galley,
        p.muted,
    );
    width
}

fn draw_progress_bar(
    ui: &mut egui::Ui,
    job: &DownloadJob,
    left: f32,
    right: f32,
    y: f32,
    p: &Palette,
) {
    let bar_right = right.max(left + 40.0);
    let bar = Rect::from_min_max(Pos2::new(left, y), Pos2::new(bar_right, y + 6.0));

    ui.painter()
        .rect_filled(bar, CornerRadius::same(3), p.surface2);
    ui.painter().rect(
        bar,
        CornerRadius::same(3),
        Color32::TRANSPARENT,
        Stroke::new(1.0_f32, p.border),
        StrokeKind::Inside,
    );

    if job.total_bytes == 0 || job.received_bytes == 0 {
        return;
    }
    let fraction = (job.received_bytes as f64 / job.total_bytes as f64).clamp(0.0, 1.0) as f32;
    let fill_width = bar.width() * fraction;
    if fill_width < 1.0 {
        return;
    }
    let fill = Rect::from_min_max(bar.min, Pos2::new(bar.min.x + fill_width, bar.max.y));
    ui.painter()
        .rect_filled(fill, CornerRadius::same(3), p.accent);
}

fn status_label(job: &DownloadJob) -> &'static str {
    if job.status == JobStatus::Queued {
        if let Some(start) = job.start_at {
            let now_ms = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis() as u64)
                .unwrap_or(0);
            if start > now_ms {
                return "Scheduled";
            }
        }
    }
    job.status.label()
}

fn chip_colors(status: JobStatus, p: &Palette, error_color: Color32) -> (Color32, Color32) {
    match status {
        JobStatus::Queued => (p.muted, p.surface2),
        JobStatus::Running => (p.accent, p.accent_tint),
        JobStatus::Paused => (p.hover, p.hover_tint),
        JobStatus::Done => (p.text, p.surface2),
        JobStatus::Failed => (
            error_color,
            Color32::from_rgba_unmultiplied(error_color.r(), error_color.g(), error_color.b(), 45),
        ),
    }
}
