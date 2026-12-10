# Connect, part 1: pair two computers on the same WiFi and chat with the other computer's model

Release 0.5.0, added plan. Items: **CONNECT P1** (build-kit/sections/CONNECT.md, section 8.1,
sub-tasks CN1.0 to CN1.20), **C4** (build-kit/sections/C1-big-features.md, which only points to
CONNECT) and **CN1.17's CI step** (the workflow draft that F5 lists). Planned on 2026-12-10 by the
T4 planner against claude/0.5.0 at 18d896e. Nothing was built, run or committed while planning.

These notes are the builders' design. The kit section is background reading; where the two
differ, these notes win (section 9 lists every difference and why), and CN1.0's page
(docs/dev/0.5.0/cn1.0-design.md) wins over both for exact crate versions and library names.
The task entries are in .cache/added/connect-p1.json; section 10 has the same table.

build-kit/ is excluded from git, so it is missing from every lane worktree. Wherever a task must
read the kit, its scope gives the absolute path, ~/projects/harnessUI/build-kit/sections/CONNECT.md,
with line numbers. That matters most for CN1.15, the T1 task that copies the kit's words block
(lines 816 to 918) word for word: if the file can't be read, it stops and asks.

## 0. Status

- Connect bends one app rule on purpose: while sharing is on, the app listens on the home
  network, and a chat's messages leave the computer, encrypted, for the owner's own other
  computer. That is **OD-11a**. Its safe default is "not built", so every task here waits for
  the owner's yes.
- Honest size: **61.5 helper-hours** on the longest chain of dependent tasks, **73.8 h** with the
  1.2 factor. That is over the owner's 24-hour limit for one item, so **CONNECT P1 is skipped in
  0.5.0** even with a yes on OD-11a, unless the owner lifts the limit for it. It is planned in
  full so it can start the day both answers are yes.
- C4 has no work of its own (section 11). CN1.17's CI step waits with CONNECT P1 (section 12).

Where this meets the release design:

- [design.md, 0. How to read this](../design.md#0-how-to-read-this): tiers, agents and the review
  rule apply unchanged; every Connect task gets its T2 review, and the T4 ones carry a T4 read.
- [design.md, Owner decisions](../design.md#owner-decisions): OD-11a to OD-11j join the release's
  open decisions (section 4 here).
- [design.md, Other risks](../design.md#other-risks): the rule that no builder runs the dev app
  against the installed app's data folder on this Mac also keeps Connect's real-app checks with
  the owner (section 7).
- [design.md, Honest limits](../design.md#honest-limits): Windows behaviour and anything that
  needs two real computers are the owner's to try (section 8).
- [design.md, A3](../design.md#a3-a-reply-broken-half-way-keep-it-with-continue): the kept,
  cut-off reply with Continue, which Connect's "switched model" and "stopped sharing" words build
  on (CN1.8c).
- [design.md, E6.6](../design.md#e66-architecturemd-136-claims-one-network-module): ARCHITECTURE
  13.6 is corrected first; CN1.16b adds the Connect row after that.
- [design.md, Owner support (section F)](../design.md#owner-support-section-f): F4's fixed Mac
  certificate makes the Local Network and camera grants survive updates; F5 says workflow files
  are the owner's, which is why CN1.17's CI step is a separate draft PR.
- [plan.md, Global constraints](../plan.md#global-constraints): one release branch, tests first,
  words in src/lib/words.ts, a command in every place, the checks, screenshots never committed.

## 1. What the user gets

- **Pair once.** On the computer that shares (say the Windows PC with the big graphics card) the
  user opens Settings → My computers → *Pair with another computer → Show a code*. A QR picture
  and six numbers appear for five minutes. On the other computer (the MacBook) the user scans the
  picture with the camera or picks the PC from a short list and types the six numbers. Both
  screens then show the same four-digit check code, and the PC's user presses *Pair*. Both
  computers must be on the same network for this.
- **Chat with the other computer's model.** On the MacBook, the model menu gains a group,
  "My computers", with the model loaded on the PC right now ("Qwen3 32B — on Gaming PC"). Picking
  it works like any endpoint: the answer streams in at the PC's speed. A chip in the chat header
  names the computer and how it is reached.
- **Everything else stays where it is.** The chat is saved only on the MacBook. Tools (files,
  terminal, browser, computer use) run on the MacBook, on its files, and still ask for approval
  as the chat's mode says. Talk keeps listening and speaking on the MacBook; only the words of the
  conversation go to the PC and back. The PC holds the messages in memory while it answers and
  never saves them.
- **On the sharing computer.** A switch, off by default: *Let my other computers use this
  computer's models*. Sharing can stop by itself after a day without use (or an hour, or never).
  An option keeps the computer awake while sharing is on. Each paired computer has two switches
  (*Can use this computer*, *Use its models from here*) and *Remove*. While another computer is
  using it, a slim bar says so with a *Stop* button, the status corner says "Used by MacBook Air",
  and the busy question names "one of your other computers" before a model change would cut its
  answer. Every connection and every request is in the audit log on both computers, never with
  message text.
- **Both ways.** Any harnessUI can share and any can use; each computer is a host to the ones it
  allows and a guest of the ones it uses.
- **Optional (OD-11d, off by default):** the sharing computer may let paired computers ask it to
  load another of its installed chat models.
- **Not part of this item:** use away from home through a relay, Studio pictures, reading aloud
  and speech to text over the link, the same chat list on both computers, and waking a sleeping
  computer. Those are CONNECT phases 2 to 4 (the other Connect plan, .cache/added/connect-later.json)
  and OD-11h; this item does not build them.

**Known limits.** CN1.16a adds these to the existing *Known limits* list of the unreleased 0.5.0
section in CHANGELOG.md (CHANGELOG.md:13). They are bold-lead bullets like the one already there,
and these are the exact leads its docs test looks for:

1. **Same network only.** This build has no relay (OD-11b).
2. **One reply at a time on the sharing computer.** Its llama-server runs one slot (`-np 1`,
   crates/runtime/src/llama/launch.rs:466). When both computers chat at once, one waits. Switching
   between the two conversations also makes each turn start slower, because the prompt is read
   again.
3. **Thinking follows the sharing computer's setting.** The share proxy rebuilds every request and
   drops `chat_template_kwargs` (`rebuild_request`, src-tauri/src/share/proxy.rs:429; test at
   :2364), so the chatting computer's thinking switch never reaches the other model.
4. **macOS may ask again.** While the Mac build is ad-hoc signed, macOS may ask again for Local
   Network and the camera after an update, or act as if access was denied until harnessUI
   restarts (OD-11j).
5. **A Windows network marked Public hides the computer.** Set the network to Private, or allow
   Public in the firewall question.
6. **A sleeping computer can't be woken from the other one.** Wake it by hand (OD-11h).
7. **Only chat travels.** Studio, reading aloud and speech to text still run on the computer the
   user is sitting at.
8. **Not tried on two real computers yet.** It was built and tested on one computer, with two
   copies of Connect talking over loopback: two instances in one test process, and two processes
   of a small test program. The no-network CI job (CN1.17-ci) has not run yet, nobody has tried
   two real computers, and H-1 to H-10 are the owner's checks. Before release, this bullet is
   rewritten to say what H-1 to H-10 and the CI job actually showed.

## 2. How it keeps the app rules

| Rule | How Connect keeps it |
|---|---|
| Works offline | Only the local network is used. No internet service is contacted: no relay, no address publishing, no router port opening (iroh's Minimal preset, relays disabled, the portmapper feature not compiled). With no network at all the app works as before and paired computers show "can't be reached". |
| No account | The two computers trust each other's public keys, saved at pairing. There is nothing to sign in to (OD-11c's safe default). |
| No telemetry | Nothing is reported anywhere. The home-network announcements carry names that are a keyed hash which changes every 10 minutes, so a stranger on the network learns neither who is there nor which laptop came back. iroh's metrics feature stays off. |
| Data stays on the computer | The rule Connect bends, which is why OD-11a exists. Only the messages of the chat in use travel, encrypted end to end, to the owner's own paired computer, which keeps them in memory while answering and never writes them down: the share proxy's audit rows hold no text, and llama-server's prompt cache is memory only (section 13 asks the saved-working-memory tasks, D3.3 and D3.4, to keep paired requests off the disk). Files, tools, keys, chats, settings and the audit log never travel. |
| Secrets in the keychain | The device key, the pair keys and the tunnel keys live only in the OS keychain (store::SecretStore). In memory they are wrapped in `Zeroizing`. They never appear in logs, audit rows or diagnostics; a test captures the logs and audit rows of a whole pairing and chat and searches them for every secret. |
| Recordings thrown away | The camera is used only while the scan tab is open, for at most five minutes. Frames become grey bytes, are decoded in memory and dropped; nothing is recorded or saved. The camera stops when the dialog closes, the tab changes or the component unmounts (a test checks all three). Talk's audio never leaves the computer it was spoken to. |

## 3. How it works

### 3.1 The pieces

```
 guest (you chat here)                                host (lends its graphics card)
 chat, Talk, agent loop (unchanged)                   llama-server on 127.0.0.1 (unchanged)
   | provider kind "computer"                           ^ the proxy's private key
   v http://127.0.0.1:<tunnel port>/v1                share proxy, peer path: same rules as for
 connect::tunnel (loopback only, needs its key)         other apps, minus the key, plus limits
   | one HTTP/1.1 request per QUIC stream               ^ hyper http1 over a QUIC stream
   v                                                    |
 crates/connect endpoint  ===== QUIC, keys pinned ====> crates/connect endpoint + gatekeeper
   control stream: status, load requests               (only paired, allowed device ids)
   private home-network lookup                         private home-network announcement
```

- **crates/connect (new crate, no Tauri in it).** identity.rs (device key; `DeviceId` as 64 hex for
  storage and as base32 for the pairing announcement), payload.rs
  (the QR text), code.rs (six digits), sas.rs (check code), qr.rs (QR cells to draw, and reading a
  QR from grey pixels), pake.rs (SPAKE2 and confirmation), protocol.rs (framing and every
  message), pairing.rs (the host's window and both pairing flows), endpoint.rs (the iroh builder,
  the gatekeeper, the router), discovery.rs (blinded announcements and lookup, the pairing
  announcement), link.rs (dialling, control stream, reconnecting, HTTP streams), route.rs,
  limits.rs (every number), lib.rs (`Connect`, public types), tests/loopback.rs,
  tests/failures.rs, examples/peer.rs.
- **src-tauri/src/connect/ (new module).** mod.rs (`ConnectState`, start and stop, saving and
  removing), settings.rs (the stored types and the pending plan), words.rs (Rust copies of the few
  sentences the backend writes, tested against src/lib/words.ts), bridge.rs (host: streams to the
  proxy, status, remote load), tunnel.rs (guest: the loopback server and the link per paired
  computer), provider.rs (the "computer" provider row), audit.rs (session rows), platform.rs
  (Local Network, network profile, firewall), awake.rs (keep-awake), scan.rs (camera frames),
  dto.rs, commands.rs, contract_tests.rs, secrets_tests.rs.
- **Dependencies.** Every new crate (and the src-tauri additions: the `connect` path dependency,
  `keepawake`, `gethostname` as a direct dependency, hyper's `client` feature, two `windows`
  features) arrives in CN1.1, with one `cargo deny check` and one notices run, so no task after it
  edits a Cargo file.
- **src-tauri/src/share/ changes.** The proxy gets a second entry for paired computers that skips
  only the key check (section 3.6).
- **Frontend.** src/store/connect.ts; src/components/settings/MyComputers.tsx;
  src/components/connect/PairDialog.tsx, QrPicture.tsx, ScanCamera.tsx, ComputerChip.tsx,
  UsingBar.tsx, contract.json, api.wire.test.ts; a group in ModelPicker.tsx; a line in RuntimeIndicator.tsx;
  `BUSY_QUESTIONS.pairedComputer`; read-only rows in settings/Endpoints.tsx; one pointer line in
  settings/OtherApps.tsx.

### 3.2 What is stored, and where (no schema step)

| What | Where | Name |
|---|---|---|
| This computer's device key (ed25519 secret, 32 bytes, base64 text of 44 characters) | keychain | `connect.device-key` |
| One pair key per paired computer (32 bytes), used only to make the blinded names | keychain | `connect.pair:<64-hex device id>` |
| One tunnel key per computer this one uses (32 random bytes, base64url) | keychain, as that provider's API key | `provider-api-key:<provider id>` (providers.rs:29) |
| `connectSettings`: `{ sharing: false, name, allowRemoteLoad: false, autoStopMinutes: 1440, keepAwake: false, port }` | settings table | key `connectSettings` |
| `connectDevices`: up to 16 of `{ id (64 hex), name (≤ 40), pairedAt (RFC 3339), canUseMine, iUseTheirs, lastAddrs (≤ 8 "ip:port"), tunnelPort, providerId }` | settings table | key `connectDevices` |
| `connectPending`: a pairing or removal that has started and not finished (section 3.9) | settings table | key `connectPending` |
| Whether the one-time system notice was shown | settings table | key `connectFirstNoticeSeen` |

- Everything fits the existing settings table (crates/store/src/config.rs:507 and :518) and the
  existing providers table (config.rs:88). Reading clamps bad saved values instead of failing
  (`bad_saved_values_are_clamped_not_fatal`, `devices_list_keeps_at_most_eight_addresses_each`,
  CN1.2). Audit rows go through `append_audit`
  (crates/store/src/audit.rs:376). **No schema step**, so A1.1's copy before an upgrade is not
  needed by this item and `touches_db` is false on every task.
- The default name is the computer's host name from the `gethostname` crate (in Cargo.lock at
  1.1.0 as another crate's dependency; CN1.1 makes it a direct one), with a trailing `.local`
  dropped and cut to 40 characters. No child
  process: the spawn rule (clippy.toml, scripts/check-spawn.sh) forbids running `hostname`.
- The kept port is chosen once at random in 49152 to 65535 (`share::PORT_RANGE`,
  share/mod.rs:49) and saved, so remembered addresses and the Windows firewall rule stay right.
- Keychain calls block, so every one runs in `spawn_blocking`, as share/mod.rs already does. The
  keychain cannot list entries (secrets.rs:61 has get, set, delete and remove only), which is why
  section 3.9 keeps a pending record in the settings table.

### 3.3 Pairing

One **pairing window** at a time, opened on the host by *Show a code*: a 16-byte random secret,
six digits, an expiry 300 seconds away and 3 tries. Opening a new window closes the old one; the
first success closes it; at most 10 windows an hour (then the "many codes" refusal). While a
guest that passed the secret or SPAKE2 waits for the host's answer, the window is reserved and
any other try gets "used". The host's user has 120 seconds to answer.

**The QR text (version 1).** Bytes: version (1), host device id (32), secret (16), expiry (u32
big-endian Unix seconds), flags (1 byte; bit 0 means a relay URL follows and must be 0 in this
build; other bits must be 0), address count (0 to 4), then per address a family byte (4 or 6),
the IP bytes and a big-endian u16 port. Text: `HUI1-` then RFC 4648 base32, upper case, no padding
(`data_encoding::BASE32_NOPAD`), so the QR stays in alphanumeric mode (about 215 characters at
most, inside version 10 at level M). Only private, CGNAT (100.64/10), IPv6 unique-local and
link-local addresses go in, IPv4 first; never a public address, never a name. Decoding refuses a
wrong prefix, another version, unknown or relay flag bits, more than 4 addresses, another family,
a short payload and trailing bytes. A text that starts `HUI` with another version is answered as
"comes from a newer harnessUI" instead of being ignored. CN1.3 checks the round trip with no
address and with four IPv6 ones, the longest case (`qr_payload_round_trips_with_zero_and_four_addresses`).
It also checks that a payload claiming five addresses is refused, and that encoding six candidates
keeps four, IPv4 first (`more_than_four_addresses_are_refused_and_encoding_keeps_four`).

**Drawing it.** Rust makes the cells with `qrcode` at error correction M and sends
`{ size, cells }` (one `1` or `0` per module). React draws SVG `<rect>`s, at least 280 px,
black on white in both themes, with a 4-module quiet zone. No `innerHTML`, no data URL, so
Trusted Types is untouched. CN1.11a's `the_qr_is_drawn_as_svg_rects_without_inner_html` checks the
rendered output (an svg of rects only, no img, no data URL). It also checks QrPicture.tsx's own
source, imported with `?raw`, for `innerHTML` and `dangerouslySetInnerHTML`.

**By the picture (ALPN `harnessui/pair-qr/1`).** The guest reads the text (section 3.11's scan
commands), refuses an expiry more than 10 minutes in the past by its own clock (the host's clock
is the one that counts), puts the addresses in its address book for that id and dials that exact
id with a 10-second limit, so TLS proves it reached the computer that drew the picture. It sends
`PairHello { v: 1, secret, name, app }`. The host answers `expired` with no open window or after
the expiry; compares the secret in constant time (`proxy::constant_time_eq`,
src-tauri/src/share/proxy.rs:323) and on a mismatch spends a try and answers `wrong` (at zero
tries the window closes); answers `used` if already used. Names are trimmed, control characters
removed, cut to 40, and an empty one becomes "Your other computer".

**By the six numbers (ALPN `harnessui/pair-code/1`).** The guest browses the network for 5
seconds for open windows (section 3.4) and lists `{ id, name }`. It dials the chosen id and both
sides run SPAKE2 in symmetric mode (`spake2` 0.4, `Ed25519Group`, identity
`harnessui pair-code v1`, the six digits as the password), exchanging one message each. Then
`k_conf = HKDF-SHA256(salt = exporter(32, "harnessui pair code v1", host_id ‖ guest_id),
ikm = K, info = "confirm")`. The guest proves first with
`HMAC-SHA256(k_conf, "guest" ‖ host_id ‖ guest_id ‖ m_host ‖ m_guest)`; the host checks in
constant time (wrong spends a try), then proves with the label `host`; a wrong host proof means
"this doesn't look like <name>" and the guest saves nothing. Because the exporter belongs to one
TLS connection, a stranger in the middle who relays the SPAKE2 messages fails both proofs; an
eavesdropper learns nothing it can test offline; an active guesser gets one guess per try.

**Check code (both flows).** First 4 bytes of
`export_keying_material(4, "harnessui pair check v1", host_id ‖ guest_id)` as a big-endian u32,
modulo 10,000, shown as `47 19` on both screens. The host's question names the guest and shows
the code; the guest shows the same code and waits.

**Answer and save.** *Pair* sends `PairAccepted { name }`; *Don't pair* sends
`PairRefused { reason: "declined" }` and closes the window; silence for 120 s is `timed_out`.
On success both sides derive `pair_key = HKDF-SHA256(salt, ikm = exporter(32,
"harnessui pair key v1", host_id ‖ guest_id), info = "harnessui pair v1")`, where the salt is the
picture's secret in the picture flow and SPAKE2's `K` in the numbers flow.
The crate saves nothing: it returns `PairOutcome { peer, name, pair_key }` or a refusal
(`Expired`, `Wrong`, `Used`, `Declined`, `TimedOut`, `TooManyTries`, `TooManyWindows`,
`NotGenuine`, `Unreachable`, `NewerCode`), and the app saves (section 3.9). The host sets
`canUseMine = true` for the guest; the guest sets `iUseTheirs = true` for the host and gets a
provider. The other two flags start false. The guest sends `PairDone`, both close with code 0,
the host withdraws its pairing announcement, and both write an audit row.

All pairing messages share the framing of section 3.5 (at most 64 KiB, else the stream closes).

**One test per refusal (CN1.4).**

| Refusal | Test |
|---|---|
| Expired | `a_pairing_window_expires_after_five_minutes` |
| Wrong, then TooManyTries | `three_wrong_tries_close_the_window` |
| Used | `a_pairing_secret_works_once`, `a_second_guest_gets_used_while_the_host_decides` |
| Declined | `dont_pair_answers_declined_and_closes_the_window` |
| TimedOut | `the_host_answer_times_out_after_120_seconds` |
| TooManyWindows | `eleven_windows_in_an_hour_are_refused` |
| NotGenuine | `a_wrong_host_proof_is_not_genuine` |
| Unreachable | `an_unreachable_host_is_refused_after_the_dial_limit` |
| NewerCode | `a_newer_qr_is_refused_as_newer_code_without_dialling` |
| Expired, by the guest's own clock | `a_qr_expired_more_than_ten_minutes_ago_is_refused_without_dialling` |

The name rule has a test too, `a_name_is_trimmed_cleaned_and_cut_to_40`. It covers both names,
because the host's *Pair* question shows the guest's name and the guest saves the host's. The
window's time rules read an injected clock and take their limits from a `PairLimits` value whose
defaults come from limits.rs. So expiry, the hourly cap and the answer limit are tested on the
logic alone, and the loopback flows run in real time with short limits (section 6.1).

### 3.4 The endpoint, the gatekeeper and private discovery

- Built with `iroh::Endpoint::builder(presets::Minimal)` (ring only), `RelayMode::Disabled`, the
  device key, the three ALPNs (`harnessui/link/1`, `harnessui/pair-qr/1`,
  `harnessui/pair-code/1`), and an address lookup made of exactly two parts: an in-memory book
  filled from `lastAddrs` and QR addresses, and our own blinded lookup. Never the N0 preset (it
  publishes addresses to n0's DNS server and uses n0's relays). CN1.0 confirms every one of these
  names in the pinned iroh source.
- **Gatekeeper** (iroh's after-handshake hook): the link ALPN is admitted only for a device in
  `connectDevices` with `canUseMine = true`; the pairing ALPNs only while a window is open.
  Others are closed with QUIC code 403 and reason `not paired` or `not allowed`. Refusals of
  unknown devices are counted in memory, never audited, and above 20 a second are dropped
  silently. Removing a device or switching off its *Can use this computer* updates the list and
  closes its live connection at once.
- Bound on `0.0.0.0:<kept port>` and `[::]:<kept port>` in the app; on `127.0.0.1` (and `[::1]`)
  in every test. QUIC limits on a link: 4 bidirectional streams, idle timeout 30 s, keep-alive
  10 s. A router accepts the three ALPNs.
- **Blinded announcement** (service `_harnessui._udp.local.`, via `mdns-sd`): while sharing is on,
  one instance per allowed device, named by the first 16 base32 characters of
  `HMAC-SHA256(pair_key, "harnessui mdns v1" ‖ epoch)` with `epoch = unix seconds / 600`. Its TXT
  holds the port and up to 4 addresses, nothing else. A guest computes its paired hosts' names
  for the current and the previous epoch and listens for exactly those; the blinded lookup answers
  iroh's "where is this id" from them. Fallbacks when multicast is blocked: the QR's addresses and
  `lastAddrs`.
- **Pairing announcement**, only while a window is open: a fresh random 16-character name; TXT
  `v=1`, `id=<base32 id>` (`DeviceId::to_base32`, RFC 4648 upper case with no padding, 52
  characters, made in CN1.2 and tested by `device_id_hex_and_base32_round_trip`), `n=<name ≤ 40>`, the port and up to 4
  addresses. It is withdrawn when the window is cancelled, expires, succeeds or is replaced.
  Announcing goes through a small `Announcer` trait (register, unregister) whose real form is the
  mdns-sd daemon. That lets `the_pairing_announcement_is_withdrawn_when_the_window_closes`
  (CN1.5) check every withdrawal with a fake, with no multicast. `iroh-mdns-address-lookup` is not
  used: it would announce the device id in clear to everyone on a café network.

### 3.5 The link and its limits

- The guest dials a host when the user picks that host's model, opens the model menu, or while a
  chat with that model is open or Talk is on; it closes the link after 5 minutes with no chat
  using it.
- The guest's first stream is the **control stream**. Every other stream carries exactly one
  HTTP/1.1 request and its answer, so stopping a reply is dropping its stream: the host's hyper
  connection ends, the proxy drops its upstream request and llama-server stops writing.
- **Framing**: a big-endian u32 length, then JSON, at most 64 KiB; anything longer or malformed
  closes the stream with error code 2. Messages carry a `"t"` tag; unknown fields are ignored; an
  unknown `"t"` is answered `Unsupported { t }` and otherwise ignored.
  - guest to host: `Hello { v: 1, app }`, `Ping`, `LoadRequest { key }`, `Bye`;
  - host to guest: `Welcome { v: 1, name, status }` or `SharingOff { name }` (then close),
    `Status { model: { name, ctx } | null, loading, busy_here, queue, can_load: [{ key, name,
    size_gb }] | null, addrs }`, `Pong`, `LoadAnswer { key, ok, reason }`, `Stopped`.
- `Status` goes out on every change and every 30 s. `model.name` is the label the host's own model
  menu shows, never a path. `queue` counts the generation requests the host has ahead of the
  newest one (its own reply counts as one). `addrs` refresh the guest's `lastAddrs`.
- **Versions**: a higher `v` than known is answered with our own and both use the lower. A
  different link ALPN (for example `harnessui/link/2`) shows "has a newer harnessUI" or "has an older
  harnessUI".
- **Reconnecting**: after 1, 2, 4, 8 seconds, then every 30 s; after 3 failed tries the menu says
  "can't be reached" while the tries go on. Try at once when the network changes, when the
  computer wakes (a 10-second wall-clock-jump check where no OS event is available) and when the
  model menu opens. On macOS a send refused right after the system alert is retried every 2 s for
  60 s.
- **Route** from the connection's selected path: `Lan` for private, CGNAT, link-local and
  unique-local addresses (the same rules as `agent::cloud::endpoint_place`,
  crates/agent/src/cloud.rs:99, held equal by a shared table test), `Direct` for any other
  address. A `Relay` route is never chosen: this build has no relay (OD-11b).
- **Load keys** (used by section 3.13): `load_key(session_key, path)` = base32 of
  `HMAC-SHA256(session_key, path)`, in the crate beside the `Status` types.

**Limits** (all in crates/connect/src/limits.rs as named constants): window 300 s; 3 wrong tries
per window; 10 windows an hour; host's answer 120 s; message 64 KiB; 4 streams per connection;
per paired computer 1 generation in flight and 2 waiting, then 429; 60 requests a minute per
paired computer, then 429; idle close 300 s; status every 30 s; backoff 1, 2, 4, 8, then 30 s;
20 unknown-peer refusals a second, then silent drops; at most 16 paired computers; pairing dial
10 s; the tunnel's wait to open a stream 5 s; scan permission 300 s; at most 8 scan frames a
second, each at most 640×480; request bodies keep the proxy's 32 MiB limit.

### 3.6 Host side: paired computers go through the share proxy

The proxy (src-tauri/src/share/proxy.rs) already enforces exact paths, rebuilt requests, the
body limit, output limits, inline media only, WebP conversion, a fixed header list, cleaned
answers, `ModelMoved` and the caller-stall rule, and it writes audit rows. A paired computer's
request goes through the same code; only the first gate, the busy kind, the limits and the audit
row differ (CN1.7):

1. `Deps` (proxy.rs:1314) keeps model, store, busy, counters and pictures; the port and key move
   to a `LoopbackGate` that `serve` (proxy.rs:1400) takes. share/mod.rs `deps()` (:320) and the
   tests follow.
2. `Caller::App { keyed }` or `Caller::Peer(PeerCaller { device (first 8 hex), name, route,
   limiter })` is passed to `handle` (proxy.rs:1506) instead of `keyed`.
3. `check_peer_target` beside `check_target` (proxy.rs:300): a plain path, exactly one `Host`
   header equal to `harnessui.peer`, no `Origin`. No key: the QUIC handshake and the gatekeeper
   proved who is asking.
4. `serve_peer(io, shared, caller, cancel)` runs hyper's http1 server on any byte stream with the same
   header timeout and limits as `accept_loop` (proxy.rs:1445).
5. In `handle` and `forward`, branch on the caller only for the first check, `BusyKind::OtherApp`
   versus the new `BusyKind::PairedComputer`, the per-computer limiter (over it: 429,
   `Retry-After: 5`, the API's own error shape with `code: "computer_busy"` and the busy sentence
   passed in by the caller), and the audit row: server `my-computers` (a new
   `AUDIT_SERVER_PEERS` next to `AUDIT_SERVER`, proxy.rs:86), decided by `pairing`, arguments
   adding the computer's name, the first 8 hex of its id and the route, and a preview like
   "MacBook Air used the loaded model (Chat Completions) on the same network." Never the text.
6. Sharing with other apps and sharing with my computers stay separate switches; `share::Sharing`
   gains `peer_shared(&env)` built from the same `Env`.
7. The proxy's module doc gains a "Paired computers" bullet saying all this.
8. Sharing with other apps must answer exactly as before. `loopback_sharing_is_unchanged_by_the_peer_path`
   (CN1.7) runs the existing loopback refusal table and a keyed request through `serve` after the
   `Deps` split.

Busy counting: `BusyKind::PairedComputer` in state.rs (:44), a `paired_computers` count beside
`other_apps` (:114), `ModelBusy.paired_computers` in dto.rs (:402) and types.ts,
load_tracker.rs treating it like other apps (its idle check at :150 counts `other_apps` today),
and the busy question order reply, other app, paired computer, check.

**The bridge** (CN1.7b, src-tauri/src/connect/bridge.rs): for each HTTP stream from an admitted
device it builds the `PeerCaller` (name from `connectDevices`, route from route.rs, one limiter
per device) and calls `serve_peer(tokio::io::join(recv, send), ...)`. It also computes the
host's `Status`: the model's menu label and context, loading, `busy_here` (a reply of the host's
own or a model check is running), and `queue`.

**The pair keys at start** (CN1.7b): when the endpoint starts, CN1.7b reads the pair key
(`connect.pair:<64 hex>`, saved by CN1.8d) of every allowed or used device into `Zeroizing`
memory and hands them to the host's announcer and the guest's `BlindedLookup`; they are dropped
when sharing stops or a device is removed. Without this, blinded announcements and lookups never
get the real keys, and finding a computer again after its address changed fails silently. Test:
`start: the_stored_pair_keys_reach_the_announcer_and_the_lookup` (fake announcer,
`MemorySecretStore`; a removed device is no longer announced or looked up).

### 3.7 Guest side: the loopback tunnel and the "computer" provider

**Tunnel** (CN1.8a), one per device with `iUseTheirs = true`, on `127.0.0.1:<tunnelPort>` only
(chosen once from `share::PORT_RANGE` and saved). Each request: `proxy::check_target` with the
tunnel's port (plain path, Host `127.0.0.1:<port>` or `localhost:<port>`, no `Origin`), then
`proxy::key_matches` with the tunnel key, then one of the proxy's exact paths
(`Api::from_path`, proxy.rs:142, or `GET /v1/models`). Failures get the proxy's bare refusals
(counted, never audited). Then it removes `authorization` and `x-api-key`, sets
`Host: harnessui.peer`, opens a stream on the link (dialling if needed, waiting at most 5 s),
sends the request with hyper's http1 client and streams the answer back unchanged. Header
timeout, header size and connection count are the proxy's; bodies over 32 MiB are refused before
anything is sent. `GET /v1/models` is answered from the last `Status` with no round trip. When
the host can't be reached, isn't sharing, doesn't allow this computer, has removed it, or speaks
another link version, the tunnel answers itself (section 3.8). src-tauri's hyper needs its
`client` feature for this (src-tauri/Cargo.toml:73 has only `server` and `http1`).

**Provider** (CN1.8b): a provider row with the host's name, kind `computer`, base URL
`http://127.0.0.1:<tunnelPort>/v1`, enabled, and the tunnel key under `providers::secret_key`.
`providers::kind_of("computer")` already falls to `ProviderKind::Generic` (providers.rs:14); a
test pins it. The model reference is `remote:<provider id>:harnessui-local` (`MODEL_ALIAS`,
crates/runtime/src/llama/launch.rs:57).

- Model options: for kind `computer`, `list_model_options` (models_cmd.rs:537, which reads the
  cached endpoint lists at :564 today) uses the live link status instead: one option per paired
  computer, label "<model> — on <computer>", `source: "computer"`, context from the status, and
  disabled with its reason when the computer can't be reached, isn't sharing or has no model.
- Marks: `ProviderDto` (dto.rs:420) gains `computer: bool`; `ChatMarks` (providers.rs:156) and
  `ChatDto` gain `computer: { name, route } | null`; `marks_for` (providers.rs:168) gives no cloud
  host for a computer whatever the route.
- Settings → Endpoints lists computer rows read-only with "Managed in Settings → My computers."
  and no Edit, key or Delete buttons. The backend refuses to change or delete a computer row
  through `save_provider` and `delete_provider` (providers.rs:338, :421), which have no such
  guard today. Studio's endpoint list (studio/commands.rs:430) and evals' model lookup skip
  computer rows. The lookup is `identity_for` (src-tauri/src/evals/profile.rs:133), which turns a
  `remote:` reference into the provider's base URL (:142-155). For a computer row that URL is a
  loopback tunnel address, which says nothing about which model the other computer runs, so
  `identity_for` returns nothing and no eval profile is applied or saved. CN1.8b tests both
  (`computer_rows_are_not_studio_endpoints`, `a_computer_row_has_no_profile_identity`).
- Chats that used a removed computer keep their history and show the existing "model not
  available" state.

### 3.8 How a paired computer's failures read in the chat

Today a provider of kind Generic is never retried: `send_stream_request` retries only for cloud
companies (crates/agent/src/client.rs:564), and the chat turns any non-2xx answer into a fixed
sentence: 503 becomes "still starting or busy" (crates/agent/src/error.rs:104), 429 talks about a
key's credit and the company's website (:115), and other statuses get "The model server returned
an error (HTTP n):" in front (:160); the advice under it points to Settings → Endpoints
(src-tauri/src/turns.rs:2167). None of that fits a paired computer. The design:

1. **The tunnel's own answers** (can't reach it, not sharing, not allowed, removed, newer,
   older) use HTTP **424** with the API's own error shape and
   `type: "harnessui_computer"`, `code` one of `computer_unreachable`, `computer_not_sharing`,
   `computer_not_allowed`, `computer_removed`, `computer_newer`, `computer_older`, and the
   sentence with the computer's name as the message. 424 is not in the cloud retry list
   (`retry_delay`, cloud.rs:822) either, so nothing retries it even if the kind ever changes.
2. **The host's answers pass through unchanged**: its 429 busy answer (`computer_busy`), its 503
   no-model and loading answers (`model_not_loaded`, `model_loading`, proxy.rs:117 and :119),
   its 502 "did not answer", and its 400 refusals. They are all harnessUI's own sentences.
3. **The chat shows them as written.** `ClientConfig` (client.rs:79) gains a flag, set only by
   `providers::client_from` (providers.rs:317) for kind `computer`. With it on, a non-2xx answer's
   message is shown as it is, with no prefix and no fixed sentence, and its `code` becomes the
   turn's failure code (crates/agent/src/turn/runner.rs:2142). Other endpoints are untouched, so
   no stranger's server can borrow the plain style.
4. **Advice under the error**: `computer_unreachable` gets "Wake it or open harnessUI there, then
   choose Regenerate. Or pick a model on this computer."; the other computer codes get no extra
   line (their sentence already says what to do); none of them mention Settings → Endpoints. A
   missing tunnel key points to Settings → My computers instead of Endpoints.
5. **No automatic retry.** The kit expected the 429's `Retry-After: 5` to be honoured. For a
   Generic provider it is not, and this plan keeps it that way: the busy sentence shows at once,
   and the waiting line (from `Status.queue`) tells the user their request is queued. In CN1.8a,
   `an_unreachable_computer_is_reported_once_without_retries` counts the attempts: a real
   crates/agent client sends once through the tunnel and gets one 424, with no second try.
6. **Cut-off answers** (the host's user changed model, or pressed *Stop*): the stream simply ends,
   and A3 keeps the half-written reply with Continue (A3.1 gives it the code `cut_off`). For a
   computer chat the code stays `cut_off`, so A3.2's Continue still shows, but the sentence
   changes: when the computer's status showed another model during that turn the chat says it
   switched model (`modelChanged`), and when a `Stopped` arrived it says it stopped sharing
   (`stoppedThere`). The tunnel records these per computer while a stream is open; turns.rs asks
   it (CN1.8c). The other cut-off advice for a computer never mentions Settings → Endpoints.

The few sentences the backend writes (busy, unreachable, not sharing, not allowed, removed,
newer, older, switched model, stopped sharing, the unreachable advice, the missing key) live in
src-tauri/src/connect/words.rs and a test holds them equal to src/lib/words.ts, as
src-tauri/src/studio/errors.rs does for its version names (`version_names_are_the_webviews`).
Each task adds only the sentences it uses (CN1.7b the busy one, CN1.8a the tunnel's, CN1.8c the
rest), so nothing sits unused.

### 3.9 Saving a pairing and removing a computer without leaving secrets behind

The keychain cannot be listed, so a crash between two writes could leave a key nobody can find.
Every change therefore starts with a record in `connectPending` (CN1.2 makes the type and a pure
plan of what to undo or finish; CN1.8d uses it):

- **Pairing, either side**: write the pending record (operation, device id); save the pair key;
  on the guest, make the provider row disabled, save the tunnel key under its id and add the
  provider id to the record; write the device into `connectDevices`; on the guest enable the
  provider and start the tunnel; clear the record; update the gatekeeper. If the pending record
  can't be written, or the keychain refuses, nothing is saved and the user sees the refusal.
- **Removing**: write the pending record; take the device out of `connectDevices` and the
  gatekeeper and close its connection; stop its tunnel; delete the provider row and the tunnel
  key; delete the pair key; clear the record.
- **At start**: a pending pairing whose device is not in the list is undone (keys and provider
  deleted); one whose device is there is finished; a pending removal is always finished. Then a
  device with `iUseTheirs` whose provider row is missing (an older harnessUI deleted it) gets a
  new row and key, and a computer row whose base URL was edited gets its tunnel address back.

### 3.10 Start, stop and the macOS Local Network alert

- `ConnectState` is always managed (next to `share::start_saved`, src-tauri/src/lib.rs:656). The
  loopback tunnels start at launch for devices with `iUseTheirs` (loopback is not the local
  network). The QUIC endpoint starts only when needed: sharing is on, a pairing dialog is open, or
  a tunnel needs a link; it stops when none of these has held for 5 minutes. With sharing off and
  nothing in use, nothing listens on the network (a test checks it).
- The device key is read from the keychain only when the endpoint starts, so a macOS keychain
  prompt after an update can only appear when the user uses Connect.
- Home-network announcements run only while sharing is on; browsing only while pairing or looking
  up a paired computer. The first of these always follows a user action (switching sharing on,
  opening the pairing dialog, picking a computer's model), never a fresh launch, and the
  one-time notice is shown just before it. Only a launch with sharing saved on announces at once,
  after the user allowed it before; a Mac build without a fixed certificate may then be asked
  again after an update (the OD-11j Known limit).
- At quit (`RunEvent::Exit`, lib.rs:761) Connect says `Bye`, withdraws its announcements and stops
  its tunnels within 2 seconds, before the runtime shuts down.
- If the kept port is taken at start, another is chosen and saved; paired computers learn it from
  the announcements and `Status`.

### 3.11 Commands and events

17 commands, each in every place the project lists: the handler with
`crate::commands::only_main_window`, src-tauri/commands.list, src-tauri/capabilities/main.json,
`generate_handler!` in src-tauri/src/lib.rs, src/lib/ipc.ts, src/lib/types.ts, a case in
src/lib/ipc.test.ts, a case in e2e/preview/mock/ipc.ts, and src/components/connect/contract.json
(checked by src-tauri/src/connect/contract_tests.rs and src/components/connect/api.wire.test.ts,
copying the Voice pattern in src/components/voice/contract.json and
src-tauri/src/voice/contract_tests.rs:26). CN1.9 adds all 17; the tasks after it only fill in behaviour.

| Command | Arguments, answer |
|---|---|
| `connect_status` | → `ConnectStatus` |
| `set_connect_sharing` | `{ on }` → `ConnectStatus` |
| `set_connect_name` | `{ name }` (1 to 40 characters after trimming) → `ConnectStatus` |
| `set_connect_options` | `{ allowRemoteLoad?, autoStopMinutes? (60, 1440 or 0 for never), keepAwake? }` → `ConnectStatus` |
| `connect_pair_open` | → `PairWindowDto { qr: { size, cells }, code, expiresAt }` |
| `connect_pair_cancel` | → nothing |
| `connect_pair_answer` | `{ accept }` → nothing (the host's *Pair* or *Don't pair*) |
| `connect_pair_list_nearby` | → `[{ id, name }]` |
| `connect_pair_with_code` | `{ id, code }` (64 hex; at most 16 characters of digits, spaces, dashes) → `PairResultDto` |
| `connect_pair_with_qr` | `{ text }` (at most 300 characters) → `PairResultDto` |
| `connect_scan_begin` | → nothing (opens the camera permission for 5 minutes) |
| `connect_scan_frame` | raw body: u16 width, u16 height, grey bytes (at most 640×480) → `{ text: string | null, newer?: true }` |
| `connect_scan_end` | → nothing |
| `connect_remove` | `{ id }` → `ConnectStatus` |
| `connect_set_device_allowed` | `{ id, canUseMine?, iUseTheirs? }` → `ConnectStatus` |
| `connect_stop_now` | → `ConnectStatus` (ends paired requests now and switches sharing off) |
| `connect_load_on` | `{ id, key }` → `{ ok, reason? }` |

- `ConnectStatus { sharing, name, allowRemoteLoad, autoStopMinutes, keepAwake, state: "off" |
  "ready" | "blocked", blockedReason?: "localNetwork" | "publicProfile" | "firewall", devices:
  DeviceDto[], window?: PairWindowDto, usingNow: [{ name }] }`.
- `DeviceDto { id, name, pairedAt, canUseMine, iUseTheirs, link: { state: "off" | "connecting" |
  "connected" | "unreachable" | "notSharing" | "notAllowed" | "removed" | "newer" | "older",
  route?, model?: { name, ctx }, loading, busyHere, queue, canLoad?: [{ key, name, sizeGb }] } }`.
- `PairResultDto { ok, name?, check?, reason? }`, reason one of `expired`, `wrong`, `used`,
  `declined`, `timedOut`, `tooManyTries`, `tooManyCodes`, `notGenuine`, `unreachable`,
  `newerCode`, `tooManyComputers`, `keychain`. The webview maps reasons to words; Rust sends
  codes, not sentences.
- Events: `connect:status` (the whole `ConnectStatus` on every change), `connect:pair-request`
  (host: `{ name, check }`), `connect:pair-result` (both: `PairResultDto`).
- Unknown device ids are refused. The scan commands delegate to scan.rs and `connect_load_on` to
  a function in tunnel.rs (stubs in CN1.9), so CN1.11b and CN1.13 never touch commands.rs. No
  command logs its arguments (the QR text holds the secret; the code is the code).

### 3.12 Screens and words (including 720×480)

- **Settings → My computers**, in B15's Advanced group right after Other apps. Intro sentence;
  *This computer*: name field, the sharing switch with its help line and, when on, the state line
  (Ready, or Blocked with the fix text and, on a Mac, *Open System Settings*); the three options;
  *Paired computers*: each with its name, its connection line ("Connected now · on the same
  network", "Not connected"), its two switches and *Remove* (which asks first and names the
  computer); *Pair with another computer*. The system notice (Windows firewall or macOS Local
  Network) shows once, just before the first switch-on. At 720×480 every field takes the full
  width, help lines wrap, and each paired computer's row stacks: name and connection line, then
  the switches, then *Remove* on its own line. The page's search keywords (pair, other computer,
  MacBook, share, graphics card, QR) are tested: `matchSections('pair')` and
  `matchSections('MacBook')` return `['myComputers']`. An empty name shows `nameEmpty` and is not
  saved (CN1.10).
- **Pair dialog**: the choice (*Show a code on this computer* or *Scan or type the code from the
  other computer*). The show-code view: steps, the QR (at least 280 px, black on white), the six
  numbers, the countdown ("Works once, for 4:37 more."), the same-network note, *Cancel*; when it
  ends, "expired" and *Show a new code*. Below 600 px of window height the QR sits beside its text
  so the whole view fits 720×480 without scrolling. The host's question ("<name> wants to pair
  with this computer", the check code, *Don't pair* / *Pair*) is a modal mounted at the app level,
  so it appears even when Settings is closed. The scan tab: camera preview (about 320×240), the
  two camera lines, the no-camera and camera-denied texts. The type tab: computers showing a code
  on this network, the numbers field (spaces allowed, six digits needed), *Pair*. Then the check
  code and waiting line, then the result or the refusal.
- **Model menu**: "My computers" second, after "On this computer" and before "On your network"
  and "Online models (need the internet)" (B11's names); a computer that can't be reached, isn't
  sharing or has no model is dimmed with its reason; "Load a model on <computer>…" only when the
  host allows it. A paired computer's model never falls under "On your network", even though its
  address is a loopback one: match on `source: "computer"` first.
- **Chat header chip**: a monitor icon and the computer's name (the icon alone in a narrow
  header), tooltip "Thinking happens on <computer>, <route>. Your files, tools and chats stay on
  this computer."
- **Using bar** on the host: one slim line at the top of the window that never covers the chat
  header: "<name> is using this graphics card." with *Stop*; after *Stop*, the "sharing is off"
  line with *Switch on again*. "Used by <name>" under the model in the status corner, next to
  "Used by another app" (RuntimeIndicator.tsx:444 and :466).
- **Words**: CN1.15 adds the CONNECT group of build-kit/sections/CONNECT.md (task CN1.15) word for
  word, plus `BUSY_QUESTIONS.pairedComputer`, with these changes and additions:
  - `unreachableNext` names the chat's real button: "Wake it or open harnessUI there, then choose
    Regenerate. Or pick a model on this computer." (the button is "Regenerate", words.ts:2015);
  - `endpointsManaged`: "Managed in Settings → My computers.";
  - `otherAppsSeeMyComputers`: "To use this computer from your other computers, see My
    computers.";
  - `tunnelKeyMissing`: "This computer's key is missing from the keychain. Remove it in Settings
    → My computers, then pair again.";
  - `newerCode`: "This code comes from a newer harnessUI. Update this computer, or type the
    numbers instead.";
  - `tooManyComputers`: "You've paired 16 computers, the most harnessUI keeps. Remove one before
    pairing another.";
  - `pairKeychain`: "The system keychain didn't save the pairing, so nothing was kept. Unlock the
    keychain and pair again."
  `connectedRelay` and `routeRelay` stay in the group because the route type keeps a `Relay` value,
  though this build never chooses it. The Info.plist sentences for Local Network and the camera
  are the kit's (CONNECT 7.1).
- **Screenshots**: every changed screen at 1200×800, 1024×768 and 720×480, light and dark, with
  `--strict`; the QR stays black on white in dark; looked at one by one; never committed.

### 3.13 Letting the other computer choose the loaded model (CN1.13, OD-11d)

Off by default (*Let them choose which model is loaded here*). When on, `Status.can_load` lists
the host's installed chat models by display name (the catalog name, or the file name without its
folders) with a load key per model (section 3.5), made with a session key that is new each time
sharing starts, so a guest can only name models on the list and old keys stop working. A
`LoadRequest` with an unknown key is refused. While the host's own reply is being written or a
model check runs, the answer is `BusyHere` ("<name> is writing a reply. Try again when it's
done."). Otherwise the host loads the model with its own saved settings through the same path as
`load_local_model` with `when_idle = true` (models_cmd.rs:141), shows "<guest> loaded <model> on
this computer." and writes a `load` audit row under my-computers that names the guest and the
model, never a path (`a_load_writes_an_audit_row_and_shows_a_notice`). The guest's menu offers
"Load a model on <computer>…" with that list.

### 3.14 macOS and Windows

- **Info.plist** (src-tauri/Info.plist, which holds only `NSMicrophoneUsageDescription` today):
  add `NSLocalNetworkUsageDescription`, `NSCameraUsageDescription` and `NSBonjourServices`
  (`_harnessui._udp`).
- **Entitlements**: A11 (in this release) creates src-tauri/entitlements.plist with the
  microphone key and found that the ad-hoc build already runs with the hardened runtime, so the
  camera key `com.apple.security.device.camera` is needed on every Mac build, not only on a signed
  one. CN1.14 adds it and widens A11's docs test to "the microphone and the camera only".
- **Local Network denied**: a send to a local address fails with `EHOSTUNREACH` (errno 65), which
  the crate reports as its own error. src-tauri/src/connect/platform.rs turns it into the state
  blocked with reason `localNetwork`, and the page offers *Open System Settings* on the Local
  Network pane. `a_local_send_denied_sets_the_blocked_state` (CN1.14) injects the error, so it
  runs on every OS. capabilities/main.json lets the opener open exactly two privacy panes
  today, and the test `open_url_scope_is_the_two_privacy_panes` (src-tauri/src/commands.rs:187) holds
  it to exactly those; CN1.14 adds the Local Network pane and makes the test name and assert
  exactly three.
- **Windows**: the firewall advice before the first listen; the fix path when no paired computer
  has reached this one within 2 minutes of trying; the Public-network text when the active profile
  is Public (`INetworkListManager` through the `windows` crate, in platform.rs). The installer is per-user, so the
  app never adds firewall rules.
- **Keep-awake** (src-tauri/src/connect/awake.rs) while `paired_computers > 0` in the busy counter,
  and all the time sharing is on when the option is set, through the `keepawake` crate or the two
  OS calls (Windows `SetThreadExecutionState`, macOS an IOKit assertion). Never a child process:
  no `caffeinate`, `powercfg` or `netsh`. Tests use a fake `Awake`
  (`keep_awake_is_held_only_while_a_request_runs`, `keep_awake_setting_holds_while_sharing_is_on`).
- **Auto-stop**: after `autoStopMinutes` without a paired request, sharing switches off, an audit
  row is written and the notice says why. 0 means never
  (`sharing_stops_after_the_auto_stop_time_and_is_audited`, `auto_stop_never_means_never`).

## 4. Decisions and their safe defaults

| OD | Question (short) | Safe default built here |
|---|---|---|
| OD-11a | May the app listen on the home network while sharing is on, and may a chat's messages travel, encrypted, to your own other computer? | Not built. Every task waits for a yes (gate `owner_yes_needed`). Recommended: yes. |
| OD-11b | Which relay for use away from home? | None. Relays disabled in this build; a QR with a relay URL is refused. |
| OD-11c | An account to find computers? | No account. |
| OD-11d | May a paired computer choose the model loaded here? | The setting is built and off by default (CN1.13). |
| OD-11e | May the app ask the router to open a port? | No: the portmapper feature is not compiled (checked in CN1.1). |
| OD-11f | Speech recordings to the other computer? | Not part of this item: speech stays on the computer it was spoken to. |
| OD-11g | Chats on both computers? | Not part of this item: no sync. |
| OD-11h | Wake a sleeping computer from the other? | Not built; a Known limit. |
| OD-11i | Auto-stop default | 1 day (1440 minutes). |
| OD-11j | Mac signing before shipping Connect | Ship ad-hoc signed with the Known limit about repeated Local Network and camera prompts; F4's certificate (OD-2) is advised first. |
| OD-45 | Optional CI jobs | Only F5.1 is added. CN1.17's step is not one of OD-45's optional jobs: it is Connect's own proof, offered as a draft PR the owner merges. |

Three questions that are not ODs:

- Does the owner lift the 24-hour limit for CONNECT P1?
- Should `SECOND REVIEW BY OPUS MAX` in START-HERE become `security` for Connect? It is `off`, so
  the T2 reviewer does the line-by-line security read with CONNECT's checklist.
- Should CN1.14 be T4? It edits the crate's link.rs and endpoint.rs (networking), but this plan
  keeps the kit's tier, T3 with a T4 read, as it does for CN1.13 and CN1.17 (CONNECT.md:698). If
  the owner wants every networking change at T4, CN1.14 is the one to raise. That adds 1.5 h to
  the chain (63.0 h, 75.6 h with the factor) and changes no decision.

Design choices made here without an OD (none bends an app rule): the 424 answers and the plain
words flag (section 3.8); no automatic retry for computer providers; at most 16 paired computers;
the pending record (section 3.9); the scan's "newer code" answer; the side-by-side QR at short
heights; the backend guard on computer rows; repairing a computer row at start.

## 5. Threats and failures

Each line names the test that answers it (task in brackets), or says why it is by design.

**Someone on the same network**

1. Connects to the QUIC port: refused right after the handshake; counted, capped, never audited.
   `unknown_peers_are_rejected_after_the_handshake`, `unknown_peer_refusals_are_counted_and_capped`
   (CN1.5).
2. Tries the pairing protocols with no window open: `pairing_alpns_are_closed_without_a_window`
   (CN1.5).
3. Reads the traffic: QUIC with TLS 1.3 and both raw public keys pinned. By design (iroh); the
   review checks the builder settings.
4. Recognises or follows a laptop over mDNS: `blinded_names_change_every_ten_minutes_and_match_on_both_sides`,
   `blinded_txt_records_hold_no_name_or_key`,
   `the_pairing_announcement_holds_only_version_id_name_port_and_addresses` (CN1.5).
5. Pretends to be the host during typed pairing: `confirmation_binds_both_endpoint_ids`,
   `spake2_with_a_different_code_fails_confirmation` (CN1.4).
6. Guesses the six numbers: `three_wrong_tries_close_the_window`,
   `eleven_windows_in_an_hour_are_refused`, `no_pairing_is_saved_without_the_hosts_yes` (CN1.4).
7. Photographs the QR and races to pair, perhaps under a familiar name: `a_pairing_secret_works_once`,
   `a_pairing_window_expires_after_five_minutes`,
   `a_second_guest_gets_used_while_the_host_decides`, the check code and the host's *Pair*
   (CN1.4). The name is cleaned before the host's question shows it (no control characters, at
   most 40): `a_name_is_trimmed_cleaned_and_cut_to_40` (CN1.4).
8. Floods streams, messages or requests: `a_fifth_bi_stream_is_refused` (CN1.6),
   `pairing_messages_over_64_kib_close_the_stream` (CN1.4),
   `a_fourth_request_from_one_computer_gets_429`, `sixty_one_requests_a_minute_get_429` (CN1.7).
9. Sends malformed bytes: `payload_decode_never_panics` (CN1.3), `protocol_decode_never_panics`
   (CN1.4), the failure table (CN1.17).
10. Asks for files, tools or llama.cpp extras through the link: only the proxy's rebuilt
    generation requests pass. `peer_requests_skip_the_key_but_keep_every_other_check` (CN1.7).

**Someone or something on either computer**

11. A web page (DNS rebinding, fetch to localhost) uses the tunnel: it needs the key from the
    keychain, the right `Host` and no `Origin`.
    `the_tunnel_refuses_requests_without_its_key_or_with_a_foreign_host`,
    `the_tunnel_refuses_an_origin_header_and_unknown_paths`, `the_tunnel_listens_on_loopback_only`
    (CN1.8a). The host has no HTTP listener on the network at all.
12. Another program on the guest uses the tunnel: same key rule as the share proxy today. By
    design.
13. The camera is used by another page or window, or for too long:
    `camera_is_allowed_only_while_scanning`, `camera_is_denied_to_other_pages_and_windows`,
    `camera_permission_ends_after_five_minutes`; frames: `oversized_or_short_frames_are_refused`
    (CN1.11b); tracks: `camera_tracks_are_stopped_on_close_tab_change_and_unmount` (CN1.11a).
14. Secrets in logs or audit rows: `secrets_never_appear_in_logs_or_audit` (CN1.17),
    `session_rows_never_hold_keys_codes_or_message_text` (CN1.7b).
15. A paired computer is stolen or taken over: the owner presses *Remove* and it is refused at
    once, also mid-connection. `a_removed_device_can_no_longer_connect`,
    `switching_off_can_use_closes_its_connection` (CN1.5),
    `remove_deletes_the_pair_key_provider_tunnel_key_and_device` (CN1.8d).
16. The host is taken over and answers with harmful tool calls: answers are model output; the
    guest's approval mode still applies. By design: the agent loop does not change.
17. A paired computer asks to load a model by path: impossible; only opaque keys from the list.
    `an_unknown_key_is_refused`, `the_load_list_has_names_and_keys_but_no_paths` (CN1.13).
18. Something reaches an outside server: `the_endpoint_uses_no_relay_and_no_address_publishing_in_phase_1`
    (CN1.5), `cargo tree` checks (CN1.1), the namespace step (CN1.17-ci), the owner's network
    watch (H-9).

**A crash halfway**

19. During pairing, after a key was saved:
    `a_pairing_cut_off_after_the_keys_were_saved_is_cleaned_at_next_start` (CN1.8d).
20. During a removal: `a_remove_cut_off_halfway_finishes_at_next_start` (CN1.8d).
21. The keychain refuses mid-pairing: `pairing_with_a_failing_keychain_saves_nothing` (CN1.8d).
22. The host goes away mid-answer: the guest's reply ends as cut off and is kept (A3); failure
    table row "host gone mid-stream" (CN1.17).
23. The guest goes away mid-answer: the host stops generating.
    `a_closed_stream_stops_the_generation_on_the_host` (CN1.7), failure table row "guest gone
    mid-stream" (CN1.17).
24. The app dies with a pairing window open. The window lived only in memory. A stale pairing
    announcement may stay on the network until its time-to-live ends, but its id is useless,
    because the gatekeeper refuses pairing when no window is open. That much is by design. When
    the app keeps running, every way a window can end withdraws the announcement:
    `the_pairing_announcement_is_withdrawn_when_the_window_closes` (CN1.5).
25. Quit while a computer is connected: `connect_stops_at_quit_within_two_seconds` (CN1.7b).

**An older or newer harnessUI with the new data**

26. Older versions ignore the new settings keys and keychain entries, and show the audit rows as
    plain rows. By design (settings are read by key).
27. An older version shows the computer provider as an ordinary endpoint at a dead loopback
    address; if the user edits or deletes it there, the new version repairs it at start:
    `a_missing_provider_row_is_made_again_at_start`,
    `a_computer_providers_address_is_put_back_at_start` (CN1.8d).
28. An older harnessUI on the other computer has no Connect: "can't be reached". By design.
29. A newer one: `a_newer_hello_version_is_answered_with_version_one`,
    `an_alpn_mismatch_reports_a_newer_or_older_app` (CN1.6), `a_qr_from_a_newer_app_says_so`
    (CN1.3); unknown messages are answered `Unsupported` and unknown fields ignored
    (`unknown_message_types_get_unsupported_and_are_ignored`, CN1.6).

## 6. Tests

### 6.1 Rules for every Connect test on this Mac

- Every test binds `127.0.0.1` (or `[::1]`) and dials loopback addresses only. A send to a home
  network address would raise macOS's Local Network alert for the terminal running the tests, and
  on CI it would be real network use. CN1.0 confirms in the pinned iroh that an endpoint bound to
  127.0.0.1 with relays disabled sends nothing to other addresses (no probing of the computer's
  other interfaces), so the loopback tests stay quiet.
- Tests that need multicast (the real mDNS daemon) are `#[ignore]` with a reason. They run in the
  CI namespace step on Linux's `lo` with multicast on, and by the owner. The blinded-name and
  record tests are pure functions and always run.
- Time is never faked while a real socket is in the test. Under paused time, tokio moves the clock
  ahead whenever the runtime has nothing ready, including while it waits for a loopback packet
  that hasn't arrived yet, so a QUIC handshake or keep-alive can time out for no reason. The rule
  for every Connect test:
  - the time rules (the pairing window, backoff, auto-stop, the scan deadline) are tested on the
    logic alone, with an injected clock or with paused time and no socket;
  - tests over real loopback sockets run in real time, with long limits passed in short through
    the limits value each part takes (`PairLimits`, `LinkTimes` and the like, defaults from
    limits.rs);
  - in-memory streams (`tokio::io::duplex`) may use paused time.
- No child process anywhere in tests: scripts/check-spawn.sh scans crates/ and src-tauri/src,
  tests included. The two-process check is crates/connect/examples/peer.rs, started by hand in
  two terminals (CN1.17).
- Keys and codes are made at test time; secrets come from `MemorySecretStore`
  (crates/store/src/secrets.rs), never the real keychain.
- No builder runs the dev app on this Mac (it would use the installed app's data folder and
  keychain service). The quick form of the kit's builder checks is the in-process end-to-end test
  (`pair_then_chat_through_the_tunnel_end_to_end`, CN1.8a) and the two-process example.
- Never skip, delete or loosen an existing test. The proxy's existing tests pass unchanged apart
  from the `Deps` constructor, and `loopback_sharing_is_unchanged_by_the_peer_path` (CN1.7) holds
  that by name.

### 6.2 What is tested where

- **Crate unit tests** (CN1.2 to CN1.6): identity, payload, code, check code, QR draw and read,
  SPAKE2 and confirmation, the window rules, the gatekeeper, discovery names, framing, link
  messages, status, backoff, routes, versions, load keys.
- **Crate integration** (CN1.17): crates/connect/tests/loopback.rs (pair by QR and by numbers then
  send a request, remove, reconnect after a host restart on the same port, two guests queueing on
  one host) and tests/failures.rs (host gone mid-stream, guest gone mid-stream, a 33 MiB body,
  malformed control JSON, a stream opened before `Hello`).
- **App tests**: the proxy's peer path (CN1.7), the bridge and state (CN1.7b), the tunnel and the
  end-to-end chat through it with a real `crates/agent` client (CN1.8a), the provider, options and
  marks (CN1.8b), the chat's failure words (CN1.8c), saving and removing (CN1.8d), commands and the
  contract (CN1.9), camera and scanning (CN1.11b), loading on the host (CN1.13), platform
  (CN1.14), secrets in logs and audit (CN1.17).
- **Vitest**: the store, the My computers page, the pairing dialogs, the picker group, the chip,
  the bar, the busy question order, the words (CN1.9 to CN1.12, CN1.15), Endpoints' read-only
  rows (CN1.8b), the contract's webview half (CN1.9).
- **Docs tests** (scripts/docs_test.py):
  - `ConnectDeps` (CN1.1);
  - `ConnectPlist` and the widened `MacEntitlements` (CN1.14);
  - `ConnectReadme` (CN1.16a), whose CHANGELOG test checks the eight Known limit leads of
    section 1;
  - `ConnectDocs` (CN1.16b);
  - `CiRunsConnectOffline` (CN1.17-ci, on its own CI branch).
- **e2e (Linux only)**: CN1.10 adds the page to the Settings lists in e2e/scripted_agent.py and
  e2e/m8_offline.py without running them, and says so (they need Linux; design.md, Other risks).
- **Preview harness**: e2e/preview/mock/ipc.ts gets every command with flags for sharing on and
  off, a paired computer reachable, unreachable and busy, an open window, a pairing question and
  scanning; screenshots as in section 3.12.

### 6.3 CONNECT's security checklist

CN1.19 writes docs/dev/0.5.0/connect-security-checklist.md: each of the 18 lines of
build-kit/sections/CONNECT.md 6.3, and each threat of section 5 here, with the test or file:line
that proves it, adding any missing test first.

## 7. What this Mac cannot check

- **Windows**: the firewall dialog and its fix path, the network profile, keep-awake through
  `SetThreadExecutionState`, mDNS beside Windows's own responder on UDP 5353, WebView2's camera
  permission, and the Windows build of iroh and ring at all. The Windows code compiles only in
  CI's Windows job (the main session pushes the release branch); its behaviour is the owner's.
- **Two real computers**: discovery over WiFi, pairing with a real camera, sleep and wake, the
  phone hotspot, a VPN, Talk with the other computer's model.
- **The real app**: no builder starts it here, so the macOS Local Network alert, the camera
  prompt, the keychain prompts after an update and the using bar on a real window are the owner's
  to see.
- **The namespace proof**: `unshare -n` is Linux only, so "works with no network but loopback"
  runs only in the CI step. It proves the feature needs no outside network; that nothing even
  tries is shown by the builder-settings test and the owner's network watch (H-9).
- **Multicast tests** would raise the Local Network alert for the terminal on this Mac, so they
  stay ignored here unless the owner agrees to allow it.
- **Intel Mac**: only CI's Intel smoke job.

## 8. The owner's steps (two computers)

Use a release candidate on the Windows PC and the MacBook, a chat model loaded on the PC and a
small one on the Mac. Start harnessUI on the Mac from Finder or the Dock, not from Terminal.
Write each result in the PR: step, expected, what happened, pass or fail, seconds where asked.

1. **H-1 First use.** PC: Settings → My computers, switch sharing on. Expected: the firewall
   advice, then Windows's dialog (tick Private, Allow), then "Ready". Mac: opening the pairing
   dialog shows the Local Network advice, then macOS's alert (Allow).
2. **H-2 Pair by numbers.** PC: *Pair with another computer → Show a code*. Mac: *Scan or type →
   Type the numbers*. Expected: the PC appears in the list within 5 s; after typing, both show
   the same check code; *Pair* on the PC; each lists the other. Remove, then pair the other way
   round (the Mac shows, the PC types).
3. **H-3 Pair by picture, and the refusals.** Remove the pair; the Mac scans the PC's picture.
   Expected: it pairs and the camera light goes off when the dialog closes. Then (a) *Don't pair*
   on the PC: the Mac says it wasn't accepted and nothing was saved; (b) wait 5 minutes before
   scanning: expired; (c) wrong numbers 3 times: too many tries, the PC's window closes; (d) scan
   a used picture: already used.
4. **H-4 Chat with the PC's model.** Mac: model menu → My computers → the PC's model; send a few
   messages and ask for a file in the Mac's working folder. Expected: answers at the PC's speed;
   the chip names the PC "on the same network"; the file tool runs on the Mac and asks as usual.
   On the PC: the bar, "Used by <Mac>" in the status corner, audit rows under my-computers with no
   message text.
5. **H-5 Busy and queueing.** Chat on both at once, then load another model on the PC while the
   Mac is answering. Expected: the Mac's waiting line, then its answer; the PC's busy question
   names the other computer; going ahead stops the Mac's answer with the "switched model" words
   and Continue. With OD-11d's setting on, also try *Load a model on <PC>…* from the Mac.
6. **H-6 Talk.** Mac: Talk with the PC's model; ask three short questions. Write down the seconds
   from the end of your sentence to the first spoken word, for the PC's model and the Mac's.
7. **H-7 Sleep and wake.** Put the PC to sleep and send from the Mac: "can't be reached". Wake
   it: reachable again within 10 s without touching anything. Close the Mac's lid mid-answer and
   open it: the link comes back; the stopped answer shows as stopped.
8. **H-8 Stop and Remove.** *Stop* on the PC's bar mid-answer: the Mac shows "stopped sharing";
   the PC's switch is off. Switch on again, then *Remove* the Mac on the PC and send from the Mac:
   "removed this computer". Pairing again works.
9. **H-9 Hotspot.** Mac on the phone hotspot, PC on home WiFi: "can't be reached", and harnessUI
   opens no connection to any internet address (Activity Monitor → Network on the Mac, Resource
   Monitor → Network on the PC). If both already run Tailscale, repeat with it on and note
   whether it worked and how fast.
10. **H-10 Failure help.** (a) PC network set to Public, sharing off and on: the Public-network
    text with its steps. (b) Mac: harnessUI off in Privacy & Security → Local Network: the Local
    Network text and *Open System Settings*. (c) A VPN on the Mac: "can't be reached" with the VPN
    line.

Also the owner's: answer OD-11a (and, if wanted, OD-11d, OD-11i, OD-11j); decide on the 24-hour
limit for this item; merge CN1.17's CI draft PR after the release PR (section 12); after these
checks, have the CHANGELOG's "Not tried on two real computers yet." bullet rewritten to say what
H-1 to H-10 showed (section 1, Known limits); press release only after all of that.

## 9. Today's code (checked at 18d896e) and where the kit is out of date

Checked and matching the kit: proxy.rs :86 (`AUDIT_SERVER`), :88 (32 MiB body), :117/:119 (no
model, loading), :142 (`Api::from_path`), :429 (`rebuild_request`, which drops
`chat_template_kwargs`; test at :2364), :300 (`check_target`), :323 (`constant_time_eq`), :340
(`key_matches`), :1314 (`Deps`), :1372 (`bind` on 127.0.0.1 only), :1400 (`serve`), :1445
(`accept_loop`), :1506 (`handle`), :1554 (`ModelMoved`), :1956 (`audit_entry`); share/mod.rs :43
(`shareWithApps`), :49 (`PORT_RANGE`), :320 (`deps`), :620 (`start_saved`); state.rs :44
(`BusyKind`: ChatTurn, ModelCheck, OtherApp), :56 (`BusyCounter`), :114; dto.rs :402, :420, :449;
providers.rs :14, :29, :156, :168, :291, :317; models_cmd.rs :141, :537, :564;
mic_permission.rs:23 (camera answers `Default`, :36); lib.rs :142 (`generate_handler!`), :656
(`share::start_saved`), :761 (`RunEvent::Exit`), :842 (the permission handler); commands.rs :41
(`only_main_window`), :141 (`commands_list_matches_capabilities`); dictate/commands.rs:105 (raw
body); talk.ts:312 (any model reference counts, so Talk needs no change); launch.rs :57
(`harnessui-local`), :466 (`-np`); secrets.rs :61, :159 (256-byte key limit); config.rs :88;
audit.rs:376; tauri.conf.json :59 (CSP with Trusted Types and no wasm), :103 (ad-hoc signing);
Cargo.lock has ring 0.17.14, rustls 0.23.46, data-encoding 2.11.1, zeroize 1.9.1 and gethostname
1.1.0, and none of iroh, quinn, mdns-sd, spake2, hkdf, hmac, qrcode, rqrr, keepawake or
aws-lc-rs; deny.toml checks the Windows and both Mac graphs and allows MIT, Apache-2.0 and ISC.

Where the kit is out of date or wrong, and what this plan does instead:

1. **Release and folders**: the kit says 0.6.0 and docs/dev/0.6.0/connect-design.md. Everything
   here is 0.5.0; the design is this file and CN1.0's docs/dev/0.5.0/cn1.0-design.md.
2. **Retries and words**: the kit says the 429's `Retry-After` is honoured by `retry_delay` and
   that a send to a host with no model shows the proxy's own words. Neither is true for a Generic
   provider today (client.rs:564; error.rs:104, :115, :160). Section 3.8 and CN1.8c.
3. **Entitlements**: the kit says the hardened runtime comes only with a real signing identity.
   A11 found the ad-hoc build already has it, so the camera key is needed on every Mac build;
   entitlements.plist is not on 18d896e yet (A11 creates it). CN1.14 depends on A11.
4. **hyper**: src-tauri's hyper has only the server features (src-tauri/Cargo.toml:73); the tunnel
   needs the client feature (CN1.1 adds it, CN1.8a uses it).
5. **Endpoints commands**: `list_providers`, `save_provider` and `delete_provider`
   (providers.rs:327, :338, :421) have no guard for a computer row (CN1.8b adds one).
6. **Missing owners**: no kit task builds `ConnectState`, bridge.rs or audit.rs, yet CN1.8a's
   end-to-end test needs the host's bridge. New task CN1.7b. No kit task saves a pairing safely
   or cleans up after a crash; new task CN1.8d. No kit task makes the chat show a computer's
   failures plainly; new task CN1.8c.
7. **Keychain listing**: the keychain store cannot list entries (secrets.rs:61), so orphans can
   only be found from a settings record (section 3.9).
8. **Words**: `unreachableNext` tells the user to press "Try again", but the chat's button under a
   failed reply is "Regenerate" (words.ts:2015; turns.rs:2167 says "regenerate"). CN1.15 uses the
   real name. `BUSY_QUESTIONS` is at words.ts:710, not :708.
9. **Opener scope**: the kit's *Open System Settings* button needs the Local Network pane in the
   opener's scope, which a test holds to exactly two panes today (CN1.14).
10. **Other areas not merged yet**: B15's src/components/settings/sections.ts, B11's `MODEL_MENU`,
    E6.1's crates/net and E6.4's contacts page do not exist on 18d896e. Section 13 says what each
    task does if one is missing.
11. **Tests and spawning**: the kit's builder checks include running the real app; on this Mac
    that is not allowed (section 6.1). check-spawn.sh also forbids spawning in tests, so the
    two-process check is an example binary run by hand.
12. **CN1.9's size**: the kit calls it S; 17 commands in nine places each, three events, two
    contract halves and the store is honestly M.
13. **Pair keys**: the kit's CN1.2 owned `save_pair_key`, `load_pair_key`, `delete_pair_key` and
    the test `pair_keys_are_saved_and_deleted_by_device`. Here saving and deleting are in CN1.8d
    (with the pending record), and reading them back at endpoint start, with its own test, is in
    CN1.7b (section 3.6).
13. **Checks list**: the kit says clippy "with Rust 1.100"; the overview's Appendix and plan.md
    say rustup stable, as CI does. The kit's place list for a command has six places; the project
    rule has nine (with `only_main_window`, ipc.test.ts and the preview mock).
14. **CN1.19 with the second review off**: START-HERE sets `SECOND REVIEW BY OPUS MAX: off`, so
    the T2 reviewer does the line-by-line security read; CN1.19 prepares the checklist record and
    fills gaps.
15. **B15 is four tasks**: the kit says CN1.10 waits for "B15". In screens.json that is B15.1 to
    B15.4. B15.1 makes sections.ts (with `matchSections`), B15.2 follows it, and B15.3 is the last
    one that edits SettingsDialog.tsx, so CN1.10 depends on B15.3.
16. **Digest versions**: Cargo.toml:101 pins sha2 0.11, while Cargo.lock already holds sha2 0.10.9
    and 0.11.1 (digest 0.10.7 and 0.11.3) through other crates, and deny.toml:43 allows multiple
    versions. CN1.0 picks hmac and hkdf on digest 0.11, so the HKDF and HMAC calls take the
    workspace sha2 types, and writes down what spake2 0.4 brings inside. CN1.1 records
    `cargo tree -d` for these crates.
17. **Known limits and CI**: the kit's last Known limit says Connect was tested on CI. Here the
    namespace job is its own draft PR (CN1.17-ci), and its first run comes after the owner merges
    it, so the CHANGELOG says it hasn't run yet (section 1). The unreleased 0.5.0 section of
    CHANGELOG.md already has a *Known limits* heading (CHANGELOG.md:13), which the new bullets
    join.
18. **build-kit/ in the lanes**: build-kit/ is excluded from git, so it is not in the lane
    worktrees. Scopes that need the kit give its absolute path and line numbers.

## 10. Tasks, estimates and the skip decision

Anchors: T1 S 1 h; T2 S 1.5 h; T2 M 2.5 h; T3 S 2 h (no anchor given: between T2 S and T3 M,
the way T2 S sits below T2 M); T3 M 3 h; T4 S 3 h; T4 M 4.5 h; a design task 2.5 h (CN1.0, which
the kit calls "Design and plan", writes only its design file, so it takes that anchor whatever
its tier). No task is bigger than M, so nothing needed splitting for size. CN1.7b, CN1.8c and
CN1.8d are new pieces of work the kit left without an owner (section 9, item 6), and CN1.16 is
split by tier as the kit itself says (T1 for the user docs, T2 for the rest). CN1.3 is M, not
the kit's S: with the QR drawing and reading added it carries four modules and 15 tests.

| Order | Id | Title | Tier | Agent | Effort | Hours | Depends on |
|---|---|---|---|---|---|---|---|
| 1000 | CN1.0 | Pin the crates and check every library name (DESIGN ONLY) | T4 | critical-builder | S | 2.5 | none |
| 1001 | CN1.15 | The Connect words | T1 | small-task | S | 1 | CN1.0 |
| 1002 | CN1.1 | Build spike: the crate compiles everywhere | T3 | heavy-builder | S | 2 | CN1.0 |
| 1003 | CN1.7 | The share proxy serves paired computers | T4 | critical-builder | M | 4.5 | CN1.1 |
| 1004 | CN1.2 | Identity and storage | T4 | critical-builder | S | 3 | CN1.1 |
| 1005 | CN1.3 | QR text, six digits, check code, QR draw and read | T4 | critical-builder | M | 4.5 | CN1.2 |
| 1006 | CN1.4 | Pairing and SPAKE2 | T4 | critical-builder | M | 4.5 | CN1.3 |
| 1007 | CN1.5 | Endpoint, gatekeeper, private discovery | T4 | critical-builder | M | 4.5 | CN1.4 |
| 1008 | CN1.6 | The link | T4 | critical-builder | M | 4.5 | CN1.5 |
| 1009 | CN1.7b | Host bridge, Connect state, start/stop, session audit | T4 | critical-builder | M | 4.5 | CN1.6, CN1.7, CN1.15 |
| 1010 | CN1.8a | The guest's loopback tunnel | T4 | critical-builder | S | 3 | CN1.7b |
| 1011 | CN1.8b | The "computer" provider, options and marks | T3 | heavy-builder | M | 3 | CN1.8a |
| 1012 | CN1.8c | A computer's failures read plainly in the chat | T3 | heavy-builder | M | 3 | CN1.8b, CN1.15 (+ A3.1) |
| 1013 | CN1.8d | Save a pairing and remove a computer safely | T4 | critical-builder | S | 3 | CN1.8b |
| 1014 | CN1.9 | Commands, events, store and contract | T2 | builder | M | 2.5 | CN1.8c, CN1.8d, CN1.15 |
| 1015 | CN1.10 | Settings → My computers | T2 | builder | M | 2.5 | CN1.9 (+ B15.3) |
| 1016 | CN1.11a | The pairing dialogs | T2 | builder | M | 2.5 | CN1.9 |
| 1017 | CN1.11b | Camera permission and reading the QR | T4 | critical-builder | S | 3 | CN1.9 |
| 1018 | CN1.12 | Menu group, chip, bar, Used by, busy question | T2 | builder | M | 2.5 | CN1.9, CN1.11a (+ B11.1) |
| 1019 | CN1.14 | macOS and Windows | T3 | heavy-builder | M | 3 | CN1.10 (+ A11) |
| 1020 | CN1.13 | Load a model on the other computer | T3 | heavy-builder | M | 3 | CN1.12, CN1.14 |
| 1021 | CN1.17 | Integration, failure and stays-home tests | T3 | heavy-builder | M | 3 | CN1.13 |
| 1022 | CN1.17-ci | CI step in a network namespace (draft PR) | T2 | builder | S | 1.5 | CN1.17 |
| 1023 | CN1.16a | README and CHANGELOG | T1 | small-task | S | 1 | CN1.17 |
| 1024 | CN1.16b | ARCHITECTURE, SECURITY, SPEC, net reason, docs test | T2 | builder | M | 2.5 | CN1.17, CN1.11b (+ E6.6, E6.1, E6.4) |
| 1025 | CN1.18 | Screenshots pass | T2 | builder | S | 1.5 | CN1.16a, CN1.16b |
| 1026 | CN1.19 | Security checklist record and fixes | T4 | critical-builder | M | 4.5 | CN1.18 |

CN1.20 (the owner's test and release) is not a task: its steps are section 8. CN1.17-ci is its
own item (section 12) and is not in CONNECT P1's chain. Its own size is under the limit, but it
depends on CN1.17, so it is not built while CONNECT P1 is skipped: an unmet `depends_on` blocks
it.

Why the tasks are chained where the kit runs them side by side: two tasks that edit the same
file that is not on the shared list are chained.

- CN1.7 → CN1.7b: CN1.7b calls the proxy's new peer entry.
- CN1.8b → CN1.8c (both edit src-tauri/src/providers.rs) and CN1.8b → CN1.8d (both edit
  src-tauri/src/connect/provider.rs and mod.rs). CN1.8c and CN1.8d share no file, so they run
  side by side.
- CN1.10 → CN1.14: CN1.14 adds the blocked line and its button to MyComputers.tsx.
- CN1.11a → CN1.12: both mount something in src/App.tsx.
- CN1.12 → CN1.13 and CN1.14 → CN1.13 (the kit's order line): CN1.13 edits ModelPicker.tsx and
  UsingBar.tsx after CN1.12, and src-tauri/src/connect/mod.rs after CN1.14.
- CN1.11a and CN1.11b run side by side: the webview's camera code (ScanCamera.tsx) is CN1.11a's,
  the permission and decoding (mic_permission.rs, scan.rs) are CN1.11b's.
- src/store/connect.ts is CN1.9's alone, and the pairing dialog opens through the store, so
  CN1.10, CN1.11a and CN1.11b need no file of each other's.
- Cargo.toml and Cargo.lock are changed only by CN1.1.

**The longest chain**: CN1.0 (2.5) → CN1.1 (2) → CN1.2 (3) → CN1.3 (4.5) → CN1.4 (4.5) →
CN1.5 (4.5) → CN1.6 (4.5) → CN1.7b (4.5) → CN1.8a (3) → CN1.8b (3) → CN1.8c (3; CN1.8d is as
long) → CN1.9 (2.5) → CN1.10 (2.5) → CN1.14 (3) → CN1.13 (3) → CN1.17 (3) → CN1.16b (2.5) →
CN1.18 (1.5) → CN1.19 (4.5) = **61.5 h**; item time 61.5 × 1.2 = **73.8 h**. The next longest
chains go through CN1.11a and CN1.12 (61.0 h) and through CN1.16a (60.0 h). Outside dependencies
(B15.3, B11.1, A3.1, A11, E6.6, E6.1, E6.4) are not counted. Without the three tasks this plan
added (CN1.7b, CN1.8c, CN1.8d), the chain would still be 54.0 h (64.8 h with the factor), so the
decision does not hang on them. Sum of all 26 tasks: 79.0 helper-hours.

**Decision: skip.** CONNECT P1 is over 24 hours (estimate 73.8 h): `skip_over_24h` is true and
every task has `build_now: false` with that reason; every task also waits for OD-11a. Nothing was
shaved to fit and nothing padded.

## 11. C4

C4 ("Use the PC's graphics card from the MacBook, over the home network") is replaced entirely by
CONNECT; its entry in build-kit/sections/C1-big-features.md only points there. It has no tasks.
It is delivered by CONNECT P1, so it is skipped with it and waits for OD-11a.

## 12. CN1.17's CI step (draft PR from main)

- **What**: one step in the `checks` job of .github/workflows/ci.yml, right after "Workspace
  tests" (:126-129): build the connect crate's tests outside, then run all of them (the
  loopback and failure tests and the ignored multicast ones) inside a Linux network namespace that
  has only `lo` (up, with multicast on). It
  proves Connect needs no outside network (CONNECT 6.3 item 2).
- **How it must be written**: guard the step with `hashFiles('crates/connect/Cargo.toml') != ''`
  so it does nothing on main until the release adds the crate; compile first
  (`cargo test -p connect --no-run`); inside the namespace run as the runner user,
  with the runner's PATH, HOME, CARGO_HOME and RUSTUP_HOME passed in (sudo resets PATH) and
  `--offline`, so nothing is fetched; `ip link set lo up` and `ip link set lo multicast on` happen
  as root inside the namespace first. A sketch the builder checks line by line:

  ```yaml
  - name: Connect works with no network but loopback
    if: hashFiles('crates/connect/Cargo.toml') != ''
    run: |
      cargo test -p connect --no-run
      sudo unshare -n -- sh -c 'ip link set lo up && ip link set lo multicast on && ip route add 224.0.0.0/4 dev lo && exec runuser -u "$1" -- env PATH="$2" HOME="$3" CARGO_HOME="$4" RUSTUP_HOME="$5" cargo test -p connect --offline -- --include-ignored' \
        sh "$(id -un)" "$PATH" "$HOME" "${CARGO_HOME:-$HOME/.cargo}" "${RUSTUP_HOME:-$HOME/.rustup}"
  ```

  If the job sets `CARGO_TARGET_DIR` or `RUSTFLAGS`, they are passed the same way, or the inner
  run rebuilds (and, offline, may fail). The multicast route is needed because a fresh namespace
  has no route for 224.0.0.0/4; and if the pinned mdns-sd skips loopback interfaces by default,
  the ignored tests switch loopback on themselves (CN1.0 names the call, CN1.5 uses it).
- **Tests first**: scripts/docs_test.py class `CiRunsConnectOffline` with
  `test_ci_runs_connect_loopback_in_a_namespace` (the step sits in job `checks` after "Workspace
  tests" and holds `unshare -n`, `ip link set lo up`, `ip link set lo multicast on`, `--offline`
  and `--include-ignored`), `test_the_step_is_guarded_by_the_crate` and
  `test_the_tests_are_built_before_the_namespace`; see them fail, then write the step. (F5.1 sets
  the precedent of a docs test on its CI branch.)
- **Where**: its own branch `claude/0.5.0-ci-connect` from main and its own draft PR, never on the
  release branch (workflow files are the owner's, F5). The PR text gives the cost: about one more
  runner minute per CI run (the test build is already in the cache from the workspace step), no
  secrets, no new permissions. F5.1's CI branch is also cut from main and also adds a class to
  scripts/docs_test.py, so the PR text says that whichever of the two merges second needs a small
  conflict fix there.
- **Checks**: this Mac cannot run `unshare`, so the builder checks the YAML parses and the shell
  line by reading; a T4 read of the workflow change follows. Because of the guard the step cannot
  run on its own PR; its first real run is after the owner merges it following the release PR.
- **Gate**: waits for OD-11a and for CONNECT P1. Its own item time is 1.5 h × 1.2 = 1.8 h, so
  `skip_over_24h` is false. But it depends on CN1.17, which sits in the skipped item, so it is
  **not built in this release**. An unmet `depends_on` blocks it, and the report lists it as not
  built together with CONNECT P1. With OD-45 unanswered, no other optional job is added.

## 13. Other areas this depends on

- **B15.3** (Settings sections; screens.json): CN1.10 depends on B15.3, the last B15 task that
  edits SettingsDialog.tsx. B15.3 follows B15.2, which follows B15.1 (sections.ts with
  `matchSections`), so that one id covers both files. CN1.10 adds `myComputers` to
  `SETTINGS_SECTIONS` in src/components/settings/sections.ts after Other apps, and raises B15's
  page-count tests by one from whatever they are when CN1.10 starts. The kit's rule: if B15.3
  has not merged, CN1.10 stops, says so, and waits. If B15 turns out not to be in this release at
  all, the main session decides with the owner whether CN1.10 adds the tab the way
  SettingsDialog.tsx does today (tabs at :730-746, Other apps at :733, its content at :752). The
  builder does not choose that alone.
- **B11.1** (`MODEL_MENU` group names): CN1.12 adds `MODEL_MENU.myComputers` and puts the group
  second. If B11.1 is not in the release, CN1.12 puts the group between the local options and the
  "Endpoints" label (ModelPicker.tsx:223) and says so.
- **E6.1** (crates/net `Reason` and its 13.6 test) and **E6.4** (`NETWORK_CONTACTS.reason`):
  CN1.16b adds `Reason::MyComputers` and its contacts line; if either is missing it skips that
  step and says so in the PR (the kit's own rule).
- **D3.2a** (the engine area's idle unload timer, not a dependency): it touches the timer inside
  `RuntimeManager::endpoint()`, which the share proxy calls for every request
  (src-tauri/src/share/mod.rs:202), so a paired computer's request counts as use with no change.
  Its busy check must also count `paired_computers` (CN1.7 adds it beside `other_apps`); whichever
  of D3.2a and CN1.7 lands second wires that in.
- **D3.3 and D3.4** (the engine area's saved working memory, OD-13b, not a dependency): they must
  treat a paired computer's requests like other apps' and never write their working memory to the
  host's disk, so the guest's messages stay in the host's memory only.
- **The other Connect plan** (.cache/added/connect-later.json) depends on CN1.1, CN1.6, CN1.9,
  CN1.10, CN1.11a, CN1.15, CN1.16a, CN1.16b and CN1.19. Every one of these ids is still in this
  plan, and its CN2.12 already names both halves of the split CN1.16 (CN1.16a for README and
  CHANGELOG, CN1.16b for ARCHITECTURE, SECURITY, SPEC and the network reason).
- **A11** (this release): creates src-tauri/entitlements.plist and the `MacEntitlements` docs test
  that CN1.14 widens.
- **A3.1 and A3.2** (this release): A3.1's `cut_off` code is what CN1.8c keeps for a computer
  chat while it swaps in the "switched model" and "stopped sharing" sentences, so CN1.8c depends on
  A3.1; A3.2's Continue button then shows under those replies with no Connect change.
- **E6.6** (this release): corrects ARCHITECTURE 13.6 before CN1.16b adds the Connect row.
- **F4 / OD-2**: a fixed Mac certificate makes the Local Network and camera grants survive
  updates; advised before shipping Connect on the Mac, not blocking.
- **F5**: CN1.17's CI step is a workflow draft the owner merges.
- **Same files as other areas' tasks**: several Connect tasks edit files that other areas' tasks
  also edit. E6.2d edits crates/agent/src/client.rs and providers.rs (as do CN1.8b and CN1.8c).
  E6.2a edits share/proxy.rs (CN1.7). A7.1 edits turns.rs, state.rs and providers.rs (CN1.7,
  CN1.8b, CN1.8c). B11.2 and B11.3 edit ModelPicker.tsx, models_cmd.rs and model_options.rs
  (CN1.8b, CN1.12, CN1.13). B16.2 and B16.3 edit Endpoints.tsx, OtherApps.tsx and
  SettingsDialog.tsx (CN1.8b, CN1.10). CN1.16b's edits of SECURITY.md, docs/SPEC.md and
  e2e/preview/README.md overlap too. These are not chained here, because files like ChatView.tsx
  and SettingsDialog.tsx are shared with many tasks. The main session orders them when it hands
  out lanes, as the other plans also leave it.
