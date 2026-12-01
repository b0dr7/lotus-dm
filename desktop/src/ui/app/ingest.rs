use crate::core::bridge;
use crate::core::queue::{self, DownloadJob, JobStatus};
use crate::core::sys;
use crate::engine::{EngineState, Event};
use crate::ui::lifecycle;
use crate::ui::tray;

use super::LotusApp;

impl LotusApp {
    pub(super) fn submit_url(&mut self) {
        let url = self.url_input.trim().to_string();
        if url.is_empty() {
            return;
        }
        let filename = queue::derive_filename(&url);
        let folder = self.settings.default_folder.clone();
        self.queue
            .push(DownloadJob::new_queued(url, filename, folder));
        if let Err(err) = queue::save(&self.queue) {
            eprintln!("lotusdm: queue save failed: {err}");
        }
        self.start_pending();
        self.url_input.clear();
    }

    pub(super) fn drain_bridge(&mut self) {
        while let Ok(request) = self.bridge_rx.try_recv() {
            let filename = request
                .filename
                .unwrap_or_else(|| queue::derive_filename(&request.url));
            let folder = self.settings.default_folder.clone();
            let mut job = DownloadJob::new_queued(request.url, filename, folder);
            job.quality = request.quality;
            self.queue.push(job);
            if let Err(err) = queue::save(&self.queue) {
                eprintln!("lotusdm: queue save failed: {err}");
            }
        }
        self.start_pending();
    }

    pub(super) fn drain_bridge_cmds(&mut self) {
        use bridge::BridgeCmd;
        while let Ok(cmd) = self.bridge_cmd_rx.try_recv() {
            match cmd {
                BridgeCmd::List { reply } => {
                    let jobs: Vec<bridge::BridgeJob> = self
                        .queue
                        .iter()
                        .map(|j| bridge::BridgeJob {
                            id: j.id.clone(),
                            url: j.url.clone(),
                            filename: j.filename.clone(),
                            status: j.status.label().to_string(),
                            received: j.received_bytes,
                            total: j.total_bytes,
                            speed: j.speed_bps,
                        })
                        .collect();
                    let _ = reply.send(jobs);
                }
                BridgeCmd::Pause { id, reply } => {
                    let ok = if let Some(c) = self.controls.get(&id) {
                        c.request_pause();
                        true
                    } else {
                        false
                    };
                    let _ = reply.send(ok);
                }
                BridgeCmd::Resume { id, reply } => {
                    let ok = if let Some(c) = self.controls.get(&id) {
                        c.request_resume();
                        true
                    } else if let Some(job) = self.queue.iter().find(|j| j.id == id).cloned() {
                        lifecycle::spawn_job(&job, &mut self.controls, &self.event_tx);
                        true
                    } else {
                        false
                    };
                    let _ = reply.send(ok);
                }
                BridgeCmd::Cancel { id, reply } => {
                    let ok = if let Some(c) = self.controls.get(&id) {
                        c.request_cancel();
                        true
                    } else {
                        false
                    };
                    let _ = reply.send(ok);
                }
            }
        }
    }

    pub(super) fn drain_events(&mut self) {
        while let Ok(event) = self.event_rx.try_recv() {
            match event {
                Event::Progress {
                    id,
                    received,
                    total,
                    speed_bps,
                } => {
                    if let Some(job) = self.queue.iter_mut().find(|job| job.id == id) {
                        job.received_bytes = received;
                        job.total_bytes = total;
                        job.speed_bps = speed_bps;
                    }
                }
                Event::NoResume { id } => {
                    let mut changed = false;
                    if let Some(job) = self.queue.iter_mut().find(|job| job.id == id) {
                        job.no_resume = true;
                        changed = true;
                    }
                    if changed {
                        if let Err(err) = queue::save(&self.queue) {
                            eprintln!("lotusdm: queue save failed: {err}");
                        }
                    }
                }
                Event::Name { id, name } => {
                    let mut changed = false;
                    if let Some(job) = self.queue.iter_mut().find(|job| job.id == id) {
                        if job.filename != name {
                            job.filename = name;
                            changed = true;
                        }
                    }
                    if changed {
                        if let Err(err) = queue::save(&self.queue) {
                            eprintln!("lotusdm: queue save failed: {err}");
                        }
                    }
                }
                Event::State { id, state } => self.apply_state(&id, state),
            }
        }
    }

    fn apply_state(&mut self, id: &str, state: EngineState) {
        let finished = match &state {
            EngineState::Done => Some(true),
            EngineState::Failed(_) => Some(false),
            _ => None,
        };
        let failure = match &state {
            EngineState::Failed(message) => message.clone(),
            _ => String::new(),
        };
        match &state {
            EngineState::Failed(_) => self.retry.on_failure(id),
            EngineState::Done => self.retry.forget(id),
            _ => {}
        }
        // Fail over while a retry is still scheduled: the backoff requeue
        // then lands on the next mirror instead of the dead URL.
        let rotate = matches!(state, EngineState::Failed(_)) && self.retry.will_retry(id);
        let terminal = matches!(
            state,
            EngineState::Queued | EngineState::Done | EngineState::Failed(_)
        );
        let mut changed = false;
        if let Some(job) = self.queue.iter_mut().find(|job| job.id == id) {
            match state {
                EngineState::Running => {
                    job.status = JobStatus::Running;
                    job.error = None;
                    changed = true;
                }
                EngineState::Paused => {
                    job.status = JobStatus::Paused;
                    job.speed_bps = 0;
                    changed = true;
                }
                EngineState::Queued => {
                    job.status = JobStatus::Queued;
                    job.speed_bps = 0;
                    changed = true;
                }
                EngineState::Done => {
                    job.status = JobStatus::Done;
                    job.speed_bps = 0;
                    if job.total_bytes == 0 {
                        job.total_bytes = job.received_bytes;
                    }
                    changed = true;
                }
                EngineState::Failed(message) => {
                    job.status = JobStatus::Failed;
                    job.error = Some(message);
                    job.speed_bps = 0;
                    if rotate {
                        job.rotate_mirror();
                    }
                    changed = true;
                }
            }
        }
        if terminal {
            self.controls.remove(id);
        }
        if changed {
            if let Err(err) = queue::save(&self.queue) {
                eprintln!("lotusdm: queue save failed: {err}");
            }
        }
        if let Some(finished_ok) = finished {
            self.notify_finished(id, finished_ok, &failure);
        }
    }

    fn notify_finished(&self, id: &str, finished_ok: bool, message: &str) {
        if !self.settings.notifications {
            return;
        }
        let name = self
            .queue
            .iter()
            .find(|job| job.id == id)
            .map(|job| job.filename.clone())
            .unwrap_or_default();
        let name = if name.is_empty() {
            "Download".to_string()
        } else {
            name
        };
        if finished_ok {
            tray::notify("Download finished", &format!("{name} is ready."), false);
        } else if !self.retry.will_retry(id) {
            tray::notify("Download failed", &format!("{name} - {message}"), true);
        }
    }

    pub(super) fn start_pending(&mut self) {
        lifecycle::start_pending(
            &mut self.queue,
            &mut self.controls,
            &self.event_tx,
            self.settings.max_concurrent_downloads,
        );
    }

    pub(super) fn maybe_auto_start(&mut self) {
        if !self.settings.auto_start_enabled {
            self.auto_armed = true;
            return;
        }
        let (hour, minute) = sys::local_hm();
        if hour == self.settings.auto_start_hour && minute == self.settings.auto_start_minute {
            if self.auto_armed {
                self.auto_armed = false;
                lifecycle::start_all_queued(
                    &mut self.queue,
                    &mut self.controls,
                    &self.event_tx,
                    self.settings.max_concurrent_downloads,
                );
            }
        } else {
            self.auto_armed = true;
        }
    }
}
