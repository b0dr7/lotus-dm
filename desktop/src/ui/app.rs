mod actions;
mod chrome;
mod ingest;
mod view;

use std::collections::HashMap;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;

use eframe::egui::{self, CentralPanel};

use crate::core::bridge;
use crate::core::queue::{self, DownloadJob, JobStatus};
use crate::core::settings::{self, Settings};
use crate::core::skip::{self, SharedFilter};
use crate::core::sys;
use crate::engine::{self, Control, Event};
use crate::ui::add_dialog::AddDialog;
use crate::ui::batch_dialog::BatchDialog;
use crate::ui::clipboard_watch::ClipboardWatch;
use crate::ui::lifecycle;
use crate::ui::queue_view::{self, Filter};
use crate::ui::spider::SpiderState;
use crate::ui::theme::{self, ThemeMode};
use crate::ui::tray::{self, Tray};
use crate::ui::zip_pick::ZipPick;

const NAV_WIDTH: f32 = 214.0;

pub struct LotusApp {
    settings: Settings,
    nav: Nav,
    filter: Filter,
    selected: Option<String>,
    url_input: String,
    site_url: String,
    site_entries: Vec<engine::site_explorer::SiteEntry>,
    spider: SpiderState,
    zip_pick: Option<ZipPick>,
    queue: Vec<DownloadJob>,
    add_dialog: Option<AddDialog>,
    batch_dialog: Option<BatchDialog>,
    controls: HashMap<String, Arc<Control>>,
    event_tx: Sender<Event>,
    event_rx: Receiver<Event>,
    retry: lifecycle::RetryTracker,
    watch: ClipboardWatch,
    auto_armed: bool,
    bridge_rx: Receiver<bridge::AddRequest>,
    bridge_cmd_rx: Receiver<bridge::BridgeCmd>,
    bridge_port: Option<u16>,
    bridge_filter: SharedFilter,
    /// Global limit currently wired into the engine; reasserted whenever
    /// settings drift (snail mode wins over the plain global limit).
    applied_limit: u64,
    convert_msg: Option<String>,
    convert_rx: Option<Receiver<String>>,
    light_theme: bool,
    _tray: Option<Tray>,
    quitting: bool,
    hidden: bool,
    parked: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Nav {
    Home,
    Queue,
    Site,
    Spider,
    Settings,
    Help,
}

impl LotusApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        theme::install_system_fonts(&cc.egui_ctx);
        let settings = settings::load();
        theme::apply(settings.theme_mode, &cc.egui_ctx);
        let light_theme = theme::is_light(settings.theme_mode);
        let applied_limit = settings.effective_global_limit();
        engine::set_global_limit_kbps(applied_limit);
        engine::torrent::set_policy(settings.torrent_policy());

        let mut queue = queue::load();
        for job in queue.iter_mut() {
            if matches!(job.status, JobStatus::Running | JobStatus::Paused) {
                job.status = JobStatus::Queued;
                job.speed_bps = 0;
            }
        }

        let (event_tx, event_rx) = mpsc::channel();
        let (bridge_tx, bridge_rx) = mpsc::channel();
        let (bridge_cmd_tx, bridge_cmd_rx) = mpsc::channel();
        let bridge_filter =
            skip::SkipFilter::new(&settings.skip_domains, &settings.skip_exts).share();
        let bridge_port = if settings.bridge_enabled {
            let ctx = cc.egui_ctx.clone();
            bridge::start(
                settings.bridge_port,
                bridge_tx,
                bridge_cmd_tx,
                Arc::clone(&bridge_filter),
                Arc::new(move || ctx.request_repaint()),
            )
        } else {
            None
        };
        let tray = Tray::new(&cc.egui_ctx);
        let hidden = settings.start_hidden;
        Self {
            settings,
            nav: Nav::Home,
            filter: Filter::All,
            selected: None,
            url_input: String::new(),
            site_url: String::new(),
            site_entries: Vec::new(),
            spider: SpiderState::default(),
            zip_pick: None,
            queue,
            add_dialog: None,
            batch_dialog: None,
            controls: HashMap::new(),
            event_tx,
            event_rx,
            retry: lifecycle::RetryTracker::default(),
            watch: ClipboardWatch::default(),
            auto_armed: true,
            bridge_rx,
            bridge_cmd_rx,
            bridge_port,
            bridge_filter,
            applied_limit,
            convert_msg: None,
            convert_rx: None,
            light_theme,
            _tray: tray,
            quitting: false,
            hidden,
            parked: false,
        }
    }
}

impl eframe::App for LotusApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let effective = self.settings.effective_global_limit();
        if effective != self.applied_limit {
            engine::set_global_limit_kbps(effective);
            self.applied_limit = effective;
        }
        tray::set_speed_hint(effective);
        for action in tray::poll() {
            self.handle_tray(action, ctx);
        }

        self.drain_bridge();
        self.drain_bridge_cmds();
        self.drain_events();

        if let Some(rx) = &self.convert_rx {
            if let Ok(msg) = rx.try_recv() {
                self.convert_msg = Some(msg);
                self.convert_rx = None;
            }
        }

        if ctx.input(|input| input.viewport().close_requested())
            && self.settings.close_to_tray
            && !self.quitting
        {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            sys::hide_main_window();
            self.hidden = true;
            self.parked = true;
        }
        if self.hidden {
            if !self.parked {
                sys::hide_main_window();
                self.parked = true;
            }
            ctx.request_repaint_after(std::time::Duration::from_millis(500));
        }

        if self.settings.auto_shutdown && !self.queue.is_empty() {
            let all_done = self
                .queue
                .iter()
                .all(|job| matches!(job.status, JobStatus::Done | JobStatus::Failed));
            if all_done {
                self.quitting = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
        lifecycle::pump_retries(&mut self.queue, &mut self.retry);
        self.start_pending();
        self.maybe_auto_start();
        self.watch.poll(ctx, self.settings.clipboard_watch);
        // Clipboard links go through the skip filter: a hit never reaches
        // the prompt, so nothing is queued and nothing is lost.
        if self.watch.pending.as_deref().is_some_and(|url| {
            skip::is_skipped(
                url,
                "",
                &self.settings.skip_domains,
                &self.settings.skip_exts,
            )
        }) {
            self.watch.pending = None;
        }

        if ctx.input_mut(|input| input.consume_key(egui::Modifiers::COMMAND, egui::Key::T)) {
            self.settings.theme_mode = self.settings.theme_mode.next();
            theme::apply(self.settings.theme_mode, ctx);
            self.light_theme = theme::is_light(self.settings.theme_mode);
            if let Err(err) = settings::save(&self.settings) {
                eprintln!("lotusdm: settings save failed: {err}");
            }
        }

        if theme::is_light(self.settings.theme_mode) != self.light_theme {
            self.light_theme = theme::is_light(self.settings.theme_mode);
            theme::apply(self.settings.theme_mode, ctx);
        }
        if self.settings.theme_mode == ThemeMode::System {
            ctx.request_repaint_after(std::time::Duration::from_secs(15));
        }

        let p = theme::palette(self.settings.theme_mode);
        self.sidebar(ctx, &p);
        self.toolbar(ctx, &p);
        queue_view::status_bar(
            ctx,
            &self.queue,
            self.settings.effective_global_limit(),
            self.settings.language,
            &p,
        );
        self.details_panel(ctx, &p);

        CentralPanel::default().show(ctx, |ui| self.central(ui, &p));
        self.dialogs(ctx, &p);
    }
}
