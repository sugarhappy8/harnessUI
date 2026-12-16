//! IPC DTOs for Connect Part 1, matching `src/components/connect/contract.json` and
//! `src/lib/types.ts` (CN1.9).

use connect::link::{LinkSnapshot, LinkStateKind};
use connect::pairing::PairRefusal;
use connect::qr::QrMatrix;
use connect::route::Route;
use serde::{Deserialize, Serialize};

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
}

impl From<PairRefusal> for ConnectPairReasonDto {
    fn from(value: PairRefusal) -> Self {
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
        }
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
    pub devices: Vec<DeviceDto>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub window: Option<PairWindowDto>,
    pub using_now: Vec<UsingNowDto>,
    pub first_notice_seen: bool,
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
