use eframe::egui::{self, Align2, RichText, Vec2};

use crate::core::queue::{derive_filename, save, DownloadJob};
use crate::core::settings::Lang;
use crate::ui::i18n::{self, Key};
use crate::ui::theme::Palette;

#[derive(Default)]
pub struct AddDialog {
    pub url: String,
    pub filename: String,
    pub folder: String,
    pub quality: Option<String>,
    pub start_in: String,
    pub delay: bool,
    /// Mirror URLs, one per line.
    pub mirrors: String,
}

pub fn add_dialog_window(
    ctx: &egui::Context,
    queue: &mut Vec<DownloadJob>,
    add_dialog: &mut Option<AddDialog>,
    default_folder: &str,
    lang: Lang,
    p: &Palette,
) {
    let Some(mut dialog) = add_dialog.take() else {
        return;
    };
    let mut open = true;
    let mut cancel = false;
    let mut submit = false;

    egui::Window::new(i18n::tr(lang, Key::AddUrl))
        .collapsible(false)
        .resizable(false)
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
        .open(&mut open)
        .show(ctx, |ui| {
            ui.add_space(4.0);
            ui.label(i18n::tr(lang, Key::UrlLabel));
            ui.add_sized(
                [ui.available_width(), 26.0],
                egui::TextEdit::singleline(&mut dialog.url)
                    .hint_text("https://example.com/file.zip"),
            );
            ui.label(i18n::tr(lang, Key::FilenameOptional));
            ui.add_sized(
                [ui.available_width(), 26.0],
                egui::TextEdit::singleline(&mut dialog.filename)
                    .hint_text("derived from URL if empty"),
            );
            ui.add_space(8.0);
            ui.label(i18n::tr(lang, Key::FolderOptional));
            ui.add_sized(
                [ui.available_width(), 26.0],
                egui::TextEdit::singleline(&mut dialog.folder).hint_text(default_folder),
            );
            if crate::engine::media::is_media(&dialog.url) {
                ui.add_space(8.0);
                ui.label(i18n::tr(lang, Key::Quality));
                let video_pick = |pick: &str| {
                    pick.ends_with('p')
                        && pick[..pick.len() - 1].chars().all(|c| c.is_ascii_digit())
                        && !pick.is_empty()
                };
                let candidates: Vec<String> = if dialog
                    .quality
                    .as_deref()
                    .is_some_and(|pick| !video_pick(pick))
                {
                    crate::engine::media::audio_qualities()
                        .iter()
                        .map(|q| q.label.clone())
                        .collect::<Vec<String>>()
                } else {
                    crate::engine::media::video_qualities()
                        .iter()
                        .map(|q| q.label.clone())
                        .collect::<Vec<String>>()
                };
                for candidate in candidates {
                    let selected = dialog.quality.as_deref() == Some(candidate.as_str());
                    if ui.selectable_label(selected, candidate.clone()).clicked() {
                        dialog.quality = Some(candidate);
                    }
                }
            }
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.checkbox(&mut dialog.delay, i18n::tr(lang, Key::DelayStart));
                if dialog.delay {
                    ui.label(i18n::tr(lang, Key::DelayMinutes));
                    ui.add_sized([72.0, 26.0], egui::TextEdit::singleline(&mut dialog.start_in));
                }
            });
            ui.add_space(8.0);
            ui.label(i18n::tr(lang, Key::Mirrors));
            ui.add_space(2.0);
            ui.add_sized(
                [ui.available_width(), 40.0],
                egui::TextEdit::multiline(&mut dialog.mirrors),
            );
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                let can_submit = !dialog.url.trim().is_empty();
                let add = egui::Button::new(RichText::new(i18n::tr(lang, Key::AddUrl)).color(p.bg)).fill(p.accent);
                if ui.add_enabled(can_submit, add).clicked() {
                    submit = true;
                }
                if ui.button(i18n::tr(lang, Key::Cancel)).clicked() {
                    cancel = true;
                }
            });
            ui.add_space(4.0);
        });

    if cancel {
        open = false;
    }

    if submit {
        let url = dialog.url.trim().to_string();
        let filename = if dialog.filename.trim().is_empty() {
            derive_filename(&url)
        } else {
            dialog.filename.trim().to_string()
        };
        let folder = if dialog.folder.trim().is_empty() {
            default_folder.to_string()
        } else {
            dialog.folder.trim().to_string()
        };
        let quality = if crate::engine::media::is_media(&url) {
            dialog.quality.clone().or_else(|| {
                Some(crate::engine::media::resolve(
                    crate::engine::media::MediaKind::Video,
                    "720p",
                ).label)
            })
        } else {
            None
        };
        let start_at = if dialog.delay {
            dialog
                .start_in
                .trim()
                .parse::<u32>()
                .ok()
                .map(|minutes| {
                    let now = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .unwrap_or_default()
                        .as_millis() as u64;
                    now + (minutes as u64) * 60_000
                })
        } else {
            None
        };
        let mirrors: Vec<String> = dialog
            .mirrors
            .trim()
            .lines()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .collect();
        let mut job = DownloadJob::new_queued(url, filename, folder);
        job.quality = quality;
        job.start_at = start_at;
        job.mirrors = mirrors;
        queue.push(job);
        if let Err(err) = save(queue) {
            eprintln!("lotusdm: queue save failed: {err}");
        }
    } else if open {
        *add_dialog = Some(dialog);
    }
}
