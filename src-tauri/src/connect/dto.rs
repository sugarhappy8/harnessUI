//! IPC DTOs for Connect Parts 1 & 2, matching `src/components/connect/contract.json` and
//! `src/lib/types.ts` (CN1.9, CN2.1, CN2.2).

use connect::link::{LinkSnapshot, LinkStateKind};
use connect::pairing::PairRefusal;
use connect::qr::QrMatrix;
use connect::relay::{
    N0Region, RelayChoice, RelayFailure, RelayKind, RelayRuntimeState, RelayStateSnapshot,
};
use connect::route::Route;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ConnectRelayKindDto {
    Off,
    N0,
    Own,
}

impl From<RelayKind> for ConnectRelayKindDto {
    fn from(value: RelayKind) -> Self {
        match value {
            RelayKind::Off => Self::Off,
            RelayKind::N0 => Self::N0,
            RelayKind::Own => Self::Own,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ConnectRelayRegionDto {
    Use1,
    Usw1,
    Euc1,
    Aps1,
}

impl From<N0Region> for ConnectRelayRegionDto {
    fn from(value: N0Region) -> Self {
        match value {
            N0Region::Use1 => Self::Use1,
            N0Region::Usw1 => Self::Usw1,
            N0Region::Euc1 => Self::Euc1,
            N0Region::Aps1 => Self::Aps1,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ConnectRelayStateDto {
    Off,
    Connecting,
    Ready,
    Failed,
}

impl From<RelayRuntimeState> for ConnectRelayStateDto {
    fn from(value: RelayRuntimeState) -> Self {
        match value {
            RelayRuntimeState::Off => Self::Off,
            RelayRuntimeState::Connecting => Self::Connecting,
            RelayRuntimeState::Ready => Self::Ready,
            RelayRuntimeState::Failed => Self::Failed,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[allow(clippy::enum_variant_names)] // variant names define snake_case wire contract
pub enum ConnectRelayFailureDto {
    RelayUnreachable,
    RelayRefused,
    RelayCertificate,
    RelayBadAddress,
}

impl From<RelayFailure> for ConnectRelayFailureDto {
    fn from(value: RelayFailure) -> Self {
        match value {
            RelayFailure::RelayUnreachable => Self::RelayUnreachable,
            RelayFailure::RelayRefused => Self::RelayRefused,
            RelayFailure::RelayCertificate => Self::RelayCertificate,
            RelayFailure::RelayBadAddress => Self::RelayBadAddress,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectRelayDto {
    pub kind: ConnectRelayKindDto,
    pub region: Option<ConnectRelayRegionDto>,
    pub url: Option<String>,
    pub state: ConnectRelayStateDto,
    pub failure: Option<ConnectRelayFailureDto>,
}

impl ConnectRelayDto {
    #[must_use]
    pub fn from_choice_and_snapshot(choice: &RelayChoice, snap: RelayStateSnapshot) -> Self {
        Self {
            kind: choice.kind.into(),
            region: choice.region.map(Into::into),
            url: choice.url.clone(),
            state: snap.state.into(),
            failure: snap.failure.map(Into::into),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ConnectRouteDto {
    Lan,
    Direct,
    Relay,
}

impl From<Route> for ConnectRouteDto {
    fn from(value: Route) -> Self {
        match value {
            Route::Lan => Self::Lan,
            Route::Direct => Self::Direct,
            Route::Relay => Self::Relay,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ConnectStateKindDto {
    Off,
    Ready,
    Blocked,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ConnectBlockedReasonDto {
    LocalNetwork,
    PublicProfile,
    Firewall,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ConnectLinkStateDto {
    Off,
    Connecting,
    Connected,
    Unreachable,
    NotSharing,
    NotAllowed,
    Removed,
    Newer,
    Older,
}

impl From<LinkStateKind> for ConnectLinkStateDto {
    fn from(value: LinkStateKind) -> Self {
        match value {
            LinkStateKind::Off => Self::Off,
            LinkStateKind::Connecting => Self::Connecting,
            LinkStateKind::Connected => Self::Connected,
            LinkStateKind::Unreachable => Self::Unreachable,
            LinkStateKind::NotSharing => Self::NotSharing,
            LinkStateKind::NotAllowed => Self::NotAllowed,
            LinkStateKind::Removed => Self::Removed,
            LinkStateKind::Newer => Self::Newer,
            LinkStateKind::Older => Self::Older,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ConnectPairReasonDto {
    Expired,
    Wrong,
    Used,
    Declined,
    TimedOut,
    TooManyTries,
    TooManyCodes,
    NotGenuine,
    Unreachable,
    NewerCode,
    TooManyComputers,
    Keychain,
    #[serde(rename = "relay_needed")]
    RelayNeeded,
}

impl From<&PairRefusal> for ConnectPairReasonDto {
    fn from(value: &PairRefusal) -> Self {
        match value {
            PairRefusal::Expired => Self::Expired,
            PairRefusal::Wrong => Self::Wrong,
            PairRefusal::Used => Self::Used,
            PairRefusal::Declined => Self::Declined,
            PairRefusal::TimedOut => Self::TimedOut,
            PairRefusal::TooManyTries => Self::TooManyTries,
            PairRefusal::TooManyWindows => Self::TooManyCodes,
            PairRefusal::NotGenuine => Self::NotGenuine,
            PairRefusal::Unreachable => Self::Unreachable,
            PairRefusal::NewerCode => Self::NewerCode,
            PairRefusal::RelayNeeded(_) => Self::RelayNeeded,
        }
    }
}

impl From<PairRefusal> for ConnectPairReasonDto {
    fn from(value: PairRefusal) -> Self {
        Self::from(&value)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QrMatrixDto {
    pub size: u16,
    pub cells: String,
}

impl From<QrMatrix> for QrMatrixDto {
    fn from(value: QrMatrix) -> Self {
        Self {
            size: value.size,
            cells: value.cells,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PairWindowDto {
    pub qr: QrMatrixDto,
    pub text: String,
    pub code: String,
    pub expires_at: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectLoadedModelDto {
    pub name: String,
    pub ctx: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectLoadableModelDto {
    pub key: String,
    pub name: String,
    pub size_gb: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceLinkDto {
    pub state: ConnectLinkStateDto,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub route: Option<ConnectRouteDto>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<ConnectLoadedModelDto>,
    pub loading: bool,
    pub busy_here: bool,
    pub queue: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub can_load: Option<Vec<ConnectLoadableModelDto>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub free_memory_bytes: Option<u64>,
}

impl Default for DeviceLinkDto {
    fn default() -> Self {
        Self {
            state: ConnectLinkStateDto::Off,
            route: None,
            model: None,
            loading: false,
            busy_here: false,
            queue: 0,
            can_load: None,
            free_memory_bytes: None,
        }
    }
}

impl From<&LinkSnapshot> for DeviceLinkDto {
    fn from(snap: &LinkSnapshot) -> Self {
        Self {
            state: snap.state.into(),
            route: snap.route.map(Into::into),
            model: snap.status.model.as_ref().map(|m| ConnectLoadedModelDto {
                name: m.name.clone(),
                ctx: m.ctx,
            }),
            loading: snap.status.loading,
            busy_here: snap.status.busy_here,
            queue: snap.status.queue,
            can_load: snap.status.can_load.as_ref().map(|items| {
                items
                    .iter()
                    .map(|c| ConnectLoadableModelDto {
                        key: c.key.clone(),
                        name: c.name.clone(),
                        size_gb: c.size_gb,
                    })
                    .collect()
            }),
            free_memory_bytes: snap.status.free_memory_bytes,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceDto {
    pub id: String,
    pub name: String,
    pub paired_at: String,
    pub can_use_mine: bool,
    pub i_use_theirs: bool,
    #[serde(default)]
    pub lend_memory: bool,
    #[serde(default)]
    pub borrow_memory: bool,
    pub relay: Option<String>,
    pub link: DeviceLinkDto,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UsingNowDto {
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectStatusDto {
    pub sharing: bool,
    pub name: String,
    pub allow_remote_load: bool,
    pub auto_stop_minutes: u32,
    pub keep_awake: bool,
    pub state: ConnectStateKindDto,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub blocked_reason: Option<ConnectBlockedReasonDto>,
    pub relay: ConnectRelayDto,
    pub this_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub local_free_memory_bytes: Option<u64>,
    pub devices: Vec<DeviceDto>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub window: Option<PairWindowDto>,
    pub using_now: Vec<UsingNowDto>,
    pub first_notice_seen: bool,
    pub relay_notice_seen: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NearbyPairComputerDto {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PairResultDto {
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub check: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<ConnectPairReasonDto>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub relay: Option<String>,
    /// Whether an emitted result ends the question on this computer's screen
    /// ([`EVENT_PAIR_REQUEST`]); `None` for one that is only returned.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub request_ended: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PairRequestEventDto {
    pub name: String,
    pub check: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanFrameResultDto {
    pub text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub newer: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LoadOnResultDto {
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectOptionsPatch {
    pub allow_remote_load: Option<bool>,
    pub auto_stop_minutes: Option<u32>,
    pub keep_awake: Option<bool>,
}

/// Event names emitted to the main window.
pub const EVENT_STATUS: &str = "connect:status";
pub const EVENT_PAIR_REQUEST: &str = "connect:pair-request";
pub const EVENT_PAIR_RESULT: &str = "connect:pair-result";
