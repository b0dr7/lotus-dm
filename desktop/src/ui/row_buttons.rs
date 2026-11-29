use std::collections::HashMap;
use std::sync::mpsc::Sender;
use std::sync::Arc;

use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontId, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2,
};

use crate::core::queue::{DownloadJob, JobStatus};
use crate::core::settings::Lang;
use crate::engine::{Control, Event};
use crate::ui::i18n::{self, Key};
use crate::ui::lifecycle;
use crate::ui::theme::Palette;

const BUTTON_H: f32 = 24.0;
const BUTTON_GAP: f32 = 8.0;

/// Row of action buttons for one job, right-aligned at `right` starting at
/// `band_y`. Returns the width consumed so the meta text can clip before it.
pub fn draw_buttons(
    ui: &mut egui::Ui,
    job: &DownloadJob,
    lang: Lang,
    band_y: f32,
    right: f32,
    p: &Palette,
    controls: &mut HashMap<String, Arc<Control>>,
    tx: &Sender<Event>,
) -> f32 {
    let actions = actions_for(job.status);
    if actions.is_empty() {
        return 0.0;
    }
    let font = FontId::proportional(12.0);
    let mut widths = Vec::with_capacity(actions.len());
    let mut total = 0.0f32;
    for (label, _) in &actions {
        let shown = action_text(lang, label);
        let w = ui
            .painter()
            .layout_no_wrap(shown.to_string(), font.clone(), p.text)
            .size()
            .x
            + 18.0;
        widths.push(w);
        total += w;
    }
    total += BUTTON_GAP * (actions.len() - 1) as f32;

    let mut x = right - total;
    for ((label, primary), width) in actions.iter().zip(widths.iter()) {
        let rect = Rect::from_min_size(Pos2::new(x, band_y), Vec2::new(*width, BUTTON_H));
        let response = ui.allocate_rect(rect, Sense::click());

        let (fill, text_color) = if *primary {
            if response.hovered() {
                (p.hover, p.bg)
            } else {
                (p.accent, p.bg)
            }
        } else if response.hovered() {
            (p.hover_tint, p.hover)
        } else {
            (p.surface, p.text)
        };
        ui.painter().rect_filled(rect, CornerRadius::same(12), fill);
        if !*primary {
            ui.painter().rect(
                rect,
                CornerRadius::same(12),
                Color32::TRANSPARENT,
                Stroke::new(1.0_f32, p.border),
                StrokeKind::Inside,
            );
        }
        ui.painter().text(
            rect.center(),
            Align2::CENTER_CENTER,
            action_text(lang, label),
            font.clone(),
            text_color,
        );
        if response.clicked() {
            act(job, label, controls, tx);
        }
        x += width + BUTTON_GAP;
    }
    total
}

fn action_text(lang: Lang, label: &str) -> &str {
    match label {
        "Start" => i18n::tr(lang, Key::Start),
        "Pause" => i18n::tr(lang, Key::Pause),
        "Resume" => i18n::tr(lang, Key::Resume),
        "Cancel" => i18n::tr(lang, Key::Cancel),
        "Open folder" => i18n::tr(lang, Key::OpenFolder),
        "Retry" => i18n::tr(lang, Key::Retry),
        _ => label,
    }
}

fn actions_for(status: JobStatus) -> Vec<(&'static str, bool)> {
    match status {
        JobStatus::Queued => vec![("Start", true)],
        JobStatus::Running => vec![("Pause", false), ("Cancel", false)],
        JobStatus::Paused => vec![("Resume", true), ("Cancel", false)],
        JobStatus::Done => vec![("Open folder", false)],
        JobStatus::Failed => vec![("Retry", true)],
    }
}

fn act(
    job: &DownloadJob,
    label: &str,
    controls: &mut HashMap<String, Arc<Control>>,
    tx: &Sender<Event>,
) {
    match label {
        "Start" | "Retry" => {
            lifecycle::spawn_job(job, controls, tx);
        }
        "Pause" => {
            if let Some(control) = controls.get(&job.id) {
                control.request_pause();
            }
        }
        "Resume" => {
            if let Some(control) = controls.get(&job.id) {
                control.request_resume();
            }
        }
        "Cancel" => {
            if let Some(control) = controls.get(&job.id) {
                control.request_cancel();
            }
        }
        "Open folder" => crate::ui::details::open_folder(&job.folder),
        _ => {}
    }
}
