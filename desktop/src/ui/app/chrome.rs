use eframe::egui::{
    self, Align, CornerRadius, Layout, RichText, Sense, SidePanel, Stroke, TopBottomPanel, Vec2,
};

use crate::core::queue::JobStatus;
use crate::ui::batch_dialog::BatchDialog;
use crate::ui::i18n::{self, Key};
use crate::ui::sidebar;
use crate::ui::theme::Palette;
use crate::ui::zip_pick::ZipPick;

use super::{LotusApp, Nav, NAV_WIDTH};

impl LotusApp {
    pub(super) fn sidebar(&mut self, ctx: &egui::Context, p: &Palette) {
        SidePanel::left("nav")
            .resizable(false)
            .default_width(NAV_WIDTH)
            .frame(
                egui::Frame::side_top_panel(&ctx.style())
                    .fill(p.bg)
                    .stroke(Stroke::new(1.0_f32, p.border)),
            )
            .show(ctx, |ui| {
                ui.add_space(12.0);
                let (_, logo_rect) = ui.allocate_space(Vec2::new(ui.available_width(), 76.0));
                sidebar::draw_logo(ui, logo_rect, p);
                ui.add_space(4.0);
                sidebar::wordmark(ui, p);

                let lang = self.settings.language;
                let total = self.queue.len();
                let active = self
                    .queue
                    .iter()
                    .filter(|job| {
                        matches!(
                            job.status,
                            JobStatus::Queued | JobStatus::Running | JobStatus::Paused
                        )
                    })
                    .count();

                sidebar::section_header(ui, i18n::tr(lang, Key::SectionDownloads), p);
                if sidebar::nav_pill(
                    ui,
                    i18n::tr(lang, Key::NavHome),
                    Some(total),
                    self.nav == Nav::Home,
                    p,
                ) {
                    self.nav = Nav::Home;
                }
                if sidebar::nav_pill(
                    ui,
                    i18n::tr(lang, Key::NavQueue),
                    Some(active),
                    self.nav == Nav::Queue,
                    p,
                ) {
                    self.nav = Nav::Queue;
                }

                sidebar::section_header(ui, i18n::tr(lang, Key::SectionTools), p);
                if sidebar::nav_pill(
                    ui,
                    i18n::tr(lang, Key::NavSite),
                    None,
                    self.nav == Nav::Site,
                    p,
                ) {
                    self.nav = Nav::Site;
                }
                if sidebar::nav_pill(
                    ui,
                    i18n::tr(lang, Key::NavSpider),
                    None,
                    self.nav == Nav::Spider,
                    p,
                ) {
                    self.nav = Nav::Spider;
                }

                ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
                    ui.add_space(10.0);
                    sidebar::version_row(ui, p);
                    sidebar::status_row(ui, p);
                    ui.add_space(12.0);
                    if sidebar::nav_pill(
                        ui,
                        i18n::tr(lang, Key::NavHelp),
                        None,
                        self.nav == Nav::Help,
                        p,
                    ) {
                        self.nav = Nav::Help;
                    }
                    if sidebar::nav_pill(
                        ui,
                        i18n::tr(lang, Key::NavSettings),
                        None,
                        self.nav == Nav::Settings,
                        p,
                    ) {
                        self.nav = Nav::Settings;
                    }
                });
            });
    }

    pub(super) fn toolbar(&mut self, ctx: &egui::Context, p: &Palette) {
        TopBottomPanel::top("toolbar")
            .frame(
                egui::Frame::side_top_panel(&ctx.style())
                    .fill(p.bg)
                    .stroke(Stroke::new(1.0_f32, p.border)),
            )
            .show(ctx, |ui| {
                ui.add_space(9.0);
                // Laid out right to left so the URL field always claims the
                // remaining width, whatever the window size.
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let lang = self.settings.language;
                    if let Some(msg) = &self.convert_msg {
                        ui.label(RichText::new(msg.as_str()).size(11.0).color(p.muted));
                        ui.add_space(10.0);
                    }

                    let any_failed = self.queue.iter().any(|j| j.status == JobStatus::Failed);
                    if ui
                        .add_enabled(
                            any_failed,
                            egui::Button::new(i18n::tr(lang, Key::RetryFailed))
                                .min_size(Vec2::new(90.0, 30.0)),
                        )
                        .clicked()
                    {
                        self.retry_failed();
                    }
                    if ui
                        .add(
                            egui::Button::new(i18n::tr(lang, Key::ResumeAll))
                                .min_size(Vec2::new(90.0, 30.0)),
                        )
                        .clicked()
                    {
                        self.resume_all();
                    }
                    if ui
                        .add(
                            egui::Button::new(i18n::tr(lang, Key::PauseAll))
                                .min_size(Vec2::new(84.0, 30.0)),
                        )
                        .clicked()
                    {
                        self.pause_all();
                    }

                    group_sep(ui, p);

                    if ui
                        .add(
                            egui::Button::new(i18n::tr(lang, Key::FromZip))
                                .min_size(Vec2::new(84.0, 30.0)),
                        )
                        .clicked()
                    {
                        self.zip_pick = Some(ZipPick::default());
                    }
                    if ui
                        .add(
                            egui::Button::new(i18n::tr(lang, Key::PasteList))
                                .min_size(Vec2::new(88.0, 30.0)),
                        )
                        .clicked()
                    {
                        self.batch_dialog = Some(BatchDialog::default());
                    }

                    group_sep(ui, p);

                    let can_add = !self.url_input.trim().is_empty();
                    let add =
                        egui::Button::new(RichText::new(i18n::tr(lang, Key::AddBtn)).color(p.bg))
                            .fill(p.accent)
                            .min_size(Vec2::new(62.0, 30.0));
                    let add_response = ui.add_enabled(can_add, add);

                    let field_w = ui.available_width().max(150.0);
                    let edit = ui.add_sized(
                        [field_w, 30.0],
                        egui::TextEdit::singleline(&mut self.url_input)
                            .hint_text(i18n::tr(lang, Key::UrlHint)),
                    );
                    let enter = edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    if add_response.clicked() || (enter && can_add) {
                        self.submit_url();
                    }
                });
                ui.add_space(9.0);
            });
    }
}

/// 1px soft divider between toolbar button groups.
fn group_sep(ui: &mut egui::Ui, p: &Palette) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(1.0, 22.0), Sense::hover());
    ui.painter()
        .rect_filled(rect, CornerRadius::same(1), p.border);
}
