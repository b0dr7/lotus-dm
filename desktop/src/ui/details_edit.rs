use eframe::egui::{self, RichText};

use crate::core::queue::{DownloadJob, Priority, JOB_TAGS};
use crate::core::settings::Lang;
use crate::ui::i18n::{self, Key};
use crate::ui::theme::Palette;

/// Editable metadata below the details grid: priority, tag, speed limit,
/// filename, quality. Returns true when anything changed.
pub fn show(ui: &mut egui::Ui, job: &mut DownloadJob, lang: Lang, p: &Palette) -> bool {
    let mut changed = false;

    ui.label(RichText::new(i18n::tr(lang, Key::Priority)).color(p.text));
    ui.add_space(2.0);
    let mut priority = job.priority;
    ui.horizontal_wrapped(|ui| {
        for candidate in [Priority::High, Priority::Normal, Priority::Low] {
            if ui
                .selectable_label(priority == candidate, candidate.label())
                .clicked()
            {
                priority = candidate;
            }
        }
    });
    if priority != job.priority {
        job.priority = priority;
        changed = true;
    }

    ui.add_space(8.0);
    ui.label(RichText::new(i18n::tr(lang, Key::Tag)).color(p.text));
    ui.add_space(2.0);
    let mut tag = job.tag.clone();
    ui.horizontal_wrapped(|ui| {
        if ui.selectable_label(tag.is_empty(), "None").clicked() {
            tag = String::new();
        }
        for candidate in JOB_TAGS {
            if ui.selectable_label(tag == candidate, candidate).clicked() {
                tag = candidate.to_string();
            }
        }
    });
    if tag != job.tag {
        job.tag = tag;
        changed = true;
    }

    ui.add_space(8.0);
    ui.label(RichText::new(i18n::tr(lang, Key::SpeedLimit)).color(p.text));
    ui.add_space(2.0);
    let mut limit = job.speed_limit_kbps;
    let response = ui.add(
        egui::DragValue::new(&mut limit)
            .range(0..=102_400u64)
            .speed(16)
            .suffix(" KB/s"),
    );
    if response.changed() {
        job.speed_limit_kbps = limit;
        changed = true;
    }
    let note = if job.speed_limit_kbps == 0 {
        i18n::tr(lang, Key::SpeedLimitNoteGlobal)
    } else if matches!(
        job.status,
        crate::core::queue::JobStatus::Running | crate::core::queue::JobStatus::Paused
    ) {
        i18n::tr(lang, Key::SpeedLimitNoteNext)
    } else {
        i18n::tr(lang, Key::SpeedLimitNoteStart)
    };
    ui.label(RichText::new(note).size(11.5).color(p.muted));

    ui.add_space(8.0);
    ui.label(RichText::new(i18n::tr(lang, Key::Filename)).color(p.text));
    ui.add_space(2.0);
    let mut name = job.filename.clone();
    let name_response =
        ui.add(egui::TextEdit::singleline(&mut name).desired_width(ui.available_width()));
    if name_response.changed() && !name.trim().is_empty() {
        job.filename = name.trim().to_string();
        changed = true;
    }

    if let Some(quality) = &job.quality {
        ui.add_space(8.0);
        ui.label(
            RichText::new(i18n::tr(lang, Key::QualityLabel).replace("{quality}", quality))
                .color(p.text),
        );
    }

    changed
}
