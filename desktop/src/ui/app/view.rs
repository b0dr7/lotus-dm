use eframe::egui::{self, RichText, Vec2};

use crate::core::queue::{self, DownloadJob, JobStatus};
use crate::engine;
use crate::ui::add_dialog;
use crate::ui::batch_dialog;
use crate::ui::clipboard_watch::PromptAction;
use crate::ui::file_icon;
use crate::ui::help_view;
use crate::ui::i18n::{self, Key};
use crate::ui::queue_view;
use crate::ui::settings_view;
use crate::ui::theme::Palette;
use crate::ui::zip_pick;

use super::{LotusApp, Nav};

impl LotusApp {
    pub(super) fn central(&mut self, ui: &mut egui::Ui, p: &Palette) {
        match self.nav {
            Nav::Home => {
                ui.add_space(16.0);
                ui.heading(i18n::tr(self.settings.language, Key::NavHome));
                ui.label(
                    RichText::new(i18n::tr(self.settings.language, Key::HomeSubtitle))
                        .color(p.muted)
                        .size(12.5),
                );
                ui.add_space(16.0);
                queue_view::stats_row(ui, &self.queue, self.settings.language, p);
                ui.add_space(18.0);
                queue_view::summary_line(ui, &self.queue, p);
                ui.add_space(10.0);
                let picked = queue_view::list_panel(
                    ui,
                    &mut self.queue,
                    self.filter,
                    &self.selected,
                    &mut self.controls,
                    &self.event_tx,
                    self.settings.language,
                    p,
                );
                if let Some(id) = picked {
                    self.selected = Some(id);
                }
            }
            Nav::Queue => {
                ui.add_space(16.0);
                ui.heading(i18n::tr(self.settings.language, Key::NavQueue));
                ui.add_space(12.0);
                if queue_view::filters_row(
                    ui,
                    &self.queue,
                    &mut self.filter,
                    self.settings.language,
                    p,
                ) {
                    self.queue.retain(|job| job.status != JobStatus::Done);
                    if let Err(err) = queue::save(&self.queue) {
                        eprintln!("lotusdm: queue save failed: {err}");
                    }
                }
                ui.add_space(12.0);
                let picked = queue_view::list_panel(
                    ui,
                    &mut self.queue,
                    self.filter,
                    &self.selected,
                    &mut self.controls,
                    &self.event_tx,
                    self.settings.language,
                    p,
                );
                if let Some(id) = picked {
                    self.selected = Some(id);
                }
            }
            Nav::Site => self.site_view(ui, p),
            Nav::Spider => {
                let picked = crate::ui::spider::spider_panel(
                    &mut self.spider,
                    ui,
                    self.settings.language,
                    p,
                );
                if !picked.is_empty() {
                    let folder = self.settings.default_folder.clone();
                    for url in picked {
                        let filename = queue::derive_filename(&url);
                        self.queue
                            .push(DownloadJob::new_queued(url, filename, folder.clone()));
                    }
                    if let Err(err) = queue::save(&self.queue) {
                        eprintln!("lotusdm: queue save failed: {err}");
                    }
                    self.start_pending();
                }
            }
            Nav::Settings => {
                egui::ScrollArea::vertical()
                    .id_salt("settings-scroll")
                    .show(ui, |ui| {
                        settings_view::settings_panel(ui, &mut self.settings, self.bridge_port, p);
                        crate::ui::settings_filters::filters_section(
                            ui,
                            &mut self.settings,
                            &self.bridge_filter,
                            p,
                        );
                    });
            }
            Nav::Help => {
                help_view::help_panel(ui, self.settings.language, p);
            }
        }
    }

    fn site_view(&mut self, ui: &mut egui::Ui, p: &Palette) {
        let lang = self.settings.language;
        ui.add_space(16.0);
        ui.heading(i18n::tr(lang, Key::NavSite));
        ui.add_space(12.0);
        ui.horizontal(|ui| {
            ui.add_sized(
                [ui.available_width() - 90.0, 30.0],
                egui::TextEdit::singleline(&mut self.site_url)
                    .hint_text("https://example.com/files/"),
            );
            let browse =
                egui::Button::new(i18n::tr(lang, Key::Browse)).min_size(Vec2::new(78.0, 30.0));
            if ui.add(browse).clicked() && !self.site_url.trim().is_empty() {
                let url = self.site_url.trim().to_string();
                match engine::site_explorer::fetch(&url) {
                    Ok(entries) => self.site_entries = entries,
                    Err(_) => self.site_entries.clear(),
                }
            }
        });
        ui.add_space(12.0);
        if self.site_entries.is_empty() {
            ui.label(RichText::new(i18n::tr(lang, Key::SiteEmpty)).color(p.muted));
            return;
        }
        let entries = self.site_entries.clone();
        for entry in &entries {
            let mut download: Option<(String, String)> = None;
            ui.horizontal(|ui| {
                let (rect, _) = ui.allocate_exact_size(Vec2::new(34.0, 34.0), egui::Sense::hover());
                if entry.is_dir {
                    file_icon::draw_dir(ui, rect, p);
                } else {
                    file_icon::draw(ui, rect, &entry.name, p);
                }
                ui.label(RichText::new(entry.name.as_str()).color(p.text));
                if !entry.is_dir {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let button = egui::Button::new(i18n::tr(lang, Key::SiteDownload))
                            .min_size(Vec2::new(96.0, 26.0));
                        if ui.add(button).clicked() {
                            download = Some((entry.url.clone(), entry.name.clone()));
                        }
                    });
                }
            });
            if let Some((url, filename)) = download {
                let folder = self.settings.default_folder.clone();
                self.queue
                    .push(DownloadJob::new_queued(url, filename, folder));
                if let Err(err) = queue::save(&self.queue) {
                    eprintln!("lotusdm: queue save failed: {err}");
                }
                self.start_pending();
            }
        }
    }

    pub(super) fn dialogs(&mut self, ctx: &egui::Context, p: &Palette) {
        add_dialog::add_dialog_window(
            ctx,
            &mut self.queue,
            &mut self.add_dialog,
            &self.settings.default_folder,
            self.settings.language,
            p,
        );
        batch_dialog::batch_dialog_window(
            ctx,
            &mut self.queue,
            &mut self.batch_dialog,
            &self.settings.default_folder,
            self.settings.language,
            p,
        );
        zip_pick::zip_window(ctx, &mut self.zip_pick, &self.settings.default_folder, p);
        if let Some(action) = self.watch.show(ctx, p) {
            match action {
                PromptAction::Add => {
                    if let Some(url) = self.watch.pending.take() {
                        let filename = queue::derive_filename(&url);
                        let folder = self.settings.default_folder.clone();
                        self.queue
                            .push(DownloadJob::new_queued(url, filename, folder));
                        if let Err(err) = queue::save(&self.queue) {
                            eprintln!("lotusdm: queue save failed: {err}");
                        }
                    }
                }
                PromptAction::Dismiss => {
                    self.watch.pending = None;
                }
            }
        }
    }
}
