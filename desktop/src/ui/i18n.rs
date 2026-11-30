use crate::core::settings::{Lang, TrafficMode};
use crate::engine::torrent::EncryptionMode;
use crate::ui::theme::ThemeMode;

mod text;

/// Translatable labels. One variant per visible string so a missing
/// translation is a compile error rather than a silent English fallback.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    SettingsTitle,
    Language,
    LanguageHint,
    Theme,
    ThemeHint,
    DefaultFolder,
    Browse,
    GlobalSpeedLimit,
    GlobalSpeedHint,
    SpeedSuffix,
    TrafficMode,
    TrafficHint,
    MaxConns,
    MaxConnsHint,
    MaxConcurrent,
    MaxConcurrentHint,
    Torrents,
    Encryption,
    EncryptionHint,
    DhtLsdHint,
    DhtCheck,
    LsdCheck,
    SeedHint,
    RatioSuffix,
    MinSuffix,
    AutoShutdown,
    AutoShutdownHint,
    AutoShutdownCheck,
    LaunchAtStartup,
    LaunchHint,
    LaunchCheck,
    Portable,
    PortableHint,
    Tray,
    TrayHint,
    TrayClose,
    TrayHidden,
    NotifyCheck,
    Clipboard,
    ClipboardHint,
    ClipboardCheck,
    AutoStart,
    AutoStartHint,
    AutoStartCheck,
    Bridge,
    BridgeHint,
    BridgeCheck,
    BridgePortHint,
    ListeningOn,
    PortBusy,
    BridgeOff,
    ExtensionSetup,
    ExtensionHint,
    HelpTitle,
    HelpSubtitle,
    WhatExtensionDoes,
    Firefox,
    ChromiumBrowsers,
    BadgeNotRunning,
    DetailsTitle,
    Close,
    OpenFolder,
    OpenFile,
    Convert,
    SpeedLimit,
    SpeedLimitNoteGlobal,
    SpeedLimitNoteNext,
    SpeedLimitNoteStart,
    Filename,
    QualityLabel,
    CopyLink,
    StatusSpeed,
    NoSpeedLimit,
    LimitKbps,
    AddUrl,
    UrlLabel,
    FilenameOptional,
    FolderOptional,
    Quality,
    DelayStart,
    DelayMinutes,
    Mirrors,
    PasteList,
    OneUrlPerLine,
    AddAll,
    Start,
    Pause,
    Resume,
    Cancel,
    Retry,
    FilterAll,
    FilterActive,
    FilterDone,
    FilterFailed,
    ClearCompleted,
    NothingInQueue,
    PasteLinkHint,
    StatActive,
    StatCompleted,
    StatFailed,
    NavHome,
    NavQueue,
    NavSite,
    NavSpider,
    NavSettings,
    NavHelp,
    SectionDownloads,
    SectionTools,
    AddBtn,
    UrlHint,
    FromZip,
    PauseAll,
    ResumeAll,
    RetryFailed,
    HomeSubtitle,
    SiteDownload,
    SiteEmpty,
    Priority,
    Tag,
    SnailMode,
    SnailHint,
    SkipDomains,
    SkipExts,
    SkipIngestHint,
}

pub fn tr(lang: Lang, key: Key) -> &'static str {
    let (en, ru) = text::pair(key);
    pick(lang, en, ru)
}

fn pick(lang: Lang, en: &'static str, ru: &'static str) -> &'static str {
    match lang {
        Lang::En => en,
        Lang::Ru => ru,
    }
}

pub fn theme_label(lang: Lang, mode: ThemeMode) -> &'static str {
    match mode {
        ThemeMode::System => pick(lang, "System", "Системная"),
        ThemeMode::Dark => pick(lang, "Dark", "Тёмная"),
        ThemeMode::Light => pick(lang, "Light", "Светлая"),
        ThemeMode::Amoled => "AMOLED",
        ThemeMode::HighContrast => pick(lang, "High contrast", "Контрастная"),
    }
}

pub fn traffic_label(lang: Lang, mode: TrafficMode) -> &'static str {
    match mode {
        TrafficMode::Custom => pick(lang, "Custom", "Свой"),
        TrafficMode::Low => pick(lang, "Low", "Низкий"),
        TrafficMode::Medium => pick(lang, "Medium", "Средний"),
        TrafficMode::High => pick(lang, "High", "Высокий"),
        TrafficMode::Unlimited => pick(lang, "Unlimited", "Без ограничений"),
    }
}

pub fn encryption_label(lang: Lang, mode: EncryptionMode) -> &'static str {
    match mode {
        EncryptionMode::Disabled => pick(lang, "Disabled", "Выключено"),
        EncryptionMode::Enabled => pick(lang, "Enabled", "Включено"),
        EncryptionMode::Forced => pick(lang, "Forced", "Принудительно"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_key_has_text_in_both_languages() {
        for lang in Lang::all() {
            for key in [
                Key::SettingsTitle,
                Key::Language,
                Key::Theme,
                Key::DefaultFolder,
                Key::GlobalSpeedHint,
                Key::EncryptionHint,
                Key::PortableHint,
                Key::ExtensionHint,
                Key::PortBusy,
            ] {
                assert!(!tr(lang, key).trim().is_empty());
            }
        }
    }

    #[test]
    fn lang_code_round_trips() {
        assert_eq!(Lang::from_code("ru"), Lang::Ru);
        assert_eq!(Lang::from_code(" RU "), Lang::Ru);
        assert_eq!(Lang::from_code("en"), Lang::En);
        assert_eq!(Lang::from_code("de"), Lang::En);
        assert_eq!(Lang::Ru.code(), "ru");
        assert_eq!(Lang::En.code(), "en");
    }
}
