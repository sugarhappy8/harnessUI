import type { ConnectRelayArgs, ConnectRelayDto, ConnectRelayRegion } from "../../lib/types";

export const RELAY_URL_MAX = 100;

export const N0_REGION_HOSTS: Record<ConnectRelayRegion, string> = {
  use1: "use1-1.relay.n0.iroh.link",
  usw1: "usw1-1.relay.n0.iroh.link",
  euc1: "euc1-1.relay.n0.iroh.link",
  aps1: "aps1-1.relay.n0.iroh.link",
};

const IPV4_RE = /^\d{1,3}(\.\d{1,3}){3}$/;

/**
 * Client-side mirror of `crates/connect/src/relay.rs::validate_own_relay_url` (CN2.1):
 * - starts with `https://`
 * - at most 100 bytes
 * - DNS hostname only (no IPv4/IPv6 literal, no `localhost`, must contain a dot)
 * - no username/password, no path other than `/` or empty, no query, no fragment
 * - optional explicit port allowed
 */
export function validateOwnRelayUrl(raw: string): string | null {
  const trimmed = raw.trim();
  if (!trimmed || new TextEncoder().encode(trimmed).length > RELAY_URL_MAX) {
    return null;
  }
  if (!trimmed.startsWith("https://")) {
    return null;
  }
  let parsed: URL;
  try {
    parsed = new URL(trimmed);
  } catch {
    return null;
  }
  if (parsed.protocol !== "https:") return null;
  if (parsed.username || parsed.password) return null;
  if (parsed.search || parsed.hash) return null;
  if (parsed.pathname !== "" && parsed.pathname !== "/") return null;
  const host = parsed.hostname.replace(/\.+$/, "").toLowerCase();
  if (!host || host === "localhost" || !host.includes(".")) return null;
  if (host.startsWith("[") || host.includes(":") || IPV4_RE.test(host)) return null;
  const canonical = parsed.port ? `https://${host}:${parsed.port}` : `https://${host}`;
  if (new TextEncoder().encode(canonical).length > RELAY_URL_MAX) return null;
  return canonical;
}

export function n0RegionFromUrl(raw: string): ConnectRelayRegion | null {
  let parsed: URL;
  try {
    parsed = new URL(raw.trim());
  } catch {
    return null;
  }
  if (parsed.protocol !== "https:" || parsed.port) return null;
  const host = parsed.hostname.replace(/\.+$/, "").toLowerCase();
  for (const [region, expected] of Object.entries(N0_REGION_HOSTS) as [
    ConnectRelayRegion,
    string,
  ][]) {
    if (host === expected) return region;
  }
  return null;
}

export function relayArgsFromUrl(raw: string): ConnectRelayArgs | null {
  const region = n0RegionFromUrl(raw);
  if (region) {
    return { kind: "n0", region };
  }
  const clean = validateOwnRelayUrl(raw);
  if (!clean) return null;
  return { kind: "own", url: clean };
}

export function currentRelayUrl(relay: ConnectRelayDto | null | undefined): string | null {
  if (!relay || relay.kind === "off") return null;
  if (relay.kind === "n0") {
    return relay.region ? `https://${N0_REGION_HOSTS[relay.region]}` : null;
  }
  return relay.url ?? null;
}

export function relayUrlsMatch(a: string | null | undefined, b: string | null | undefined): boolean {
  if (!a || !b) return false;
  try {
    const ua = new URL(a.trim());
    const ub = new URL(b.trim());
    if (ua.protocol !== "https:" || ub.protocol !== "https:") return false;
    const ha = ua.hostname.replace(/\.+$/, "").toLowerCase();
    const hb = ub.hostname.replace(/\.+$/, "").toLowerCase();
    return ha === hb && ua.port === ub.port;
  } catch {
    return false;
  }
}

/** Middle-cut format for 720×480 narrow screens (first 8 + last 8 characters). */
export function formatShortDeviceId(id: string): string {
  if (id.length <= 20) return id;
  return `${id.slice(0, 8)}…${id.slice(-8)}`;
}
