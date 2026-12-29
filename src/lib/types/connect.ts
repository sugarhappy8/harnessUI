// Network contact log and My computers (Connect Parts 1 & 2) DTOs.

// ---- Network contact list (0.6.0 E6.4) --------------------------------------

export interface NetworkContactDto {
  atMs: number;
  reason: string;
  scheme: string;
  host: string;
  port: number;
  count: number;
}

// ---- Connect Parts 1 & 2: My computers (0.6.0 CN1.9, 0.6.5 CN2.1–CN2.2) ----

export type ConnectRelayKind = "off" | "n0" | "own";
export type ConnectRelayRegion = "use1" | "usw1" | "euc1" | "aps1";
export type ConnectRelayState = "off" | "connecting" | "ready" | "failed";
export type ConnectRelayFailure =
  | "relay_unreachable"
  | "relay_refused"
  | "relay_certificate"
  | "relay_bad_address";

export interface ConnectRelayDto {
  kind: ConnectRelayKind;
  region?: ConnectRelayRegion | null;
  url?: string | null;
  state: ConnectRelayState;
  failure?: ConnectRelayFailure | null;
}

export type ConnectRoute = "lan" | "direct" | "relay";

export interface ChatComputerMark {
  name: string;
  route: ConnectRoute;
}

export type ConnectStateKind = "off" | "ready" | "blocked";
export type ConnectBlockedReason = "localNetwork" | "publicProfile" | "firewall";
export type ConnectLinkState =
  | "off"
  | "connecting"
  | "connected"
  | "unreachable"
  | "notSharing"
  | "notAllowed"
  | "removed"
  | "newer"
  | "older";
export type ConnectPairReason =
  | "expired"
  | "wrong"
  | "used"
  | "declined"
  | "timedOut"
  | "tooManyTries"
  | "tooManyCodes"
  | "notGenuine"
  | "unreachable"
  | "newerCode"
  | "tooManyComputers"
  | "keychain"
  | "relay_needed";

export interface QrMatrixDto {
  size: number;
  cells: string;
}

export interface PairWindowDto {
  qr: QrMatrixDto;
  text: string;
  code: string;
  expiresAt: number;
}

export interface ConnectLoadedModelDto {
  name: string;
  ctx: number;
}

export interface ConnectLoadableModelDto {
  key: string;
  name: string;
  sizeGb: number;
}

export interface DeviceLinkDto {
  state: ConnectLinkState;
  route?: ConnectRoute | null;
  model?: ConnectLoadedModelDto | null;
  loading: boolean;
  busyHere: boolean;
  queue: number;
  canLoad?: ConnectLoadableModelDto[] | null;
  freeMemoryBytes?: number | null;
}

export interface DeviceDto {
  id: string;
  name: string;
  pairedAt: string;
  canUseMine: boolean;
  iUseTheirs: boolean;
  /** 0.7.0 CN4: this computer lends its spare graphics memory to that one. */
  lendMemory?: boolean;
  /** 0.7.0 CN4: big models loaded here may also use that computer's memory (home network). */
  borrowMemory?: boolean;
  relay?: string | null;
  link: DeviceLinkDto;
}

export interface UsingNowDto {
  name: string;
}

export interface ConnectStatus {
  sharing: boolean;
  name: string;
  allowRemoteLoad: boolean;
  autoStopMinutes: number;
  keepAwake: boolean;
  state: ConnectStateKind;
  blockedReason?: ConnectBlockedReason | null;
  relay: ConnectRelayDto;
  thisId?: string | null;
  localFreeMemoryBytes?: number | null;
  devices: DeviceDto[];
  window?: PairWindowDto | null;
  usingNow: UsingNowDto[];
  firstNoticeSeen?: boolean;
  relayNoticeSeen?: boolean;
}

export interface NearbyPairComputerDto {
  id: string;
  name: string;
}

export interface PairResultDto {
  ok: boolean;
  name?: string | null;
  check?: string | null;
  reason?: ConnectPairReason | null;
  relay?: string | null;
  /** Whether this result ends the question this computer is asking its user (`connect:pair-request`). */
  requestEnded?: boolean | null;
}

export interface PairRequestEvent {
  name: string;
  check: string;
}

export interface ScanFrameResult {
  text: string | null;
  newer?: boolean;
}

/** 0.7.0 CN3: what a paired computer offers (names and ids only). */
export interface ConnectVoiceEngine {
  id: string;
  name: string;
  voices: string[];
  defaultVoice: string | null;
}

export interface ConnectEngines {
  voice: ConnectVoiceEngine[];
  studio: unknown[];
}

export interface LoadOnResult {
  ok: boolean;
  reason?: string | null;
}

export interface ConnectOptionsPatch {
  allowRemoteLoad?: boolean;
  autoStopMinutes?: number;
  keepAwake?: boolean;
}

export interface ConnectRelayArgs {
  kind: ConnectRelayKind;
  region?: ConnectRelayRegion;
  url?: string;
}

