//! Skip filters for the automatic ingest paths (browser bridge, clipboard
//! watcher). Manual adds - typing a URL, the add dialog, batch paste - are
//! never filtered: the user asked for those on purpose.

use std::sync::{Arc, RwLock};

/// Live filter shared with the bridge thread so a settings edit takes
/// effect without restarting the listener.
pub type SharedFilter = Arc<RwLock<SkipFilter>>;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SkipFilter {
    pub domains: String,
    pub exts: String,
}

impl SkipFilter {
    pub fn new(domains: &str, exts: &str) -> Self {
        Self {
            domains: domains.to_string(),
            exts: exts.to_string(),
        }
    }

    pub fn share(self) -> SharedFilter {
        Arc::new(RwLock::new(self))
    }

    pub fn is_skipped(&self, url: &str, filename: &str) -> bool {
        is_skipped(url, filename, &self.domains, &self.exts)
    }
}

pub fn is_skipped(url: &str, filename: &str, domains: &str, exts: &str) -> bool {
    let domain_list = parse_list(domains);
    if !domain_list.is_empty() && domain_matches(&hostname_of(url), &domain_list) {
        return true;
    }
    let ext_list = parse_list(exts);
    if !ext_list.is_empty() {
        let ext = extension_of(filename, url);
        if !ext.is_empty() && ext_list.iter().any(|entry| entry == &ext) {
            return true;
        }
    }
    false
}

fn parse_list(text: &str) -> Vec<String> {
    text.split(|ch: char| ch.is_whitespace() || ch == ',' || ch == ';')
        .map(|entry| {
            entry
                .trim()
                .trim_start_matches("*.")
                .trim_start_matches('.')
        })
        .filter(|entry| !entry.is_empty())
        .map(|entry| entry.to_ascii_lowercase())
        .collect()
}

fn hostname_of(url: &str) -> String {
    let after_scheme = match url.split_once("://") {
        Some((_, rest)) => rest,
        None => return String::new(),
    };
    let authority = after_scheme
        .split(['/', '?', '#'])
        .next()
        .unwrap_or_default()
        .rsplit('@')
        .next()
        .unwrap_or_default();
    if authority.starts_with('[') {
        return authority
            .split(']')
            .next()
            .unwrap_or_default()
            .trim_start_matches('[')
            .to_ascii_lowercase();
    }
    authority
        .split(':')
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase()
}

fn domain_matches(host: &str, patterns: &[String]) -> bool {
    !host.is_empty()
        && patterns
            .iter()
            .any(|pattern| host == pattern.as_str() || host.ends_with(&format!(".{pattern}")))
}

fn extension_of(filename: &str, url: &str) -> String {
    let mut source = filename.trim().to_string();
    if source.is_empty() {
        source = url.split(['?', '#']).next().unwrap_or("").to_string();
    }
    let base = source.rsplit(['/', '\\']).next().unwrap_or("");
    match base.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() && ext.len() <= 8 => ext.to_ascii_lowercase(),
        _ => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_filters_never_skip() {
        assert!(!is_skipped("https://a.com/f.iso", "f.iso", "", ""));
        assert!(!is_skipped("https://a.com/f.iso", "f.iso", "  , ; ", " . "));
    }

    #[test]
    fn domain_matches_host_and_subdomains() {
        assert!(is_skipped(
            "https://cdn.example.com/file.bin",
            "file.bin",
            "example.com",
            ""
        ));
        assert!(is_skipped(
            "https://example.com/file.bin",
            "file.bin",
            "*.example.com",
            ""
        ));
        assert!(is_skipped(
            "https://EXAMPLE.com/file.bin",
            "file.bin",
            " example.com , other.net ",
            ""
        ));
        assert!(!is_skipped(
            "https://notexample.com/file.bin",
            "file.bin",
            "example.com",
            ""
        ));
        assert!(!is_skipped(
            "https://a.com/file.bin",
            "file.bin",
            "b.com",
            ""
        ));
    }

    #[test]
    fn extension_matches_filename_then_url() {
        assert!(is_skipped("https://a.com/dl?id=1", "setup.exe", "", "exe"));
        assert!(is_skipped("https://a.com/setup.EXE", "", "", ".exe"));
        assert!(!is_skipped(
            "https://a.com/setup.exe",
            "setup.exe",
            "",
            "msi"
        ));
        assert!(is_skipped("https://a.com/arch.tar.gz", "", "", "gz"));
        assert!(!is_skipped("https://a.com/page", "page", "", "gz"));
    }

    #[test]
    fn ipv6_hostname_is_stripped() {
        assert_eq!(hostname_of("http://[::1]:8080/x"), "::1");
        assert_eq!(
            hostname_of("https://user@Host.Example:443/x"),
            "host.example"
        );
    }
}
