//! `ftp://` and `ftps://` target parsing, split out of the transfer loop
//! so the URL rules stay small and testable.

pub const DEFAULT_PORT: u16 = 21;
/// Implicit TLS port: `ftps://host:990` starts encrypted from the first
/// byte instead of negotiating with AUTH TLS.
pub const IMPLICIT_TLS_PORT: u16 = 990;

pub fn is_ftp(raw: &str) -> bool {
    let text = raw.trim();
    text.get(..7)
        .is_some_and(|scheme| scheme.eq_ignore_ascii_case("ftps://"))
        || text
            .get(..6)
            .is_some_and(|scheme| scheme.eq_ignore_ascii_case("ftp://"))
}

#[derive(Debug, PartialEq, Eq)]
pub struct Target {
    /// host:port as dialed.
    pub address: String,
    /// Hostname without port, used as the TLS server name.
    pub host: String,
    pub user: String,
    pub password: String,
    pub path: String,
    /// True for `ftps://`.
    pub secure: bool,
    /// True when the port says implicit TLS (990).
    pub implicit: bool,
}

impl Target {
    pub fn parse(url: &str) -> Option<Self> {
        let text = url.trim();
        let (rest, secure) = if text
            .get(..7)
            .is_some_and(|scheme| scheme.eq_ignore_ascii_case("ftps://"))
        {
            (&text[7..], true)
        } else if text
            .get(..6)
            .is_some_and(|scheme| scheme.eq_ignore_ascii_case("ftp://"))
        {
            (&text[6..], false)
        } else {
            return None;
        };
        let (authority, path) = match rest.find('/') {
            Some(index) => (&rest[..index], &rest[index..]),
            None => (rest, ""),
        };
        let (userinfo, host_port) = match authority.rsplit_once('@') {
            Some((userinfo, host)) => (Some(userinfo), host),
            None => (None, authority),
        };
        if host_port.is_empty() || path.len() < 2 {
            return None;
        }
        let (user, password) = match userinfo {
            Some(info) => match info.split_once(':') {
                Some((user, password)) => (user.to_string(), password.to_string()),
                None => (info.to_string(), String::new()),
            },
            None => ("anonymous".to_string(), "lotus@".to_string()),
        };
        let (host, port) = split_host_port(host_port);
        let tls_host = host
            .trim_start_matches('[')
            .trim_end_matches(']')
            .to_string();
        Some(Self {
            address: format!("{host}:{port}"),
            host: tls_host,
            user,
            password,
            path: path.to_string(),
            secure,
            implicit: secure && port == IMPLICIT_TLS_PORT,
        })
    }
}

fn split_host_port(authority: &str) -> (String, u16) {
    if let Some(rest) = authority.strip_prefix('[') {
        // [::1] or [::1]:990
        if let Some((host, tail)) = rest.split_once(']') {
            let port = tail
                .strip_prefix(':')
                .and_then(|text| text.parse().ok())
                .unwrap_or(DEFAULT_PORT);
            return (format!("[{host}]"), port);
        }
        return (authority.to_string(), DEFAULT_PORT);
    }
    match authority.rsplit_once(':') {
        Some((host, port))
            if !host.is_empty()
                && !port.is_empty()
                && port.chars().all(|digit| digit.is_ascii_digit()) =>
        {
            (host.to_string(), port.parse().unwrap_or(DEFAULT_PORT))
        }
        _ => (authority.to_string(), DEFAULT_PORT),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_anonymous_and_credential_urls() {
        assert_eq!(
            Target::parse("ftp://ftp.gnu.org/gnu/bash/bash-5.2.tar.gz"),
            Some(Target {
                address: "ftp.gnu.org:21".to_string(),
                host: "ftp.gnu.org".to_string(),
                user: "anonymous".to_string(),
                password: "lotus@".to_string(),
                path: "/gnu/bash/bash-5.2.tar.gz".to_string(),
                secure: false,
                implicit: false,
            })
        );
        assert_eq!(
            Target::parse("  FTP://bob:secret@example.com:2121/pub/file.iso  "),
            Some(Target {
                address: "example.com:2121".to_string(),
                host: "example.com".to_string(),
                user: "bob".to_string(),
                password: "secret".to_string(),
                path: "/pub/file.iso".to_string(),
                secure: false,
                implicit: false,
            })
        );
    }

    #[test]
    fn parses_ftps_as_explicit_tls() {
        let target =
            Target::parse("ftps://user:pass@secure.example.com/pub/report.pdf").expect("ftps url");
        assert!(target.secure);
        assert!(!target.implicit);
        assert_eq!(target.address, "secure.example.com:21");
        assert_eq!(target.host, "secure.example.com");
        assert_eq!(target.user, "user");
        assert_eq!(target.password, "pass");
        assert_eq!(target.path, "/pub/report.pdf");
    }

    #[test]
    fn parses_implicit_tls_on_port_990() {
        let target = Target::parse("ftps://legacy.example.com:990/file.zip").expect("implicit");
        assert!(target.secure);
        assert!(target.implicit);
        assert_eq!(target.address, "legacy.example.com:990");
        assert_eq!(target.host, "legacy.example.com");
        assert!(!Target::parse("ftps://example.com:21/x").unwrap().implicit);
    }

    #[test]
    fn rejects_other_schemes_and_empty_paths() {
        for url in [
            "http://example.com/file.iso",
            "ftps://example.com",
            "ftp://example.com/",
            "ftp://example.com",
            "ftp:///file.iso",
        ] {
            assert!(Target::parse(url).is_none(), "{url}");
        }
        assert!(is_ftp("FTP://host/x"));
        assert!(is_ftp("ftps://host/x"));
        assert!(is_ftp("  FTPS://host/x  "));
        assert!(!is_ftp("https://host/x"));
        assert!(!is_ftp("sftps://host/x"));
    }

    #[test]
    fn splits_ipv6_authorities() {
        let target = Target::parse("ftp://[::1]:2121/x.bin").expect("ipv6");
        assert_eq!(target.address, "[::1]:2121");
        assert_eq!(target.host, "::1");
    }
}
