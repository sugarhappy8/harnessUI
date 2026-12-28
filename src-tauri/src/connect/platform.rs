//! Platform-specific network state checks for Connect Part 1 (CN1.14):
//! - macOS: Local Network `EHOSTUNREACH` -> `blockedReason: "localNetwork"` + Privacy pane URL.
//! - Windows: Public network profile detection via COM `INetworkListManager` (no child processes)
//!   and 2-minute firewall hint when no paired computer has reached this host.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use connect::link::LinkError;

use super::dto::{ConnectBlockedReasonDto, ConnectStateKindDto};

/// System Settings → Privacy & Security → Local Network on macOS.
#[cfg(test)]
pub const MACOS_LOCAL_NETWORK_URL: &str =
    "x-apple.systempreferences:com.apple.preference.security?Privacy_LocalNetwork";

/// How long sharing waits with paired computers unable to reach a Windows host before hinting
/// about Windows Firewall (2 minutes).
pub const WINDOWS_FIREWALL_HINT_AFTER: Duration = Duration::from_secs(120);

/// Tracks platform-level blocking reasons (macOS Local Network denied, Windows Public profile,
/// or Windows Firewall hint).
#[derive(Debug, Default)]
pub struct PlatformHealth {
    inner: Mutex<HealthInner>,
}

#[derive(Debug, Default)]
struct HealthInner {
    local_network_denied: bool,
    public_profile: bool,
    firewall_hint: bool,
    sharing_started_at: Option<Instant>,
    ever_reached_since_share: bool,
}

impl PlatformHealth {
    pub fn new() -> Self {
        Self::default()
    }

    /// Called when sharing is switched on or off.
    pub fn on_sharing_changed(&self, sharing: bool, now: Instant) {
        let public = sharing && on_public_network();
        self.on_sharing_changed_with_profile(sharing, now, public);
    }

    /// Updates sharing state with an explicit `public_profile` probe result.
    pub fn on_sharing_changed_with_profile(
        &self,
        sharing: bool,
        now: Instant,
        public_profile: bool,
    ) {
        let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if sharing {
            g.sharing_started_at = Some(now);
            g.ever_reached_since_share = false;
            g.firewall_hint = false;
            g.public_profile = public_profile;
        } else {
            g.sharing_started_at = None;
            g.ever_reached_since_share = false;
            g.firewall_hint = false;
            g.public_profile = false;
        }
    }

    /// Refreshes the active Windows network profile check (no-op on non-Windows).
    pub fn refresh_profile(&self) {
        self.refresh_profile_with(on_public_network());
    }

    /// Updates the cached Windows network profile state from an explicit probe result.
    pub fn refresh_profile_with(&self, public_profile: bool) {
        let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        g.public_profile = public_profile;
    }

    /// Records an incoming or outgoing local network failure; `LinkError::LocalNetworkDenied`
    /// (`EHOSTUNREACH` / errno 65 on macOS) transitions state to `blocked` with `localNetwork`.
    pub fn record_link_error(&self, err: &LinkError) {
        if matches!(err, LinkError::LocalNetworkDenied) {
            let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            g.local_network_denied = true;
        }
    }

    /// Clears `localNetwork`, `publicProfile`, and `firewall` blocks once any peer reaches or
    /// answers us.
    pub fn record_peer_reached(&self) {
        let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        g.local_network_denied = false;
        g.ever_reached_since_share = true;
        g.firewall_hint = false;
        g.public_profile = false;
    }

    /// Evaluates the Windows 2-minute firewall hint when sharing is on and at least one peer has
    /// `canUseMine = true` but none has reached us yet.
    pub fn check_firewall_hint(&self, is_windows: bool, has_allowed_peers: bool, now: Instant) {
        let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if !is_windows || !has_allowed_peers || g.ever_reached_since_share {
            g.firewall_hint = false;
            return;
        }
        if let Some(started) = g.sharing_started_at
            && now.saturating_duration_since(started) >= WINDOWS_FIREWALL_HINT_AFTER
        {
            g.firewall_hint = true;
        }
    }

    /// Computes `(state, blocked_reason)` for `ConnectStatusDto`.
    pub fn status(&self, sharing: bool) -> (ConnectStateKindDto, Option<ConnectBlockedReasonDto>) {
        let g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if g.local_network_denied {
            return (
                ConnectStateKindDto::Blocked,
                Some(ConnectBlockedReasonDto::LocalNetwork),
            );
        }
        if !sharing {
            return (ConnectStateKindDto::Off, None);
        }
        // Once a peer has reached us during this sharing session (e.g. the user allowed Public
        // networks in Windows Firewall), do not keep warning that the profile is Public.
        if g.public_profile && !g.ever_reached_since_share {
            return (
                ConnectStateKindDto::Blocked,
                Some(ConnectBlockedReasonDto::PublicProfile),
            );
        }
        if g.firewall_hint {
            return (
                ConnectStateKindDto::Blocked,
                Some(ConnectBlockedReasonDto::Firewall),
            );
        }
        (ConnectStateKindDto::Ready, None)
    }
}

/// [`is_windows_public_network`] in the app. Tests get `false`, whatever network the computer
/// they run on is in, and pass the answer they need to the `_with` methods.
pub fn on_public_network() -> bool {
    !cfg!(test) && is_windows_public_network()
}

/// Checks whether every connected network on Windows has the `Public` category using COM
/// `INetworkListManager` (no child processes). Returns `false` on macOS/Linux or if COM cannot
/// be queried.
#[cfg(windows)]
#[allow(unsafe_code)]
pub fn is_windows_public_network() -> bool {
    use windows::Win32::Networking::NetworkListManager::{
        INetwork, INetworkListManager, NLM_ENUM_NETWORK_CONNECTED,
        NLM_NETWORK_CATEGORY_DOMAIN_AUTHENTICATED, NLM_NETWORK_CATEGORY_PRIVATE,
        NLM_NETWORK_CATEGORY_PUBLIC, NetworkListManager,
    };
    use windows::Win32::System::Com::{
        CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
    };

    unsafe {
        let hr = CoInitializeEx(None, COINIT_MULTITHREADED);
        let should_uninit = hr.is_ok();
        let result = (|| -> windows::core::Result<bool> {
            let mgr: INetworkListManager = CoCreateInstance(&NetworkListManager, None, CLSCTX_ALL)?;
            let enums = mgr.GetNetworks(NLM_ENUM_NETWORK_CONNECTED)?;
            let mut saw_any = false;
            let mut all_public = true;
            loop {
                let mut batch: [Option<INetwork>; 1] = [None];
                let mut fetched = 0u32;
                if enums.Next(&mut batch, Some(&mut fetched)).is_err() || fetched == 0 {
                    break;
                }
                if let Some(net) = batch[0].take() {
                    // Ignore disconnected or non-routable virtual adapters (e.g. WSL/Hyper-V/VPN).
                    if let Ok(conn) = net.GetConnectivity()
                        && conn.0 == 0
                    {
                        continue;
                    }
                    let Ok(category) = net.GetCategory() else {
                        continue;
                    };
                    saw_any = true;
                    if category == NLM_NETWORK_CATEGORY_PRIVATE
                        || category == NLM_NETWORK_CATEGORY_DOMAIN_AUTHENTICATED
                    {
                        all_public = false;
                    } else if category != NLM_NETWORK_CATEGORY_PUBLIC {
                        all_public = false;
                    }
                }
            }
            Ok(saw_any && all_public)
        })();
        if should_uninit {
            CoUninitialize();
        }
        result.unwrap_or(false)
    }
}

#[cfg(not(windows))]
pub fn is_windows_public_network() -> bool {
    false
}

/// Collects local non-loopback private/CGNAT/link-local/ULA socket addresses bound on `port`
/// suitable for LAN QR payloads and mDNS announcements (pure std/UDP routing probe without
/// sending packets on the wire or spawning child processes).
pub fn local_lan_addrs(port: u16) -> Vec<std::net::SocketAddr> {
    let mut out = Vec::new();
    // UDP connect() does not transmit a packet; it asks the kernel routing table which local
    // interface IP would reach a RFC 1918 / RFC 6598 / ULA target.
    for probe in ["10.255.255.254:9", "192.168.255.254:9", "172.16.255.254:9"] {
        if let Ok(sock) = std::net::UdpSocket::bind("0.0.0.0:0")
            && sock.connect(probe).is_ok()
            && let Ok(local) = sock.local_addr()
        {
            let addr = std::net::SocketAddr::new(local.ip(), port);
            if connect::route::is_lan_advertisable(addr.ip())
                && !addr.ip().is_loopback()
                && !out.contains(&addr)
            {
                out.push(addr);
            }
        }
    }
    if let Ok(sock) = std::net::UdpSocket::bind("[::]:0")
        && sock.connect("[fd00::1]:9").is_ok()
        && let Ok(local) = sock.local_addr()
    {
        let addr = std::net::SocketAddr::new(local.ip(), port);
        if connect::route::is_lan_advertisable(addr.ip())
            && !addr.ip().is_loopback()
            && !out.contains(&addr)
        {
            out.push(addr);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_local_send_denied_sets_the_blocked_state() {
        let health = PlatformHealth::new();
        let now = Instant::now();
        health.on_sharing_changed_with_profile(true, now, false);
        assert_eq!(health.status(true), (ConnectStateKindDto::Ready, None));

        // Injecting EHOSTUNREACH / LocalNetworkDenied marks the state blocked with localNetwork.
        health.record_link_error(&LinkError::LocalNetworkDenied);
        assert_eq!(
            health.status(true),
            (
                ConnectStateKindDto::Blocked,
                Some(ConnectBlockedReasonDto::LocalNetwork)
            )
        );
        // Even while sharing is off (e.g. guest tried to dial), localNetwork stays surfaced until
        // a local send succeeds.
        assert_eq!(
            health.status(false),
            (
                ConnectStateKindDto::Blocked,
                Some(ConnectBlockedReasonDto::LocalNetwork)
            )
        );

        health.record_peer_reached();
        assert_eq!(health.status(true), (ConnectStateKindDto::Ready, None));
    }

    #[test]
    fn windows_public_profile_blocks_sharing() {
        let health = PlatformHealth::new();
        let now = Instant::now();
        health.on_sharing_changed_with_profile(true, now, true);
        assert_eq!(
            health.status(true),
            (
                ConnectStateKindDto::Blocked,
                Some(ConnectBlockedReasonDto::PublicProfile)
            )
        );

        health.on_sharing_changed_with_profile(false, now, false);
        assert_eq!(health.status(false), (ConnectStateKindDto::Off, None));
    }

    #[test]
    fn windows_firewall_hint_activates_after_two_minutes_without_peer_contact() {
        let health = PlatformHealth::new();
        let t0 = Instant::now();
        health.on_sharing_changed_with_profile(true, t0, false);
        health.check_firewall_hint(true, true, t0 + Duration::from_secs(119));
        assert_eq!(health.status(true), (ConnectStateKindDto::Ready, None));

        health.check_firewall_hint(true, true, t0 + Duration::from_secs(120));
        assert_eq!(
            health.status(true),
            (
                ConnectStateKindDto::Blocked,
                Some(ConnectBlockedReasonDto::Firewall)
            )
        );

        health.record_peer_reached();
        assert_eq!(health.status(true), (ConnectStateKindDto::Ready, None));
    }

    #[test]
    fn public_profile_clears_after_peer_reaches_host() {
        let health = PlatformHealth::new();
        let t0 = Instant::now();
        health.on_sharing_changed_with_profile(true, t0, true);
        assert_eq!(
            health.status(true),
            (
                ConnectStateKindDto::Blocked,
                Some(ConnectBlockedReasonDto::PublicProfile)
            )
        );

        health.record_peer_reached();
        assert_eq!(health.status(true), (ConnectStateKindDto::Ready, None));

        // Even if Windows still reports Public after the user allowed it in Firewall,
        // keep showing Ready because a peer already reached us during this sharing session.
        health.refresh_profile_with(true);
        assert_eq!(health.status(true), (ConnectStateKindDto::Ready, None));
    }

    #[test]
    fn public_profile_clears_when_network_becomes_private() {
        let health = PlatformHealth::new();
        let t0 = Instant::now();
        health.on_sharing_changed_with_profile(true, t0, true);
        assert_eq!(
            health.status(true),
            (
                ConnectStateKindDto::Blocked,
                Some(ConnectBlockedReasonDto::PublicProfile)
            )
        );

        health.refresh_profile_with(false);
        assert_eq!(health.status(true), (ConnectStateKindDto::Ready, None));
    }
}
