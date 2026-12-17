//! Connect Part 2 relay choice, validation, one-relay map construction, peer relay stripping,
//! and home-relay status classification (0.6.5 CN2.1).
//!
//! Security invariants:
//! - Off by default (`RelayKind::Off`). Unknown `kind` values deserialize safely to `Off`.
//! - `n0` uses exactly ONE user-chosen region (`use1`, `usw1`, `euc1`, or `aps1`) sourced directly
//!   from `iroh::defaults::prod` — never probing all four regions, never hardcoding URLs.
//! - `own` requires `https://`, <= 100 bytes (`RELAY_URL_MAX`), a DNS hostname (no IP literal, no
//!   `localhost`, no `user:password@`, no path other than `/`, no query or fragment; port allowed).
//! - Only the user's chosen relay enters the endpoint's `RelayMap`; foreign relays on peer
//!   addresses are stripped before dialling and refused by `Gatekeeper::before_connect`.

use std::net::IpAddr;

use iroh::defaults::prod::{
    AP_RELAY_HOSTNAME, EU_RELAY_HOSTNAME, NA_EAST_RELAY_HOSTNAME, NA_WEST_RELAY_HOSTNAME,
    default_ap_relay, default_eu_relay, default_na_east_relay, default_na_west_relay,
};
use iroh::endpoint::RelayStatus;
use iroh::{EndpointAddr, RelayConfig, RelayMap, RelayMode, RelayUrl, TransportAddr};
use serde::{Deserialize, Serialize};
use thiserror::Error;
use url::{Host, Url};

use crate::limits::RELAY_URL_MAX;

/// Which relay mode the user chose in Settings → My computers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum RelayKind {
    #[default]
    Off,
    N0,
    Own,
}

impl<'de> Deserialize<'de> for RelayKind {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = Option::<String>::deserialize(deserializer)?;
        Ok(match raw.as_deref() {
            Some("n0") => Self::N0,
            Some("own") => Self::Own,
            // Unknown or missing kinds always read as Off so newer config files never enable a relay silently.
            _ => Self::Off,
        })
    }
}

/// The four n0 public relay regions offered in Settings → My computers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum N0Region {
    Use1,
    Usw1,
    Euc1,
    Aps1,
}

impl N0Region {
    /// All four offered regions in display order.
    pub const ALL: &'static [Self] = &[Self::Use1, Self::Usw1, Self::Euc1, Self::Aps1];

    /// Wire/settings code (`"use1"`, `"usw1"`, `"euc1"`, `"aps1"`).
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Use1 => "use1",
            Self::Usw1 => "usw1",
            Self::Euc1 => "euc1",
            Self::Aps1 => "aps1",
        }
    }

    /// Parses a region wire string.
    #[must_use]
    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "use1" => Some(Self::Use1),
            "usw1" => Some(Self::Usw1),
            "euc1" => Some(Self::Euc1),
            "aps1" => Some(Self::Aps1),
            _ => None,
        }
    }

    /// The hostname from the pinned `iroh::defaults::prod` constants (without trailing dot).
    #[must_use]
    pub fn hostname(self) -> &'static str {
        let raw = match self {
            Self::Use1 => NA_EAST_RELAY_HOSTNAME,
            Self::Usw1 => NA_WEST_RELAY_HOSTNAME,
            Self::Euc1 => EU_RELAY_HOSTNAME,
            Self::Aps1 => AP_RELAY_HOSTNAME,
        };
        raw.trim_end_matches('.')
    }

    /// The pinned `iroh::RelayConfig` for this single region.
    #[must_use]
    pub fn relay_config(self) -> RelayConfig {
        match self {
            Self::Use1 => default_na_east_relay(),
            Self::Usw1 => default_na_west_relay(),
            Self::Euc1 => default_eu_relay(),
            Self::Aps1 => default_ap_relay(),
        }
    }

    /// The canonical `iroh::RelayUrl` for this region.
    #[must_use]
    pub fn relay_url(self) -> RelayUrl {
        self.relay_config().url
    }

    /// Canonical `https://<host>` URL string (without trailing dot or path) for QR/status/UI.
    #[must_use]
    pub fn canonical_url(self) -> String {
        format!("https://{}", self.hostname())
    }

    /// Recognises an n0 public relay URL (with or without trailing dot / slash) and returns its region.
    #[must_use]
    pub fn from_url(raw: &str) -> Option<Self> {
        let parsed = Url::parse(raw.trim()).ok()?;
        if parsed.scheme() != "https" || parsed.port().is_some() {
            return None;
        }
        let host = parsed.host_str()?.trim_end_matches('.');
        Self::ALL
            .iter()
            .copied()
            .find(|r| r.hostname().eq_ignore_ascii_case(host))
    }
}

/// Persisted relay configuration inside `connectSettings.relay`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RelayChoice {
    #[serde(default)]
    pub kind: RelayKind,
    #[serde(default)]
    pub region: Option<N0Region>,
    #[serde(default)]
    pub url: Option<String>,
}

/// Why a relay choice was refused.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum RelayValidationError {
    #[error("Choose a region first.")]
    MissingRegion,
    #[error(
        "That isn't a relay address this app can use. It must start with https:// and name the server."
    )]
    BadAddress,
    #[error("Relay address is too long (at most 100 characters).")]
    TooLong,
}

impl RelayChoice {
    #[must_use]
    pub fn off() -> Self {
        Self {
            kind: RelayKind::Off,
            region: None,
            url: None,
        }
    }

    #[must_use]
    pub fn n0(region: N0Region) -> Self {
        Self {
            kind: RelayKind::N0,
            region: Some(region),
            url: None,
        }
    }

    /// Validates and builds an own-relay choice.
    pub fn own(raw_url: &str) -> Result<Self, RelayValidationError> {
        let clean = validate_own_relay_url(raw_url)?;
        Ok(Self {
            kind: RelayKind::Own,
            region: None,
            url: Some(clean),
        })
    }

    /// Builds a validated `RelayChoice` from raw IPC inputs (`kind`, `region`, `url`).
    pub fn from_parts(
        kind: &str,
        region: Option<&str>,
        url: Option<&str>,
    ) -> Result<Self, RelayValidationError> {
        match kind.trim() {
            "off" => Ok(Self::off()),
            "n0" => {
                let r = region
                    .and_then(N0Region::parse)
                    .ok_or(RelayValidationError::MissingRegion)?;
                Ok(Self::n0(r))
            }
            "own" => {
                let raw = url.ok_or(RelayValidationError::BadAddress)?;
                Self::own(raw)
            }
            _ => Err(RelayValidationError::BadAddress),
        }
    }

    /// Converts an advertised/QR relay URL into the matching `RelayChoice` (`n0` if it matches one
    /// of the four n0 regions, otherwise `own` after validation).
    pub fn from_relay_url(raw_url: &str) -> Result<Self, RelayValidationError> {
        if let Some(region) = N0Region::from_url(raw_url) {
            return Ok(Self::n0(region));
        }
        Self::own(raw_url)
    }

    /// Clamps a saved `RelayChoice` read from JSON so malformed or unknown settings safely fall
    /// back to `Off` without breaking startup.
    #[must_use]
    pub fn clamp(self) -> Self {
        match self.kind {
            RelayKind::Off => Self::off(),
            RelayKind::N0 => match self.region {
                Some(r) => Self::n0(r),
                None => Self::off(),
            },
            RelayKind::Own => match self
                .url
                .as_deref()
                .and_then(|u| validate_own_relay_url(u).ok())
            {
                Some(clean) => Self {
                    kind: RelayKind::Own,
                    region: None,
                    url: Some(clean),
                },
                None => Self::off(),
            },
        }
    }

    #[must_use]
    pub fn is_enabled(&self) -> bool {
        !matches!(self.kind, RelayKind::Off)
    }

    /// Canonical `https://...` URL string for QR payloads, `Status.relay`, and outside-contact notes.
    #[must_use]
    pub fn canonical_url(&self) -> Option<String> {
        match self.kind {
            RelayKind::Off => None,
            RelayKind::N0 => self.region.map(N0Region::canonical_url),
            RelayKind::Own => self.url.clone(),
        }
    }

    /// The `iroh::RelayUrl` matching this choice (when enabled and valid).
    #[must_use]
    pub fn relay_url(&self) -> Option<RelayUrl> {
        match self.kind {
            RelayKind::Off => None,
            RelayKind::N0 => self.region.map(N0Region::relay_url),
            RelayKind::Own => self.url.as_deref().and_then(|u| u.parse::<RelayUrl>().ok()),
        }
    }

    /// Builds the `iroh::RelayMode` for this choice: `Disabled` when off, or `Custom` with a
    /// single-entry `RelayMap` when on.
    pub fn to_relay_mode(&self) -> Result<RelayMode, RelayValidationError> {
        match self.kind {
            RelayKind::Off => Ok(RelayMode::Disabled),
            RelayKind::N0 => {
                let region = self.region.ok_or(RelayValidationError::MissingRegion)?;
                Ok(RelayMode::Custom(RelayMap::from(region.relay_config())))
            }
            RelayKind::Own => {
                let raw = self
                    .url
                    .as_deref()
                    .ok_or(RelayValidationError::BadAddress)?;
                let clean = validate_own_relay_url(raw)?;
                let parsed: RelayUrl = clean
                    .parse()
                    .map_err(|_| RelayValidationError::BadAddress)?;
                Ok(RelayMode::Custom(RelayMap::from(RelayConfig::from(parsed))))
            }
        }
    }
}

/// Validates an own-relay URL strictly per CN2.1:
/// - must start with `https://`
/// - at most `RELAY_URL_MAX` (100) bytes
/// - DNS hostname only (refuses IPv4/IPv6 literals and `localhost`)
/// - no `user:password@`, no path other than empty or `/`, no query, no fragment
/// - optional explicit port allowed
pub fn validate_own_relay_url(raw: &str) -> Result<String, RelayValidationError> {
    validate_relay_url_inner(raw, false)
}

/// Same as [`validate_own_relay_url`], optionally permitting loopback IP literals in local tests
/// where `iroh::test_utils::run_relay_server()` binds `https://127.0.0.1:<port>`.
#[cfg(test)]
pub fn validate_test_relay_url(raw: &str) -> Result<String, RelayValidationError> {
    validate_relay_url_inner(raw, true)
}

fn validate_relay_url_inner(
    raw: &str,
    allow_loopback_ip: bool,
) -> Result<String, RelayValidationError> {
    let trimmed = raw.trim();
    if trimmed.len() > RELAY_URL_MAX {
        return Err(RelayValidationError::TooLong);
    }
    if !trimmed.starts_with("https://") {
        return Err(RelayValidationError::BadAddress);
    }
    let parsed = Url::parse(trimmed).map_err(|_| RelayValidationError::BadAddress)?;
    if parsed.scheme() != "https" {
        return Err(RelayValidationError::BadAddress);
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err(RelayValidationError::BadAddress);
    }
    if parsed.query().is_some() || parsed.fragment().is_some() {
        return Err(RelayValidationError::BadAddress);
    }
    if parsed.path() != "" && parsed.path() != "/" {
        return Err(RelayValidationError::BadAddress);
    }
    let host_text = match parsed.host() {
        Some(Host::Domain(domain)) => {
            let d = domain.trim_end_matches('.');
            if d.is_empty()
                || d.eq_ignore_ascii_case("localhost")
                || !d.contains('.')
                || d.parse::<IpAddr>().is_ok()
            {
                return Err(RelayValidationError::BadAddress);
            }
            d.to_ascii_lowercase()
        }
        Some(Host::Ipv4(ip)) if allow_loopback_ip && ip.is_loopback() => ip.to_string(),
        Some(Host::Ipv6(ip)) if allow_loopback_ip && ip.is_loopback() => format!("[{ip}]"),
        _ => return Err(RelayValidationError::BadAddress),
    };

    let canonical = match parsed.port() {
        Some(port) => format!("https://{host_text}:{port}"),
        None => format!("https://{host_text}"),
    };
    if canonical.len() > RELAY_URL_MAX {
        return Err(RelayValidationError::TooLong);
    }
    Ok(canonical)
}

/// Validates a peer-advertised or QR-embedded relay URL (accepts the four n0 regions or any valid
/// own-relay URL; refuses everything else).
pub fn validate_advertised_relay_url(raw: &str) -> Result<String, RelayValidationError> {
    if let Some(region) = N0Region::from_url(raw) {
        return Ok(region.canonical_url());
    }
    validate_own_relay_url(raw)
}

/// Compares two relay URLs canonically (ignoring trailing dots, trailing slashes, and host case).
#[must_use]
pub fn relay_urls_match(a: &str, b: &str) -> bool {
    let norm = |s: &str| -> Option<(String, Option<u16>)> {
        let u = Url::parse(s.trim()).ok()?;
        if u.scheme() != "https" {
            return None;
        }
        let host = u.host_str()?.trim_end_matches('.').to_ascii_lowercase();
        Some((host, u.port()))
    };
    match (norm(a), norm(b)) {
        (Some(x), Some(y)) => x == y,
        _ => false,
    }
}

/// Strips any `TransportAddr::Relay` from `addr` that does not match `allowed_relay` (so iroh can
/// never dial a peer through a relay the user did not choose).
#[must_use]
pub fn strip_foreign_relays(
    mut addr: EndpointAddr,
    allowed_relay: Option<&RelayUrl>,
) -> EndpointAddr {
    addr.addrs.retain(|ta| match ta {
        TransportAddr::Relay(url) => {
            allowed_relay.is_some_and(|allowed| relay_urls_match(url.as_str(), allowed.as_str()))
        }
        TransportAddr::Ip(_) => true,
        _ => true,
    });
    addr
}

/// Live connection state of the user's configured relay.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RelayRuntimeState {
    #[default]
    Off,
    Connecting,
    Ready,
    Failed,
}

/// Classified relay failure reason surfaced to Settings → My computers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RelayFailure {
    RelayUnreachable,
    RelayRefused,
    RelayCertificate,
    RelayBadAddress,
}

/// Live relay status snapshot derived from `Endpoint::home_relay_status()`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RelayStateSnapshot {
    pub state: RelayRuntimeState,
    pub failure: Option<RelayFailure>,
}

/// Classifies `iroh::endpoint::RelayStatus` entries for the configured `choice`.
#[must_use]
pub fn classify_home_relay_status(
    choice: &RelayChoice,
    statuses: &[RelayStatus],
) -> RelayStateSnapshot {
    if !choice.is_enabled() {
        return RelayStateSnapshot {
            state: RelayRuntimeState::Off,
            failure: None,
        };
    }
    if statuses.is_empty() {
        return RelayStateSnapshot {
            state: RelayRuntimeState::Connecting,
            failure: None,
        };
    }
    if statuses.iter().any(RelayStatus::is_connected) {
        return RelayStateSnapshot {
            state: RelayRuntimeState::Ready,
            failure: None,
        };
    }
    for st in statuses {
        if st.auth_denied_reason().is_some() {
            return RelayStateSnapshot {
                state: RelayRuntimeState::Failed,
                failure: Some(RelayFailure::RelayRefused),
            };
        }
        if let Some(err) = st.last_error() {
            let msg = format!("{err:#}").to_ascii_lowercase();
            let failure = if msg.contains("cert")
                || msg.contains("tls")
                || msg.contains("unknown issuer")
                || msg.contains("invalid certificate")
                || msg.contains("expired")
            {
                RelayFailure::RelayCertificate
            } else if msg.contains("403")
                || msg.contains("401")
                || msg.contains("denied")
                || msg.contains("unauthorized")
                || msg.contains("forbidden")
            {
                RelayFailure::RelayRefused
            } else {
                RelayFailure::RelayUnreachable
            };
            return RelayStateSnapshot {
                state: RelayRuntimeState::Failed,
                failure: Some(failure),
            };
        }
    }
    RelayStateSnapshot {
        state: RelayRuntimeState::Connecting,
        failure: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::identity::DeviceKey;

    #[test]
    fn relay_off_means_relay_mode_disabled() {
        let choice = RelayChoice::off();
        assert!(!choice.is_enabled());
        assert_eq!(choice.to_relay_mode().unwrap(), RelayMode::Disabled);
        assert!(choice.canonical_url().is_none());
    }

    #[test]
    fn n0_relay_uses_exactly_one_region() {
        for &region in N0Region::ALL {
            let choice = RelayChoice::n0(region);
            let mode = choice.to_relay_mode().unwrap();
            match mode {
                RelayMode::Custom(map) => {
                    assert_eq!(map.len(), 1, "n0 relay must contain exactly one entry");
                    let urls: Vec<RelayUrl> = map.urls();
                    let only = &urls[0];
                    assert!(
                        relay_urls_match(only.as_str(), &region.canonical_url()),
                        "{only} should match {}",
                        region.canonical_url()
                    );
                }
                other => panic!("expected RelayMode::Custom, got {other:?}"),
            }
            assert_eq!(N0Region::from_url(&region.canonical_url()), Some(region));
        }
        assert!(RelayChoice::from_parts("n0", None, None).is_err());
    }

    #[test]
    fn own_relay_needs_https() {
        assert!(validate_own_relay_url("http://relay.example.com").is_err());
        assert!(validate_own_relay_url("ftp://relay.example.com").is_err());
        assert!(validate_own_relay_url("relay.example.com").is_err());
        assert_eq!(
            validate_own_relay_url("https://relay.example.com/").unwrap(),
            "https://relay.example.com"
        );
        assert_eq!(
            validate_own_relay_url("https://Relay.Example.com:8443").unwrap(),
            "https://relay.example.com:8443"
        );
    }

    #[test]
    fn own_relay_url_refuses_userinfo_paths_queries_and_ip_literals() {
        let bad = [
            "https://user:pass@relay.example.com",
            "https://user@relay.example.com",
            "https://relay.example.com/path",
            "https://relay.example.com/?a=1",
            "https://relay.example.com/#frag",
            "https://127.0.0.1",
            "https://192.168.1.5:3340",
            "https://1.2.3.4",
            "https://[::1]",
            "https://[2001:db8::1]",
            "https://localhost",
            "https://intranet",
        ];
        for url in bad {
            assert!(
                validate_own_relay_url(url).is_err(),
                "expected own relay URL to be refused: {url}"
            );
        }
        // Over 100 bytes is refused.
        let too_long = format!("https://{}.example.com", "a".repeat(90));
        assert_eq!(
            validate_own_relay_url(&too_long),
            Err(RelayValidationError::TooLong)
        );
    }

    #[test]
    fn an_unknown_relay_kind_reads_as_off() {
        let json = serde_json::json!({
            "kind": "futureCloudService",
            "region": "use1",
            "url": "https://relay.example.com"
        });
        let parsed: RelayChoice = serde_json::from_value(json).unwrap();
        assert_eq!(parsed.kind, RelayKind::Off);
        assert_eq!(parsed.clamp(), RelayChoice::off());
    }

    #[test]
    fn strip_foreign_relays_keeps_only_allowed_relay_and_ips() {
        let peer = DeviceKey::generate().device_id().to_endpoint_id();
        let allowed: RelayUrl = N0Region::Euc1.relay_url();
        let foreign: RelayUrl = N0Region::Use1.relay_url();
        let ip = "192.168.1.5:50000".parse().unwrap();
        let addr = EndpointAddr::from_parts(
            peer,
            [
                TransportAddr::Ip(ip),
                TransportAddr::Relay(allowed.clone()),
                TransportAddr::Relay(foreign),
            ],
        );

        let filtered = strip_foreign_relays(addr.clone(), Some(&allowed));
        assert_eq!(filtered.relay_urls().count(), 1);
        assert_eq!(filtered.relay_urls().next().unwrap(), &allowed);
        assert_eq!(filtered.ip_addrs().count(), 1);

        let none_allowed = strip_foreign_relays(addr, None);
        assert_eq!(none_allowed.relay_urls().count(), 0);
        assert_eq!(none_allowed.ip_addrs().count(), 1);
    }
}
