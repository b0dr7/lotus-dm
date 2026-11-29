use std::sync::mpsc;

use eframe::egui;

use crate::core::queue::{self, JobStatus};
use crate::core::settings;
use crate::core::sys;
use crate::engine;
use crate::ui::details;
use crate::ui::lifecycle;
use crate::ui::theme::Palette;
use crate::ui::tray::TrayAction;

use super::{LotusApp, Nav};

impl LotusApp {
    pub(super) fn handle_tray(&mut self, action: TrayAction, ctx: &egui::Context) {
        match action {
            TrayAction::Open => {
                sys::show_main_window();
                self.hidden = false;
                self.parked = false;
                ctx.request_repaint();
                ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
            }
            TrayAction::PauseAll => self.pause_all(),
            TrayAction::ResumeAll => self.resume_all(),
            TrayAction::Speed(kbps) => {
                self.settings.global_speed_limit_kbps = kbps;
                self.settings.traffic_mode = settings::TrafficMode::Custom;
                engine::set_global_limit_kbps(kbps);
                if let Err(err) = settings::save(&self.settings) {
                    eprintln!("lotusdm: settings save failed: {err}");
                }
            }
            TrayAction::Quit => {
                self.quitting = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }

    pub(super) fn pause_all(&mut self) {
        for job in self.queue.iter() {
            if job.status == JobStatus::Running {
                if let Some(control) = self.controls.get(&job.id) {
                    control.request_pause();
                }
            }
        }
    }

    pub(super) fn resume_all(&mut self) {
        for index in 0..self.queue.len() {
            match self.queue[index].status {
                JobStatus::Paused => {
                    let id = self.queue[index].id.clone();
                    if let Some(control) = self.controls.get(&id) {
                        control.request_resume();
                    }
                }
                _ => {}
            }
        }
        self.start_pending();
    }

    pub(super) fn retry_failed(&mut self) {
        for job in self.queue.iter_mut() {
            if job.status == JobStatus::Failed {
                job.status = JobStatus::Queued;
                job.error = None;
                job.received_bytes = 0;
                job.speed_bps = 0;
            }
        }
        self.start_pending();
    }

    pub(super) fn details_panel(&mut self, ctx: &egui::Context, p: &Palette) {
        if !matches!(self.nav, Nav::Home | Nav::Queue | Nav::Site) {
            return;
        }
        let Some(id) = self.selected.clone() else {
            return;
        };
        let Some(index) = self.queue.iter().position(|job| job.id == id) else {
            self.selected = None;
            return;
        };
        let outcome = details::show(ctx, &mut self.queue[index], self.settings.language, p);
        if outcome.close {
            self.selected = None;
        }
        if outcome.changed {
            if let Err(err) = queue::save(&self.queue) {
                eprintln!("lotusdm: queue save failed: {err}");
            }
        }
        let Some(action) = outcome.action else {
            return;
        };
        let job = self.queue[index].clone();
        match action {
            details::Action::Start => {
                lifecycle::spawn_job(&job, &mut self.controls, &self.event_tx);
            }
            details::Action::Pause => {
                if let Some(control) = self.controls.get(&job.id) {
                    control.request_pause();
                }
            }
            details::Action::Resume => {
                if let Some(control) = self.controls.get(&job.id) {
                    control.request_resume();
                } else {
                    lifecycle::spawn_job(&job, &mut self.controls, &self.event_tx);
                }
            }
            details::Action::Cancel => {
                if let Some(control) = self.controls.get(&job.id) {
                    control.request_cancel();
                }
            }
            details::Action::OpenFolder => details::open_folder(&job.folder),
            details::Action::OpenFile => {
                let path = std::path::Path::new(&job.folder).join(&job.filename);
                details::open_file(&path.to_string_lossy());
            }
            details::Action::Convert => {
                let input = std::path::Path::new(&job.folder)
                    .join(&job.filename)
                    .to_string_lossy()
                    .into_owned();
                if let Some(output) = rfd::FileDialog::new()
                    .set_file_name(&job.filename)
                    .save_file()
                {
                    let output = output.to_string_lossy().into_owned();
                    let (tx, rx) = mpsc::channel();
                    std::thread::spawn(move || {
                        let result = match engine::convert::run(&input, &output) {
                            Ok(path) => format!("Converted: {path}"),
                            Err(err) => format!("Convert failed: {err}"),
                        };
                        let _ = tx.send(result);
                    });
                    self.convert_rx = Some(rx);
                    self.convert_msg = Some("Converting...".to_string());
                }
            }
        }
    }
}
