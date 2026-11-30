use eframe::egui::{self, RichText, Stroke, Vec2};

use crate::core::queue::{host_of, DownloadJob, JobStatus};
use crate::core::settings::Lang;
use crate::ui::format;
use crate::ui::i18n::{self, Key};
use crate::ui::theme::Palette;

pub enum Action {
    Start,
    Pause,
    Resume,
    Cancel,
    OpenFolder,
    OpenFile,
    Convert,
}

pub struct Outcome {
    pub action: Option<Action>,
    pub changed: bool,
    pub close: bool,
}

pub fn open_folder(folder: &str) {
    #[cfg(windows)]
    let mut command = std::process::Command::new("explorer");
    #[cfg(not(windows))]
    let mut command = std::process::Command::new("xdg-open");
    command.arg(folder);
    let _ = command.spawn();
}

pub fn open_file(path: &str) {
    #[cfg(windows)]
    let mut command = std::process::Command::new("cmd");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.args(["/C", "start", "", path]);
        command.creation_flags(0x0800_0000); /* CREATE_NO_WINDOW */
    }
    #[cfg(not(windows))]
    let mut command = std::process::Command::new("xdg-open");
    #[cfg(not(windows))]
    {
        command.arg(path);
    }
    let _ = command.spawn();
}

pub fn show(ctx: &egui::Context, job: &mut DownloadJob, lang: Lang, p: &Palette) -> Outcome {
    let mut outcome = Outcome {
        action: None,
        changed: false,
        close: false,
    };

    egui::SidePanel::right("job-details")
        .resizable(false)
        .exact_width(296.0)
        .frame(
            egui::Frame::side_top_panel(&ctx.style())
                .fill(p.bg)
                .stroke(Stroke::new(1.0_f32, p.border)),
        )
        .show(ctx, |ui| {
            ui.add_space(14.0);
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(i18n::tr(lang, Key::DetailsTitle))
                        .size(15.0)
                        .strong()
                        .color(p.text),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button(i18n::tr(lang, Key::Close)).clicked() {
                        outcome.close = true;
                    }
                });
            });
            ui.add_space(6.0);

            ui.horizontal(|ui| {
                let (rect, _) = ui.allocate_exact_size(Vec2::new(34.0, 34.0), egui::Sense::hover());
                crate::ui::file_icon::draw(ui, rect, &job.filename, p);
                ui.add_space(10.0);
                ui.vertical(|ui| {
                    ui.label(
                        RichText::new(job.filename.as_str())
                            .size(14.0)
                            .color(p.text),
                    );
                    ui.label(
                        RichText::new(format!(
                            "{}  ·  {}",
                            job.status.label(),
                            format::percent_text(job.received_bytes, job.total_bytes)
                        ))
                        .size(12.0)
                        .color(p.muted),
                    );
                });
            });
            ui.add_space(10.0);

            let fraction = if job.total_bytes == 0 {
                0.0
            } else {
                (job.received_bytes as f64 / job.total_bytes as f64).clamp(0.0, 1.0) as f32
            };
            ui.add(
                egui::ProgressBar::new(fraction)
                    .fill(p.accent)
                    .desired_width(ui.available_width()),
            );
            ui.add_space(12.0);

            egui::Grid::new("job-details-grid")
                .num_columns(2)
                .spacing([12.0, 7.0])
                .show(ui, |ui| {
                    key(ui, "Source", p);
                    ui.label(RichText::new(host_of(&job.url)).color(p.text));
                    ui.end_row();

                    key(ui, "Size", p);
                    let size = if job.total_bytes > 0 {
                        format!(
                            "{} of {}",
                            format::size(job.received_bytes),
                            format::size(job.total_bytes)
                        )
                    } else if job.received_bytes > 0 {
                        format::size(job.received_bytes)
                    } else {
                        "unknown".to_string()
                    };
                    ui.label(RichText::new(size).color(p.text));
                    ui.end_row();

                    key(ui, "Speed", p);
                    let speed = if job.speed_bps > 0 {
                        format!(
                            "{}  ·  {} left",
                            format::speed(job.speed_bps),
                            format::eta(job.received_bytes, job.total_bytes, job.speed_bps)
                        )
                    } else {
                        "--".to_string()
                    };
                    ui.label(RichText::new(speed).color(p.text));
                    ui.end_row();

                    key(ui, "Folder", p);
                    ui.horizontal(|ui| {
                        ui.add(
                            egui::Label::new(RichText::new(job.folder.as_str()).color(p.text))
                                .wrap(),
                        );
                        if ui.button(i18n::tr(lang, Key::OpenFolder)).clicked() {
                            outcome.action = Some(Action::OpenFolder);
                        }
                    });
                    ui.end_row();
                });

            ui.add_space(10.0);
            if job.status == JobStatus::Failed {
                if let Some(error) = &job.error {
                    ui.label(RichText::new(error.as_str()).size(12.0).color(p.muted));
                    ui.add_space(8.0);
                }
            }

            outcome.changed |= crate::ui::details_edit::show(ui, job, lang, p);

            ui.add_space(14.0);
            ui.horizontal_wrapped(|ui| {
                let (label, action, primary) = match job.status {
                    JobStatus::Queued => (i18n::tr(lang, Key::Start), Action::Start, true),
                    JobStatus::Running => (i18n::tr(lang, Key::Pause), Action::Pause, false),
                    JobStatus::Paused => (i18n::tr(lang, Key::Resume), Action::Resume, true),
                    JobStatus::Failed => (i18n::tr(lang, Key::Retry), Action::Start, true),
                    JobStatus::Done => (i18n::tr(lang, Key::OpenFolder), Action::OpenFolder, false),
                };
                let button = if primary {
                    egui::Button::new(RichText::new(label).color(p.bg)).fill(p.accent)
                } else {
                    egui::Button::new(RichText::new(label).color(p.text))
                };
                if ui.add(button).clicked() {
                    outcome.action = Some(action);
                }
                if job.status == JobStatus::Done
                    && ui.button(i18n::tr(lang, Key::OpenFile)).clicked()
                {
                    outcome.action = Some(Action::OpenFile);
                }
                if job.status == JobStatus::Done
                    && crate::engine::convert::available()
                    && ui.button(i18n::tr(lang, Key::Convert)).clicked()
                {
                    outcome.action = Some(Action::Convert);
                }
                if matches!(
                    job.status,
                    JobStatus::Running | JobStatus::Paused | JobStatus::Queued
                ) && ui.button("Cancel").clicked()
                {
                    outcome.action = Some(Action::Cancel);
                }
                if job.status != JobStatus::Done
                    && ui.button(i18n::tr(lang, Key::CopyLink)).clicked()
                {
                    ui.ctx().copy_text(job.url.clone());
                }
            });

            ui.add_space(10.0);
            ui.label(RichText::new(job.url.as_str()).size(11.0).color(p.muted));
        });

    outcome
}

fn key(ui: &mut egui::Ui, text: &str, p: &Palette) {
    ui.label(RichText::new(text).size(12.0).color(p.muted));
}
