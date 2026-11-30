use eframe::egui::{self, RichText};

use crate::core::settings::{self, Settings};
use crate::core::skip::{SharedFilter, SkipFilter};
use crate::ui::i18n::{self, Key};
use crate::ui::theme::Palette;

/// Snail mode + the skip lists. Rendered right after the main settings
/// panel; edits persist to settings and push the live bridge filter.
pub fn filters_section(ui: &mut egui::Ui, cfg: &mut Settings, filter: &SharedFilter, p: &Palette) {
    let lang = cfg.language;
    ui.add_space(14.0);

    let mut changed = ui
        .checkbox(&mut cfg.snail_mode, i18n::tr(lang, Key::SnailMode))
        .changed();
    ui.label(RichText::new(i18n::tr(lang, Key::SnailHint)).color(p.muted));
    // A snail toggle reasserts the effective limit on the engine's next frame.

    ui.add_space(12.0);
    ui.label(RichText::new(i18n::tr(lang, Key::SkipDomains)).color(p.text));
    ui.add_space(2.0);
    let mut changed = ui
        .add(
            egui::TextEdit::singleline(&mut cfg.skip_domains)
                .desired_width(ui.available_width())
                .hint_text("example.com, intranet.local"),
        )
        .changed();
    ui.add_space(6.0);
    ui.label(RichText::new(i18n::tr(lang, Key::SkipExts)).color(p.text));
    ui.add_space(2.0);
    changed |= ui
        .add(
            egui::TextEdit::singleline(&mut cfg.skip_exts)
                .desired_width(ui.available_width())
                .hint_text("exe, msi, iso"),
        )
        .changed();
    ui.add_space(4.0);
    ui.label(
        RichText::new(i18n::tr(lang, Key::SkipIngestHint))
            .size(11.5)
            .color(p.muted),
    );

    if changed {
        persist(cfg);
        if let Ok(mut guard) = filter.write() {
            *guard = SkipFilter::new(&cfg.skip_domains, &cfg.skip_exts);
        }
    }
}

fn persist(cfg: &Settings) {
    if let Err(err) = settings::save(cfg) {
        eprintln!("lotusdm: settings save failed: {err}");
    }
}
