# Connect, parts 2 to 4, added to 0.5.0

Away from home through a relay (CONNECT part 2), Studio and Voice over the link (CONNECT part 3),
and chats on both computers (C20, which is CONNECT part 4).

Design notes by critical-builder (T4, DESIGN ONLY) for the 0.5.0 plan. They are the design the kit
asks for in its design-only steps CN2.0 and CN3.0, and a short design for C20.1. No product code
was written. The task list with the same ids is `.cache/added/connect-later.json`.

Sources: the owner's build kit (its Connect plan, sections 3 to 6, 8.2 to 8.4, 9 and 10; item
C20; and the decisions table, rows OD-11a to OD-11j), the 0.5.0 plan and design
(`docs/dev/0.5.0/plan.md`, `docs/dev/0.5.0/design.md`), and the code as it is on
`claude/0.5.0-plan` today. "Connect plan 4.3" below means section 4.3 of the kit's Connect plan; the
kit is kept outside the repository, so these notes repeat in their own words whatever a builder
needs from it. Every "today" line cites the file and line it was read from.

The task list keeps, for each task, the kit's own release label in `kit_release` (for example
`0.7.0`), only so a reader can find the task in the kit. Every task in this file is planned for
0.5.0.

---

## 1. How these parts fit 0.5.0

- The owner chose to ship the whole kit as one release. Parts 2, 3 and 4 are planned inside 0.5.0,
  on `claude/0.5.0`, under the global rules of `docs/dev/0.5.0/plan.md` ("Global constraints"):
  task-id commits, words in `src/lib/words.ts` in blocks commented `[0.5.0 <id>]`, the places every
  new command goes, screenshots at three sizes in light and dark with `--strict`, and never running
  the dev app against the installed app's data folder.
- All three parts stand on CONNECT part 1, the kit's CN1.0 to CN1.20, planned by the connect-p1
  area under the kit's ids. Part 1 makes the crate `crates/connect` (identity, payload, code, sas,
  pake, protocol, pairing, endpoint with the Gatekeeper, discovery, link, route, limits), the app
  module `src-tauri/src/connect/` (commands, bridge, tunnel, provider, audit, awake, scan, contract
  tests), the screens `src/components/settings/MyComputers.tsx`,
  `src/components/connect/PairDialog.tsx`, `UsingBar.tsx`, `ComputerChip.tsx`, the store
  `src/store/connect.ts` and the contract `src/components/connect/contract.json` (Connect plan 4.1
  and 4.13). None of this exists today: the workspace members are Cargo.toml:3-18 with no connect
  crate, and `src/components/` has no `connect` folder. Each task below names the CN1 tasks it
  needs.
- **The first gate is OD-11a, and a yes on it alone builds nothing.** OD-11a's safe default is "Not
  built" (the decisions table, row OD-11a), so part 1 is not built without the owner's yes. Part 1
  is also over the owner's 24-hour limit: the connect-p1 area estimates it at 72 h (a 60 h chain ×
  1.2) and skips it even with a yes on OD-11a, unless the owner lifts the limit for it
  (`docs/dev/0.5.0/added/connect-p1.md`, its skip decision). Every task here needs part 1's code,
  so parts 2, 3 and 4 need both answers: OD-11a = yes, and the owner's word to build part 1 past
  the limit. Every task is planned in full with `build_now` false and an `owner_wait` that names
  both. Once part 1 has merged, parts 2 and 3 can be built under the safe defaults below without
  another question, except the two tasks that wait for OD-11f.

## 2. The gates in one table

| Part | Built under the safe defaults (after OD-11a = yes and part 1 merged) | Waits for another owner yes | Not built under the safe defaults | Item time | Over 24 h? |
|---|---|---|---|---|---|
| 2. Relay | The relay setting (off by default; n0's free public relay in one region the person picks, or the person's own relay), pairing when away (QR, Copy code, Paste), the relay guide, tests, docs, security sweep | none | CN2.6 router port (OD-11e), CN2.7 Cloudflare relay (OD-11b), CN2.9a and CN2.9 relay password (OD-11c), CN2.10 account service (OD-11c) | 18.6 h | no |
| 3. Media | The other computer as a Studio company; pictures and videos made on the other computer; read aloud with the other computer's voices | CN3.3 speech to text and CN3.11 own voices on the other computer (OD-11f) | none | 20.4 h under the safe defaults; 27.6 h with CN3.3 and CN3.11 | no under the safe defaults; with OD-11f yes, CN3.3 and CN3.11 also need the limit lifted |
| 4. Chat sync (C20) | nothing: OD-11g's safe default is no sync and nothing past the design | everything (OD-11g) | none | 29.4 h | **yes: skipped** |

Every row also waits for CONNECT part 1, which is skipped at 72 h unless the owner lifts the
24-hour limit for it (section 1).

---

## 3. Part 2: away from home through a relay

### 3.1 What the person gets

- In Settings → My computers, a block **Use from anywhere**, off until the person switches it on.
  Switching it on means choosing one relay: n0's free public relay, in one region the person picks,
  or **My own relay**, by its `https://` address. Before the first switch-on, a short notice says
  what a relay can see and what it cannot.
- With it on on both computers, the MacBook on a phone hotspot or in a café uses the PC's models as
  it does at home. The chat chip says whether the link goes straight over the internet or through
  the relay (part 1 already has these route words).
- **Pairing when away.** The QR picture also carries the host's relay address, so scanning works
  when the two computers are on different networks. The host gets **Copy code**; the guest gets a
  **Paste the code instead** tab, for computers that are not side by side. Typing the six numbers
  still needs the same network, and the dialog says so.
- An own-relay owner gets `docs/relay-guide.md` and sees **This computer's id** with a Copy button,
  to put on the relay's list of allowed computers.

### 3.2 Today

- There is no relay code and no connect code (Cargo.toml:3-18). Part 1's design builds the endpoint
  with `presets::Minimal` and `RelayMode::Disabled` (Connect plan 3.3), and its QR decoder refuses
  flag bit 0, which is kept for a relay address (Connect plan 4.3).
- The webview can already write text to the clipboard: the plugin is set up at
  src-tauri/src/lib.rs:120 and allowed at src-tauri/capabilities/main.json:27 (write only); the
  chat copies with `writeText` (src/components/MessageItem.tsx:218, src/components/Markdown.tsx:93).
  No clipboard read permission exists, and this part needs none.
- The kept QUIC port follows the sharing port's range (src-tauri/src/share/mod.rs:49).
- Part 1 (planned, not built) keeps `ConnectSettings` and each `DeviceEntry` in
  `src-tauri/src/connect/settings.rs` (its CN1.2), caps `connect_pair_with_qr { text }` at 300
  characters (its CN1.9, in `src-tauri/src/connect/commands.rs`), pins the refusal of flag bit 0
  with the test `relay_and_unknown_flag_bits_are_refused` (its CN1.3), and prints a device id as
  64 lower-case hex characters (its CN1.2).
- ARCHITECTURE.md 13.6 (:1352-1386) lists every outside contact; part 1 adds a row for My computers
  on the home network (the kit's CN1.16, built by the connect-p1 area as CN1.16b). A relay is a new
  outside host, so it gets its own row, and the kit's rule (every row of 13.6 has a matching
  reason) then asks for a `Reason` in `crates/net` (E6.1) and a row on E6.4's contacts page (see
  [design.md, "E6.6. ARCHITECTURE.md 13.6 claims one network module"](../design.md)).
- New commands are checked by `commands_list_matches_capabilities` (src-tauri/src/commands.rs:141);
  handlers start with `only_main_window` (src-tauri/src/commands.rs:41) and are listed in
  `generate_handler!` (src-tauri/src/lib.rs:142).

### 3.3 The relay choice

Saved as one new field of part 1's `connectSettings` (Connect plan 4.2), in part 1's
`src-tauri/src/connect/settings.rs` (CN2.1):

```json
"relay": { "kind": "off", "region": null, "url": null }
```

- `kind` is `off`, `n0` or `own`. A missing field reads as off. A kind this build does not know
  also reads as off, so a file written by a newer build never switches a relay on by surprise.
- **n0.** Exactly one region: `use1`, `usw1`, `euc1` or `aps1`. No region is chosen for the person:
  picking the nearest would mean contacting all four to measure them. The address for each region
  is taken from the pinned iroh's own list of default relays, never typed in by us; the same hosts
  are written in ARCHITECTURE.md 13.6, and a test compares the two.
- **own.** The address must start with `https://`, be at most 100 bytes (it has to fit in the QR),
  name a server by DNS name (no IP address, no `user:password@`, no path other than `/`, no query,
  no fragment; a port is fine). Checked in Rust (`crates/connect/src/relay.rs`, new) and again in
  the webview field so the person sees the problem at once.
- **What it builds.** A `RelayMap` with exactly one entry, `RelayMode::Custom(map)`, QUIC address
  discovery on (the relay tells each computer its own public address), and still
  `presets::Minimal`: no pkarr, no DNS publishing, no n0 address lookup.
- **One relay, the one the person chose.** Each computer tells its paired computers its relay over
  the link (part 1's `Status` message gains `relay`, which Connect plan 4.6 already reserves), and
  remembers theirs in `connectDevices[].relay` (string or null; missing reads as null). When a
  paired computer's relay differs, My computers offers to use that one too, and nothing changes
  until the person says yes. Until then the link to that computer uses direct paths only. If the
  pinned iroh would dial a peer through a relay that is not in our map, CN2.1 removes that relay
  from the peer's address before dialling.
- **When the relay is contacted.** Only while part 1's endpoint runs (sharing is on, or this
  computer is using a paired one) and the choice is not off. Switching it off, stopping sharing,
  part 1's auto-stop, or quitting ends the relay connection.
- **Changing it.** Check, save, then rebuild the endpoint with the new relay mode; paired links come
  back through part 1's reconnecting (Connect plan 4.9). CN2.1's first step checks whether the pinned
  iroh can swap the relay map without a rebuild, and uses that if it can. A rebuild that fails shows
  the reason and keeps the choice, so the person can switch it off.
- **Its state.** `ConnectStatus.relay = { kind, region, url, state, failure }` with `state` one of
  `off`, `connecting`, `ready`, `failed`, read from the endpoint's home relay state (the kit names
  `Endpoint::home_relay_status`; CN2.1 confirms the name at the pinned version). `failure` is one of
  `relay_unreachable`, `relay_refused` (the relay's list does not hold this computer),
  `relay_certificate`, `relay_bad_address`.
- **This computer's id.** `ConnectStatus.thisId`: part 1's `DeviceId` as text, 64 lower-case hex
  characters (the form part 1's test `a_device_id_prints_as_64_hex_and_its_short_form_as_8`
  pins). CN2.1 confirms in the pinned iroh that its `Display` of an endpoint id is the same string
  and that an iroh-relay allow list takes it. It is public; it is shown only so the person can copy
  it to their relay.

### 3.4 Pairing when away

- **The QR text** sets flag bit 0 when this computer's relay is not off, and the address follows
  the address list (layout in Connect plan 4.3). The decoder now accepts bit 0 with an `https://`
  address of at most 100 bytes; every other refusal stays. To keep the picture easy for a webcam,
  the host adds addresses (IPv4 first) only while the text stays within 311 characters, which is a
  QR version 10 at level M in alphanumeric mode. The code never holds a public address, as in part 1.
- **Two part 1 tests change on purpose** (CN2.2), because the design changes what they check, and
  neither gets looser: CN1.3's `relay_and_unknown_flag_bits_are_refused` becomes
  `unknown_flag_bits_are_refused_and_a_relay_needs_an_https_address` (every other bit is still
  refused), and CN1.9's `arguments_over_their_limits_are_refused` uses the new cap `QR_TEXT_MAX`
  (311 characters are taken, 312 are refused). Part 1's own CN1.11b changed an existing test the
  same way when its design changed what the test checks.
- **Scan or paste.** The guest reads the text and dials the host's id through the relay named in
  it, plus any addresses. A guest whose relay is off, or set to another relay, never dials through
  the code's relay silently: the dialog asks first (with the relay notice if it was never shown).
  On yes it saves that relay as its own choice (an n0 address becomes `n0` with that region,
  anything else becomes `own`) and pairs. `PairResultDto` gains the reason `relay_needed` and the
  field `relay` for that question.
- **Copy code (host).** `PairWindowDto` gains `text`: the same `HUI1-` text the picture holds. The
  webview copies it with the clipboard write it already has; nothing new in Rust. The text works
  once, for five minutes, and pairing still needs the host's **Pair** press after both screens show
  the same check code (Connect plan 4.4).
- **Paste the code instead (guest).** One text field and **Pair**, calling part 1's
  `connect_pair_with_qr { text }`, whose cap moves from part 1's 300 characters to `QR_TEXT_MAX`
  so a code with a relay address fits. Text that does not decode says it is not a harnessUI code;
  expired and already used keep part 1's words. The field is emptied when the dialog closes or the
  tab changes; the text is never saved and never logged.
- **Typed numbers.** When no nearby computer shows up, the tab says this way works only on the same
  network and points to the picture or Copy code.
- **Own relay reminder.** Before a code is shown (host) or scanned or pasted (guest), the dialog
  reminds an own-relay owner to put this computer's id on the relay's list, with the id and Copy.

### 3.5 Commands and data

| Change | Where |
|---|---|
| New command `set_connect_relay { kind, region?, url? } → ConnectStatus` | all places: handler in `src-tauri/src/connect/commands.rs` with `only_main_window`, `src-tauri/commands.list`, `allow-set-connect-relay` in `src-tauri/capabilities/main.json`, `generate_handler!`, `src/lib/ipc.ts`, `src/lib/types.ts`, a case in `src/lib/ipc.test.ts`, `e2e/preview/mock/ipc.ts`, `src/components/connect/contract.json` (and part 1's `src-tauri/src/connect/contract_tests.rs`) |
| `ConnectStatus` gains `relay` and `thisId`; each device gains `relay` | dto, types, mock, contract |
| `PairWindowDto` gains `text`; `PairResultDto` gains reason `relay_needed` and `relay` | dto, types, mock, contract |
| Link `Status` gains `relay` | `crates/connect/src/protocol.rs` |
| QR flag bit 0 and the address | `crates/connect/src/payload.rs` |
| Relay choice, checks, map, stripping other relays from peer addresses | `crates/connect/src/relay.rs` (new), `endpoint.rs`, `link.rs` |
| `RELAY_URL_MAX = 100`, `QR_TEXT_MAX = 311` | `crates/connect/src/limits.rs` |
| The relay saved in `connectSettings` and in each `connectDevices` entry | `src-tauri/src/connect/settings.rs` (CN2.1) |
| `connect_pair_with_qr { text }` cap 300 → `QR_TEXT_MAX` | `src-tauri/src/connect/commands.rs` (CN2.2) |
| Each start or rebuild with a relay noted through E6's `note_outside` | `src-tauri/src/connect/mod.rs` (CN2.12) |

No schema step. No new keychain item (a relay password is CN2.9, not built). If part 1's docs
check (CN1.16b's `test_limits_match_limits_rs`) reads `limits.rs` both ways, each new limit also
gets its row in ARCHITECTURE.md's Connect limits table, in the task that adds the limit.

### 3.6 Screens and words

- **My computers**, under the sharing switch: the Use from anywhere switch; a choice of n0 (with a
  region list and nothing pre-chosen) or My own relay (with an address field); a state line
  (connecting, ready from anywhere, can't reach the relay, refused, certificate problem); This
  computer's id with Copy. The first switch-on opens the relay notice once, remembered as
  `connectRelayNoticeSeen` the way CN1.10 remembers its first notice.
- **Paired list**: under a computer whose relay differs, "Use the same relay as <name>?" with a
  button.
- **Pairing dialog, host**: Copy code under the picture, which says Copied for two seconds.
- **Pairing dialog, guest**: Scan, Type the numbers, Paste the code instead; the same-network line
  on the typed tab; the own-relay reminder with the id.
- **At 720×480**: the settings page scrolls and the block stacks in one column; the id is shown with
  its middle cut (first 8 and last 8 characters) and Copy copies all of it; the pairing dialog's
  body scrolls with the picture kept at 280 px at least (Connect plan 4.3) and the buttons in the
  footer.
- **Words**, in the `CONNECT` block of `src/lib/words.ts`, commented `[0.5.0 CN2.13]`. The kit
  lists most keys under CN2.1 and CN2.2 (Connect plan 8.2); CN2.13 takes those and adds these new
  ones, drafted here in plain words:
  - region names: "North America, east", "North America, west", "Europe", "Asia and Pacific";
    "Choose a region first."
  - "This computer's id", "Copy", "Copied"
  - "This code uses a relay this computer isn't set to use. Use the same relay?"
  - "Typing the numbers works only when both computers are on the same network. Away from home,
    scan the picture or paste the code."
  - "Connecting to the relay…"
  - "Your relay refused this computer. Put this computer's id on the relay's list, then try again."
  - "Your relay's certificate couldn't be checked. Check the relay's address."
  - "That isn't a relay address this app can use. It must start with https:// and name the
    server."
  - who runs the n0 relay (`n0Who`): "n0's relay is run by n0, the company that makes iroh, the
    connection library harnessUI uses. It passes your computers' messages along without being able
    to read them. It sees both computers' internet addresses and when they talk."
  - No "Ctrl+" anywhere.

### 3.7 How it keeps the app rules

- **Works offline.** Off by default; while off, nothing differs from part 1 (home network only).
  With it on and no internet, the home network still works and the relay line says so.
- **No account.** None. An own relay's list holds device ids, not people. A relay password (CN2.9)
  and an account service (CN2.10) stay not built (OD-11c).
- **No telemetry.** The relay sees addresses and timing only because the person switched it on
  after reading what it sees. Nothing else is sent. 13.6 gets the row, and each start of the
  endpoint with a relay is noted in E6's list of outside contacts (CN2.12).
- **Data stays on the computer.** Messages are encrypted end to end between the two computers (QUIC
  with TLS 1.3 and the keys pinned at pairing); the relay forwards packets it cannot read. Pairing
  codes hold no public address.
- **Secrets in the keychain.** No new secret. The device key and pair keys stay where part 1 put
  them. The pairing text is a one-time code and never logged.
- **Recordings.** Not touched.

### 3.8 Threats and failures

| # | Threat or failure | Answer | Test or reason |
|---|---|---|---|
| 1 | Someone on the café network tries to reach the computer through the relay path | The relay adds a path, not a door: the Gatekeeper admits only paired, allowed ids on every ALPN | `unpaired_endpoint_via_the_relay_is_refused` |
| 2 | The relay operator (n0, or whoever hosts the own relay) reads or changes traffic | Cannot: end-to-end encryption with pinned keys. It can see both public addresses, timing and size, and can drop packets; the notice and 13.6 say so | by design (iroh's QUIC and TLS); `a_relay_cannot_pair_as_the_host` |
| 3 | A relay answers with another key during pairing | The code pins the host's id, so the handshake fails | `a_relay_cannot_pair_as_the_host` |
| 4 | The pasted code is read by someone else (a chat app keeps it) | One use, five minutes; the host still presses Pair after both screens show the same check code; an attacker who uses it first burns it, and the real guest sees "already used" | `pair_by_pasted_code_through_a_test_relay`, `a_used_code_cannot_pair_twice_through_the_relay` |
| 5 | A paired computer pushes a relay address to steer this one | Only offered; nothing changes without a yes; the same checks as a typed address | `a_peer_relay_is_offered_never_adopted_silently` |
| 6 | The app contacts a relay the person did not choose | One-entry map; other relays removed from peer addresses; no pkarr | `n0_relay_uses_exactly_one_region`, `a_peer_on_another_relay_is_not_dialled_through_it`, `no_address_publishing_with_a_relay_either` |
| 7 | The relay is contacted while Connect is idle | Only while the endpoint runs | `the_relay_is_not_contacted_while_connect_is_off` (the test relay counts connections) |
| 8 | A home address leaks through a pasted code | No public address in the text | `the_code_never_holds_a_public_address` |
| 9 | A crafted own-relay address | Refused in Rust and in the field | `own_relay_needs_https`, `own_relay_url_refuses_userinfo_paths_queries_and_ip_literals`, `own_relay_field_refuses_http` |
| 10 | The pairing text or keys end up in a log | The text holds the one-time secret: never logged; part 1's `secrets_never_appear_in_logs_or_audit` is extended | `the_pairing_text_is_never_logged` |
| 11 | Crash halfway through changing the relay | One settings row, written at once; the next start applies what was saved; a failed rebuild reports and keeps the choice | `changing_the_relay_rebinds_and_paired_links_come_back`, `a_failed_relay_start_reports_and_keeps_the_choice` |
| 12 | An older build, or a file from a newer one | Missing field and unknown kind read as off; a decoder without part 2 refuses bit 0 and says it is not a harnessUI code | `an_unknown_relay_kind_reads_as_off` |
| 13 | A QR too dense for a webcam | Addresses dropped until the text fits 311 characters | `the_qr_text_with_a_relay_url_fits_version_10` |
| 14 | The relay goes down mid-answer | Falls back to a direct path if one exists, else part 1's "can't be reached" | `relay_going_down_mid_answer_falls_back_or_reports` |
| 15 | The own relay refuses this computer | Words with the reason and the id to add | `a_relay_that_refuses_our_id_is_reported_in_words` |
| 16 | The relay is contacted without showing on E6's list of outside contacts | Each start or rebuild of the endpoint with a relay is noted through `note_outside` just before the bind; with the relay off nothing is noted | `a_relay_start_is_noted_once_and_relay_off_notes_nothing` |

### 3.9 Owner decisions

| OD | Question (short) | Options | What this plan builds |
|---|---|---|---|
| OD-11a | May Connect listen on the home network while switched on? | yes / no | Nothing until yes: every task waits |
| (asked with OD-11a; not an OD) | May CONNECT part 1 go past the 24-hour limit? | yes / no | A yes on OD-11a alone builds nothing: part 1 is 72 h and skipped unless the owner lifts the limit for it, and parts 2 to 4 need part 1 |
| OD-11b | Which relay for use away from home? | none / n0's free public relay / own relay / Cloudflare account | The safe default given in the brief: ship with no relay switched on, and offer n0's (one region) and My own relay as choices. Cloudflare (CN2.7) not built |
| OD-11c | An account to find computers instead of pairing? | no / relay password / account service | No: CN2.9a, CN2.9 and CN2.10 not built |
| OD-11e | Ask the router to open a port? | yes / no | No: iroh's portmapper feature not compiled; CN2.6 not built |

OD-11b, OD-11c and OD-11e are asked from this table, with OD-11a, even though the tasks they would
unlock are listed as not built (section 6): a not-built task's gate kind says what the plan builds
today, not that the question is skipped. A yes moves the task into the build order of section 6.

Owner choices that are not ODs: which n0 region to use, and whether to rent a server for an own
relay (money; the guide explains it, the plan never does it).

### 3.10 Tests

Rust, in `crates/connect`, using iroh's local test relay (`iroh::test_utils::run_relay_server`,
feature `test-utils` in dev-dependencies only, so nothing leaves the machine):

- CN2.1: `relay_off_means_relay_mode_disabled`, `n0_relay_uses_exactly_one_region`,
  `own_relay_needs_https`, `own_relay_url_refuses_userinfo_paths_queries_and_ip_literals`,
  `an_unknown_relay_kind_reads_as_off`, `no_address_publishing_with_a_relay_either`,
  `route_is_relay_when_only_the_relay_path_exists`, `route_becomes_direct_after_holepunching`,
  `unpaired_endpoint_via_the_relay_is_refused`, `a_peer_relay_is_offered_never_adopted_silently`,
  `a_peer_on_another_relay_is_not_dialled_through_it`,
  `the_relay_is_not_contacted_while_connect_is_off`,
  `changing_the_relay_rebinds_and_paired_links_come_back`,
  `a_failed_relay_start_reports_and_keeps_the_choice`.
- CN2.2: `qr_payload_with_a_relay_url_round_trips`, `the_qr_text_with_a_relay_url_fits_version_10`,
  `the_code_never_holds_a_public_address`, `pair_by_qr_through_a_test_relay`,
  `pair_by_pasted_code_through_a_test_relay`, `a_pasted_code_that_is_not_ours_is_refused`,
  `a_relay_cannot_pair_as_the_host`, `a_guest_with_relay_off_asks_before_using_the_codes_relay`,
  `typed_pairing_explains_it_needs_the_same_network_when_none_found`,
  `unknown_flag_bits_are_refused_and_a_relay_needs_an_https_address` (replaces part 1's
  `relay_and_unknown_flag_bits_are_refused`), part 1's `arguments_over_their_limits_are_refused`
  with `QR_TEXT_MAX`, and `the_pairing_text_is_never_logged` (part 1's
  `secrets_never_appear_in_logs_or_audit` in `src-tauri/src/connect/secrets_tests.rs`, extended).
- CN2.5: `chat_request_through_the_test_relay`, `relay_going_down_mid_answer_falls_back_or_reports`,
  `a_relay_that_refuses_our_id_is_reported_in_words`,
  `a_used_code_cannot_pair_twice_through_the_relay`.
- CN2.12: `the_n0_region_hosts_match_architecture_13_6` (reads ARCHITECTURE.md the way E6.1's test
  does), E6.1's `every_row_of_architecture_13_6_has_a_reason` passing with the new row, and
  `a_relay_start_is_noted_once_and_relay_off_notes_nothing` (a unit test beside a small seam in
  `src-tauri/src/connect/mod.rs`, so it passes a recorder instead of starting iroh).

Frontend (vitest):

- `MyComputers.test.tsx`: `switching_on_anywhere_shows_what_the_relay_sees_once`,
  `own_relay_field_refuses_http`, `a_region_must_be_chosen_before_n0_switches_on`,
  `this_computers_id_copies_in_full` (all 64 characters), `the_same_relay_offer_needs_a_yes`.
- `PairDialog.test.tsx`: `copy_code_copies_the_window_text`,
  `paste_tab_refuses_text_that_is_not_ours`, `paste_field_is_emptied_on_close`,
  `typed_tab_says_same_network_when_none_found`, `own_relay_reminder_shows_this_id`.
- Contract: the new command and fields in `src/components/connect/contract.json`, checked by part
  1's `contract_tests.rs` and `api.wire.test.ts`.

Preview screens (`e2e/preview/shoot.mjs`, flags in `e2e/preview/mock/ipc.ts`, built on the flags
CN1.10 adds for My computers): relay off; n0 ready; own relay refused; the relay notice; host
dialog with Copy code; guest Paste tab with the error. Each at 1200×800, 1024×768 and 720×480, light
and dark, with `--strict`. Docs: `scripts/docs_test.py` checks the guide names the iroh version in
Cargo.lock (CN2.4).

### 3.11 What this Mac cannot check

- Two computers on different networks, the phone hotspot, and anything on the Windows PC (its
  firewall with relayed and hole-punched traffic): the owner's H-11 to H-13.
- n0's real relay: no test and no helper contacts it; the first real contact is the owner's H-11.
- An own relay on a public server with a real certificate: it needs a rented server (money).
- The camera reading the denser QR at a real distance (CN1.11b reads frames; H-12 checks it).

### 3.12 Owner-only steps (Connect plan 9, in plain steps)

1. **H-11, relay on.** On both computers, Settings → My computers → switch on Use from anywhere and
   pick the same relay. Put the Mac on the phone hotspot, leave the PC on home Wi-Fi. Chat from the
   Mac with the PC's model. Note what the chip says (straight over the internet, or through the
   relay) and the seconds to the first word; send a picture and note its seconds.
2. **H-12, pair while away.** Remove the pair. PC on home Wi-Fi, Mac on the hotspot, side by side.
   On the PC show a code; on the Mac scan it. Expected: pairing works through the relay, and the
   typed-numbers tab says it needs the same network.
3. **H-12b, paste the code.** Remove the pair. Mac on the hotspot. On the PC press Copy code and send
   the text to the Mac in a private message; on the Mac choose Paste the code instead, paste, Pair.
   On the PC press Pair once both check codes match. Paste the same text again: it must say it was
   already used.
4. **H-13, relay down.** Stop the own relay, or type a wrong address. Expected: the line says the
   relay can't be reached and that the home network still works; on the same Wi-Fi everything
   works.
5. **Only if built (section 6).** CN2.6, router port: with Ask my router to open a port on, the
   router's own page lists one port mapping for harnessUI; with it off, none. CN2.7, Cloudflare
   relay: H-11 again with Use from anywhere set to My own relay and the Worker's address on both
   computers. CN2.9, relay password: H-12b with the relay password set and the new computer not on
   the relay's list; then a wrong password shows the refused words.

### 3.13 Steps

| Id | What | Tier | Agent | Effort | Hours | Depends on |
|---|---|---|---|---|---|---|
| CN2.13 | Words for using from anywhere | T1 | small-task | S | 1 | CN1.15 |
| CN2.1 | The relay setting (Rust): choice, checks, one-relay map, status, `set_connect_relay` | T4 | critical-builder | M | 4.5 | CN1.19 |
| CN2.2 | Pairing when away (Rust): QR bit 0, dial through the relay, `text` for Copy code, `relay_needed` | T4 | critical-builder | S | 3 | CN2.1 |
| CN2.3 | Use from anywhere in My computers, the notice, This computer's id | T2 | builder | S | 1.5 | CN2.1, CN2.2, CN2.13, CN1.10 |
| CN2.11 | Pairing dialogs when away: Copy code, Paste tab, same-network line, own-relay reminder | T2 | builder | S | 1.5 | CN2.2, CN2.3, CN2.13, CN1.11a |
| CN2.4 | Guide: run your own relay | T1 | small-task | S | 1 | CN2.3, CN1.1 |
| CN2.5 | Away tests through a test relay | T3 | heavy-builder | M | 3 | CN2.2 |
| CN2.12 | Docs, the network list and the contact note for the relay | T2 | builder | M | 2.5 | CN2.2, CN2.3, CN2.4, CN2.13, CN1.16a, CN1.16b, E6.1, E6.4 |
| CN2.8 | Away-from-home security sweep: checklist tests and fixes | T4 | critical-builder | S | 3 | CN2.4, CN2.5, CN2.11, CN2.12 |

Not built under the safe defaults (section 6): CN2.6, CN2.7, CN2.9a, CN2.9, CN2.10.

Why these edges: CN2.1 waits for CN1.19, part 1's last build task, because it edits part 1 files
that other part 1 tasks also edit up to CN1.19 (the endpoint, link, protocol, the connect module,
settings, DTOs and commands). CN2.3 comes after CN2.2, and CN2.12 after CN2.4 and CN2.13, only because they add to
the same shared files (the preview mock, README, the words file). With CN2.12's larger size (it
also notes the relay contact), these edges make the path below the longest one, still well within
the limit.

Chain giving the item time: CN2.1 (4.5) → CN2.2 (3) → CN2.3 (1.5) → CN2.4 (1) → CN2.12 (2.5) →
CN2.8 (3) = 15.5 h; × 1.2 = **18.6 h**. The other paths are shorter: CN2.1 → CN2.2 → CN2.5 → CN2.8
and CN2.1 → CN2.2 → CN2.3 → CN2.11 → CN2.8 are 13.5 h. The not-built tasks are shorter too: CN2.1 →
CN2.7 is 11.5 h, and CN2.1 → CN2.9a → CN2.9 is 11.5 h (CN2.9's wait for CN3.10 is outside the
item), so the item stays 18.6 h whatever OD-11b, OD-11c and OD-11e say.

With the release's second review set to off, the kit's T4 security review of this part (CN2.8) is
read by `reviewer` with the CONNECT 6.3 checklist; CN2.8 here is the build task that writes the
remaining checklist tests and fixes what they find, so the reviewer has a concrete change to check.

### 3.14 Skip decision

Not skipped: 18.6 h. It waits for OD-11a and for CONNECT part 1, which is itself skipped at 72 h
unless the owner lifts the 24-hour limit for it.

---

## 4. Part 3: Studio and Voice over the link

### 4.1 What the person gets

- On the MacBook, Studio's model list gets a group **On Gaming PC** with the picture and video
  models installed on the PC. Choosing one makes the picture or video on the PC's graphics card. It
  appears in the MacBook's gallery and is kept only there. Progress and Stop work as they do for any
  run.
- Read aloud can use a voice model on the PC, with its built-in voices and the voices made on the
  PC. The sound plays on the MacBook; nothing is kept on either computer.
- Only with the owner's yes to OD-11f: speech to text on the PC (CN3.3), and reading in a voice
  made on the MacBook (CN3.11). Until then the MacBook's recordings and voice samples never leave
  it.
- On the PC: part 1's using bar names the MacBook while it works there, Stop ends the jobs, and the
  audit log has one row per job without the prompt or the text.

### 4.2 Today

- Studio sends a run to `RunTarget::Endpoint(id)` or `RunTarget::ThisComputer`
  (src-tauri/src/studio/prefs.rs:53-63), and that choice is saved inside `studioPrefs`; saved
  preferences that cannot be read fall back to all the defaults (prefs.rs:308-334). A new variant
  in that enum would cost the person every Studio setting on a build that cannot read it, which is
  why part 3 does not add one (4.5).
- Media companies are `OpenRouter`, `OpenAi` and `Local` (crates/agent/src/media/mod.rs:62-69). The
  provider trait has `company`, `host`, `fetch_catalog`, `fetch_image_price`, `preview`, `start`,
  `check`, `download`, `cancel` (mod.rs:447-484); `start` answers `Done` or `Job` (mod.rs:224);
  `check` answers a `JobState` (mod.rs:261). Limits live in `MediaLimits` (mod.rs:416-441: a picture
  50 MiB, a video 1 GiB, a picture request 300 s).
- Studio's model list offers the endpoints whose kind makes pictures or video
  (src-tauri/src/studio/catalog.rs:182-207, crates/agent/src/cloud.rs:240-252) plus this computer.
  An endpoint's media provider is built from its row and key (src-tauri/src/studio/deps.rs:345-367).
  A local company's saved list is read as the list the provider built (crates/agent/src/media/
  spec.rs:351-363).
- `Company` is matched with no catch-all arm in `media_provider` (crates/agent/src/media/
  mod.rs:488-494), `parse_catalog` (spec.rs:347-363), Studio's error words (`name` and
  `activity_page`, src-tauri/src/studio/errors.rs:61-77, and fifteen constructors that word `Local`
  on its own, from `not_fetched` at :214 to `from_failure` at :1822) and `company_tag`
  (src-tauri/src/studio/manager.rs:2444-2450). TypeScript keys `Record<Company, …>` in
  `STUDIO_COMPANY` (src/lib/words.ts:1661) and `MAKES` (src/store/studio.ts:1188), with `Company`
  defined in src/components/studio/types.ts:18. Every company but `Local` counts as paid, so a
  wrong type on its result is kept (manager.rs:1778-1779); the charge paths assume a cloud company
  (manager.rs:602-604, :2034-2047; src-tauri/src/studio/manager/video.rs:52, :61); and a run whose
  endpoint row is gone is read by its host, falling back to OpenRouter (video.rs:77-89).
- `media_company` takes a `ProviderKind` (cloud.rs:240-252), and `providers::kind_of` reads a kind
  it does not know as `Generic` (src-tauri/src/providers.rs:14-25), which makes no media
  (spec.rs:1649-1663). Part 1's computer row has the kind "computer", pinned as `Generic` by its
  test `computer_kind_is_generic`, and part 1 makes Studio's endpoint list skip computer rows (its
  CN1.8b, in `models()`, src-tauri/src/studio/commands.rs:430) with the test
  `computer_rows_are_not_studio_endpoints`.
- Where a run goes is worded by its endpoint's web host: the line above Create
  (`placeLine`, src/components/studio/cost.ts:67-70) and the charge line on a run card that ended
  with an error (`chargeLine`, src/components/studio/RunCard.tsx:206-218, for every cloud-recorded
  run).
- The endpoint path is the same for pictures and videos: send once, keep `Done` results, follow a
  `Job` with checks (src-tauri/src/studio/manager.rs:1579-1605, :1651-1690); checks run every 5 s,
  then 10 s, then 20 s, for 30 minutes (manager.rs:141-169). At start, live local runs become
  interrupted and cloud runs are followed again (manager.rs:910-919).
- A run on this computer goes through the local lane: one at a time for the whole computer, the
  prompt check, the GPU lease, the AI label, and it is recorded in `creation_runs` and kept in the
  gallery (src-tauri/src/studio/manager/lane.rs:1-45, :749). So the host cannot just call
  `StudioManager::start` for a visitor: the result would stay on the host. `creation_runs.runs_on`
  allows only `cloud` and `local` (crates/store/src/schema.rs:415).
- Read aloud: `Reading::speak` gives one WAV and keeps nothing (src-tauri/src/voice/speak.rs:1-15,
  :113-119), at most 2000 characters a call (:35). `voice_speak` returns the bytes
  (src-tauri/src/voice/commands.rs:172-185) and `voice_speak_cancel` cancels by request id
  (:190-198). Voices are `Own`, `BuiltIn` or `Default` (src-tauri/src/voice/dto.rs:94-108). Voice's
  preferences are read field by field, each falling back alone (src-tauri/src/voice/prefs.rs:229-269),
  so a new optional field is safe for older readers.
- Speech to text keeps the audio and the text in memory only (src-tauri/src/dictate/
  transcribe.rs:15-16); caps: 300 s recorded, 600 s of sound, 32 MiB a file (:32-38);
  `transcribe::run` (:232-238).
- The voice engine is its own llama-server on loopback that gives way to the chat model and to
  Studio (src-tauri/src/voice/engine.rs:1-30). Studio's GPU lease waits for chat replies to end
  before it unloads the chat model (src-tauri/src/gpu_lease.rs:556). The busy counter knows chat
  turns, model checks and other apps (src-tauri/src/state.rs:44-51); part 1 adds paired computers.

### 4.3 The media link (ALPN `harnessui/media/1`)

A third ALPN on part 1's endpoint, built in `crates/connect/src/media.rs` (new) and served by the
app in `src-tauri/src/connect/media.rs` (new).

- **Who may open it.** The Gatekeeper admits only paired ids (as for the link). Then the host
  checks, per stream: sharing is on, and this device's `canUseMine` is on. A speech ask is refused
  unless CN3.3 is built and on. Anything else is refused with a code before any work.
- **One stream per job.** The guest opens a bi stream and sends one **Ask** frame (part 1's framing:
  a u32 big-endian length, then JSON, at most 64 KiB):
  - `{ "v": 1, "job": "engines" }`: the host's installed Studio models, its voice models with their
    built-in voices and the voices made on the host, and (CN3.3 only) its speech models. Names and
    ids only, never paths. Answer at most 1 MiB.
  - `{ "v": 1, "job": "studio", "kind", "model", "prompt", "settings", "refs": [{ "role", "mime", "size" }] }`
    followed by the bytes of each added picture, in order, exactly as declared.
  - `{ "v": 1, "job": "speak", "text", "modelId", "voice" }` with `voice` limited to the default, a
    built-in voice, or a voice made on the host.
  - `{ "v": 1, "job": "transcribe", "kind", "size" }` followed by the audio (CN3.3 only).
- **The host answers** `Accepted { "place" }` or `Refused { "code" }` within 10 s; then `Progress {
  "state": "waiting" | "running", "progress", "waitingFor" }` at most once a second and at least
  every 15 s (a keep-alive); then `Result { "parts": [{ "mime", "size", "width", "height",
  "durationMs" }] }` followed by each part's bytes exactly as declared, or `Failed { "code" }`.
- **Bytes.** Every byte count is declared in a JSON frame first and checked against the cap for that
  kind before a byte is read. The reader reads exactly the declared count and treats anything more
  as an error that ends the stream.
- **Cancel.** The guest resets the stream (Stop, a removed pair, quitting). The host's job token is
  cancelled when the stream resets or the connection closes, and the job's files are deleted.
- **Limits** (`crates/connect/src/limits.rs`): Ask frame 64 KiB; open media streams 4 per device and
  8 in all (more are refused at once as busy); first frame within 10 s; the guest ends a job as lost
  after 60 s with no frame; an added picture at most `MediaLimits::picture_cap` (50 MiB), at most 8
  per ask and never more than the model accepts; results: a picture at most 50 MiB, a video at most
  1 GiB (`MediaLimits` values), a WAV at most 32 MiB (`SPOKEN_MAX`, new); speak text at most
  `MAX_READ_CHARS`; audio at most `MAX_FILE_BYTES` and `MAX_RECORD_SECONDS`.
- **Busy, awake, audit.** While a job runs the host lists the device in `usingNow` (part 1's bar,
  whose Stop ends media jobs too) and holds part 1's keep-awake guard when that option is on. Each
  job writes one audit row: server `my-computers`, tool `studio`, `speak` or `transcribe`, the
  device's name, sizes, seconds and outcome; never the prompt, the text, the audio or file names.
- **A host without part 3** refuses the ALPN; the guest shows that the other computer needs this
  version of harnessUI.
- **Wiring.** CN3.6 builds the door with four handler slots (`engines`, `studio`, `speak`,
  `transcribe`) in their own files, `src-tauri/src/connect/media_engines.rs`, `media_studio.rs`,
  `media_voice.rs`, `media_speech.rs`; the last three start as stubs that refuse with "not offered".
  CN3.7, CN3.2 and CN3.3 each fill one file, so they never edit the same file. CN3.6 also creates
  `src-tauri/src/connect/media_guest.rs` as an empty module, which CN3.1 fills with the guest's
  provider (4.5).

### 4.4 Host: Studio jobs for a paired computer (CN3.7)

- `StudioManager::run_for_paired` in `src-tauri/src/studio/manager/visitor.rs` (new), called from
  `media_studio.rs`. It runs a visitor job through the same local lane as the host's own runs:
  1. The same checks as a local start: prompt length, the prompt check, the model among the
     installed ones, its settings validated, a seed picked when none was given.
  2. Added pictures were written by the door into the job's folder under host-chosen names, after
     their sizes were checked and each decoded as a picture.
  3. It waits for the lane's one place, in order with the host's own runs, then for the GPU lease
     under the host's own GPU setting (under Ask, the host's usual question appears on the host).
  4. One engine job through the local provider, with progress passed to the door.
  5. Each result gets the AI label exactly as the local lane labels it, never with the prompt.
  6. The door sends the parts; then the job's folder is deleted.
- No `creation_runs` row, nothing in the gallery, no thumbnail, no spending. The audit row is the
  door's.
- **The job's folder** is `<app data>/connect-visitors/<job id>/`, with a job id the host makes; no
  name from the guest is ever part of a path. It is deleted when the result has been sent, on a
  failure, on cancel and when the stream drops; at app start the whole `connect-visitors` folder is
  emptied (left by a crash). Deletion goes through the shared path checks: only paths inside that
  root, and links are not followed.
- **Quit and stop**, an update install and part 1's Stop end visitor jobs as they end local runs.

### 4.5 Guest: Studio on the other computer (CN3.12, CN3.1)

Part 1 gives every computer the person uses a provider row (CN1.8b; `connectDevices[].providerId`)
for the chat tunnel. Part 3 lets Studio treat that row as one more endpoint, so a run goes to
`RunTarget::Endpoint(<that row's id>)` and nothing in `RunTarget` or `studioPrefs` changes. The work
is split in two tasks, so that no two tasks of this part edit the same file without an order
between them.

**The company value (CN3.12).** `Company::Computer` (new), and every place that matches on a
company, made ready before anything produces the value:

- crates/agent: the variant (saved as `"computer"`) in mod.rs:62-69; `media_provider` answers
  `None` for it (its provider comes from the connect state, never from a web client);
  `parse_catalog` reads its list as the host's local list, as for `Local`.
- Studio's error words (src-tauri/src/studio/errors.rs): the name "Your other computer"; each of
  the fifteen constructors that word `Local` on its own gets a branch for the other computer, with
  the other computer as the subject, no website, account or key, and never a charge other than
  "Nothing was charged."; the test loop over companies (:2238) gains `Computer`, and a new test
  modelled on `a_run_on_this_computer_never_points_to_a_website` (:2774) checks every constructor.
- `src-tauri/src/studio/manager.rs`, only these three places: `company_tag` gains `"computer"`; the
  paid check (:1779) is false for a computer, so a wrong type from it is thrown away as a local one
  is; `record_end` (:1932) records a computer run's ending as not charged and with no cost, whatever
  the cloud-shaped paths computed (`unanswered_charge`, `record_broken`, video.rs:52 and :61).
- `src-tauri/src/studio/manager/video.rs`, `company_of`: a cloud-recorded run whose endpoint row is
  gone and whose host is empty is a computer run (a web endpoint always records a host).
- TypeScript: `Company` gains `"computer"` (src/components/studio/types.ts:18), `STUDIO_COMPANY`
  gains "Your other computer", and `MAKES` gains pictures and video.
- Any other match on `Company` that exists when CN3.12 starts (another area may add one, for
  example make-and-voice C6.4a's run card in the chat) gets the same treatment; `cargo clippy` and
  `npx tsc --noEmit` point to each.
- `media_company`, `providers::kind_of` and their tests stay as they are.

**Finding the computer and its provider (CN3.1).**

- A helper `studio_company(provider)` in `src-tauri/src/studio/catalog.rs` answers
  `Company::Computer` when the row's kind is part 1's computer kind ("computer"; part 1's constant
  if it has one) and otherwise `media_company(kind_of(..))` as today. It replaces the three direct
  calls (catalog.rs:189, deps.rs:352, deps.rs:371). A computer row's host is empty, and it is not a
  cloud endpoint, so Studio never offers it as the cloud backup for a local run.
- Part 1's skip of computer rows in Studio's endpoint list (`models()`, studio/commands.rs:430) is
  removed, and part 1's test `computer_rows_are_not_studio_endpoints` becomes
  `computer_rows_are_studio_endpoints_of_their_own`. This turns a part 1 test around on purpose,
  because part 3's design changes what it checks, the way part 1's CN1.11b changed one of its own
  tests. The new test is stricter: the row is listed with company computer, an empty host and not
  as cloud, its models come from the host, and its key is never read. Part 1's skip of computer
  rows in evals stays, with its test.
- `StoreProviders` (src-tauri/src/studio/deps.rs:337-343) gains `paired: Option<Arc<dyn
  PairedMediaSource>>`, a small trait in deps.rs that the connect state implements in
  `media_guest.rs`. `src-tauri/src/lib.rs` (:486) passes a late-bound handle, not the connect
  state itself: the Studio manager is built at :486, before part 1 creates `ConnectState` next to
  `share::start_saved` (:656). So `paired` is an adapter in `media_guest.rs` over the `AppHandle`
  that reads `app.try_state::<ConnectState>()` when a run starts (`no_endpoint` while Connect is
  not started). The two test builders
  (`src-tauri/src/studio/wire_tests.rs:684`, deps.rs:437) pass `None`. `StoreProviders::media` for
  `Company::Computer` builds a `PairedStudio` from it, reads no key (the tunnel key is not needed
  here), and gives the endpoint an empty host and the computer's name.
- `PairedStudio` (`src-tauri/src/connect/media_guest.rs`, which CN3.6 creates empty so CN3.1 does
  not edit the connect module's `mod.rs`) implements the provider trait:
  - `fetch_catalog`: an `engines` ask, giving the host's local list as the raw catalog, so the
    existing refresh of an endpoint's lists works.
  - `start`: opens a media stream, sends the ask and the added pictures (read from the paths in the
    request), waits for Accepted, and answers `Job { remote_id: "peer:<job id>" }` for pictures and
    videos alike, so the existing follow path shows progress.
  - `check`: the latest progress from the stream, kept in memory.
  - `download`: writes that part's bytes to the destination within the cap, accepting only PNG,
    JPEG, WebP and MP4 by their first bytes.
  - `cancel`: resets the stream.
  - If nothing checks a job for 10 minutes (Studio stopped watching, or the app is closing), the
    provider resets its stream, so the host never works on for nobody.
- Runs are recorded as endpoint runs (`runs_on` `cloud`, `provider_id` the computer's row, an empty
  host), never charged (CN3.12's rule) and with no cost. After a restart the follow-up check finds
  the job gone and words it as stopped on that computer; the host cancelled it when the stream died.
- CN3.1 edits nothing in `studio/manager.rs`, `manager/lane.rs`, `manager/video.rs`, `errors.rs` or
  `studio/prefs.rs` (CN3.12 and CN3.7 own them). If the follow path turns out to need a change for a
  picture that answers `Job`, the builder stops and says so, and that change is chained after CN3.7.
- The UI tells these runs apart by their company (4.9).

### 4.6 Read aloud on the other computer (CN3.2)

- Host (`media_voice.rs`): a `speak` ask calls `Reading::speak` with a request id per stream and the
  host's model and voice; a reset stream calls `Reading::cancel` for that id. The WAV goes back as
  one part (at most 32 MiB). The voice must be the default, a built-in one, or a voice made on the
  host.
- Guest: `voice_speak` gains an optional `computer` (a paired device id). Without it nothing
  changes. With it, the text goes to that computer and the WAV comes back; the guest checks the
  RIFF/WAVE header and the cap before handing it to the webview. `voice_speak_cancel` also cancels a
  request sent to another computer, by the same request id.
- Voice's preferences gain one optional field, `readOn: { computer, modelId, voice } | null`, set in
  Settings → Voice. Older readers skip it (prefs.rs:257-269); a build that rewrites the preferences
  drops it, which only resets the choice.
- Under OD-11f's safe default the guest's own voices are not offered for the other computer.

### 4.7 Waiting for OD-11f: speech to text and own voices (CN3.3, CN3.11)

- **CN3.3 speech to text.** Host (`media_speech.rs`): a `transcribe` ask calls `transcribe::run`
  with the bytes in memory (transcribe.rs:15-16, :232-238) and sends the text back; the bytes are
  dropped when the call returns, nothing is written to a file. Guest: `dictate_transcribe` (raw
  body) gains a computer header; the dictation settings gain an optional "Turn speech into text on"
  field, read the tolerant way; the line OD-11f's recommended answer asks for appears in the Talk
  and Voice settings. Until OD-11f is yes, the host refuses `transcribe` asks.
- **CN3.11 own voices.** With OD-11f yes, a `speak` ask may carry one of the guest's own voices: its
  reference sound and words, used for that request only and never saved as a voice on the host
  (in memory, or the engine's temporary file deleted at once).

### 4.8 Commands and data

| Change | Where |
|---|---|
| New command `connect_list_engines { id } → EnginesDto { studio, voices, speech }` | all places, with `src/components/connect/contract.json` (CN3.6) |
| `voice_speak` gains `computer?` | `src-tauri/src/voice/commands.rs`, `src/components/voice/api.ts`, `src/components/voice/types.ts`, `src/components/voice/contract.json` and its Rust test, `e2e/preview/mock/ipc.ts` (CN3.2) |
| Voice preferences gain `readOn` | `src-tauri/src/voice/prefs.rs` (struct, patch, field reading, Debug) (CN3.2) |
| `Company::Computer` and every match on a company | crates/agent media (mod.rs, spec.rs), Studio's errors, three places in `manager.rs`, `manager/video.rs`, TypeScript's `Company`, `STUDIO_COMPANY` and `MAKES` (CN3.12) |
| Computer rows as Studio endpoints: `studio_company`, `StoreProviders.paired`, `PairedStudio` | `studio/catalog.rs`, `studio/deps.rs`, `studio/commands.rs`, `studio/wire_tests.rs`, `src-tauri/src/lib.rs`, `connect/media_guest.rs` (CN3.1) |
| `dictate_transcribe` computer header; dictation setting | CN3.3 only |
| Media caps and stream limits | `crates/connect/src/limits.rs` (CN3.6), and ARCHITECTURE.md's Connect limits table if part 1's docs check reads both ways |

No schema step. No new keychain item.

### 4.9 Screens and words

- **Studio model sheet** (`src/components/studio/sheetModels.ts`, `ModelSheet.tsx`): computer
  endpoints get their own group, "On Gaming PC", after this computer and before the cloud groups;
  when the computer can't be reached, the group shows part 1's unreachable words in one row.
- **Composer chip** (`ModelChip.tsx`): "on Gaming PC". **Run card** (`RunCard.tsx`): "Making on
  Gaming PC…" with progress and Stop, and no charge line. **Viewer** (`Viewer.tsx`): "Made on
  Gaming PC". **The line above Create** (`cost.ts`'s `placeLine`, called from the studio
  `Composer.tsx`): "Your prompt and added pictures go to Gaming PC, your own computer. Nothing is
  kept there." instead of a web host, which a computer row does not have. The confirmation before a
  paid run never opens for it, because a run on the other computer is free (CN3.1's
  `computer_runs_are_free_and_never_ask`).
- **Settings → Voice** (`src/components/settings/VoiceSettings.tsx`): "Read aloud on" with This
  computer and each used computer; under it "Your text goes to Gaming PC and the sound comes back.
  Nothing is kept there." and, under the safe default, "Your own voices stay on this computer."
- **At 720×480**: the sheet's groups scroll; long computer names are cut in the middle with the
  existing helper (`src/components/studio/middleCut.ts`); the Voice settings rows stack.
- **Words**: a `CONNECT_MEDIA` block in `src/lib/words.ts`, commented `[0.5.0 CN3.8]`: the group
  title, the chip, run card and viewer lines, the line above Create, the Voice lines above, and
  errors for a computer
  that can't be reached, that needs this version, that stopped a job, or that does not share its
  Studio. No "Ctrl+".
- Preview screens: the sheet with a computer group (reachable and not), a run card making on the
  computer, the viewer line, Voice settings with Read aloud on; three sizes, light and dark,
  `--strict`, using the mock flags CN1.10 adds plus new ones for engines.

### 4.10 How it keeps the app rules

- **Works offline.** The link is part 1's home-network link (or part 2's relay when the person
  switched it on). Nothing goes to a company.
- **No account, no telemetry.** None. Audit rows stay on the host.
- **Data stays on the computer.** The prompt and added pictures go only to the person's own paired
  computer, encrypted; results are kept only on the guest; the host deletes every job file at the
  end.
- **Secrets in the keychain.** No new secret; `PairedStudio` does not read the tunnel key.
- **Recordings thrown away unless kept.** Under the safe default no recording leaves the computer.
  With OD-11f yes, a recording is processed in memory on the host and dropped (CN3.3).

### 4.11 Threats and failures

| # | Threat or failure | Answer | Test or reason |
|---|---|---|---|
| 1 | Someone on the network opens a media stream | Gatekeeper: paired ids only; then sharing and `canUseMine` | `media_jobs_from_unpaired_computers_are_refused`, `media_jobs_need_can_use_mine_on` |
| 2 | A paired computer (lost, stolen) floods the host with jobs | 4 streams per device, 8 in all, one Studio job at a time in the lane; the bar's Stop, Remove and auto-stop | `a_job_over_the_stream_limit_is_refused_at_once` |
| 3 | A crafted ask: odd settings, huge prompt, odd added pictures | The host's own checks (prompt length and check, model, settings); pictures size-checked and decoded; names made by the host | `a_crafted_studio_ask_is_refused_by_the_hosts_checks`, `added_pictures_over_the_cap_are_refused` |
| 4 | Path tricks through names | No guest-supplied name is used in a path; deletion stays inside the visitor root | `visitor_paths_never_use_names_from_the_guest` |
| 5 | A host (or a stolen one) sends huge or wrong results | Declared sizes checked before reading; exact reads; type by first bytes | `media_results_over_the_cap_are_refused`, `results_longer_than_declared_end_the_stream`, `a_result_that_is_not_a_picture_or_video_is_refused` |
| 6 | Prompts or text in logs or audit | Rows hold sizes and seconds only | `audit_rows_hold_no_prompt_or_text` |
| 7 | Results left on the host | Deleted at the end, on failure, cancel and a dropped stream; emptied at start | `a_cancelled_media_job_deletes_its_files_on_the_host`, `a_dropped_stream_cancels_the_host_job`, `leftover_visitor_folders_are_emptied_at_start`, `a_visitor_job_leaves_no_run_and_no_gallery_file_on_the_host` |
| 8 | Recordings kept on the host | Not sent under the safe default; with OD-11f yes, memory only | `transcribe_asks_are_refused_while_speech_stays_local` (CN3.5); `recordings_are_not_kept_on_the_host` (CN3.3) |
| 9 | A guest's own voice sample leaves without a yes | Not offered; the host refuses a sample in the ask under the safe default | `the_guests_own_voices_are_not_sent_without_od_11f` |
| 10 | Crash on the host mid-job | Folder emptied at next start; the guest's stream ends and the run is worded as stopped | `leftover_visitor_folders_are_emptied_at_start` |
| 11 | Crash on the guest mid-download | Studio's `.partial` scratch is removed as for any run; the host cancels when the stream dies | `a_dropped_stream_cancels_the_host_job` |
| 12 | Studio stops watching a long job | The provider resets the stream after 10 minutes without a check | `a_paired_job_nobody_checks_is_cancelled_on_the_host` |
| 13 | An older build reads new data | No new enum value in saved Studio preferences; Voice's new field is skipped by older readers; a host without part 3 refuses the ALPN | `voice_prefs_with_read_on_load_in_an_older_reader`, `a_host_without_media_says_update_both` |
| 14 | Sharing stops or auto-stops mid-job | Streams end, jobs cancel, files deleted | `stopping_sharing_ends_media_jobs_and_deletes_their_files` |
| 15 | A visitor job takes the host's graphics card from its own chat | The host's own GPU setting and lease decide, as for its own runs | `a_visitor_job_waits_for_the_local_lane_and_the_lease` |
| 16 | A slow or silent stream ties up a slot | First frame in 10 s; keep-alive every 15 s; 60 s silence ends it | `an_idle_media_stream_times_out` |
| 17 | A run on the other computer is worded or recorded as a paid cloud run (a charge, a website, a kept wrong type, a host that is not there) | `Company::Computer` with its own words and charge rule (CN3.12); its own lines on the card and above Create (CN3.4) | `a_run_on_the_other_computer_never_points_to_a_website_or_a_charge`, `a_computer_run_is_never_recorded_as_charged`, `a_wrong_type_from_a_computer_is_thrown_away`, `a_computer_run_whose_row_is_gone_still_reads_as_a_computer`, `a_computer_run_shows_no_charge_line`, `a_computer_endpoint_names_the_computer_not_a_host` |
| 18 | An older build opens the database after part 3 ran | Part 3 adds no schema step, so an older build opens it. A computer run that was still going is one it cannot follow: it ends it as failed and may word it as a cloud company's run. Nothing is deleted, and finished runs show as before | by design; an older build's code cannot change, so no test |

### 4.12 Owner decisions

| OD | Question (short) | Options | What this plan builds |
|---|---|---|---|
| OD-11a | May Connect be built? | yes / no | Nothing until yes, and until the owner lifts the 24-hour limit for part 1 (72 h) |
| OD-11f | May recordings and voice samples go to your own other computer to be processed and deleted? | yes / no | The safe default: speech to text and voice samples stay on this computer. Studio over the link and read aloud with the host's voices are built (they send prompts, pictures and text, not recordings). CN3.3 and CN3.11 wait for yes, and with a yes also need the 24-hour limit lifted for them (the item would take 27.6 h) |

### 4.13 Tests

- **CN3.6** (`crates/connect/tests/media_loopback.rs`, new, two endpoints in one process, and unit
  tests in `media.rs`): `media_jobs_from_unpaired_computers_are_refused`,
  `media_jobs_need_can_use_mine_on`, `a_job_over_the_stream_limit_is_refused_at_once`,
  `media_frames_over_the_cap_end_the_stream`, `results_longer_than_declared_end_the_stream`,
  `an_idle_media_stream_times_out`, `the_engines_answer_holds_names_not_paths`,
  `a_host_without_media_says_update_both`, `audit_rows_hold_no_prompt_or_text` (for the door).
- **CN3.7** (src-tauri studio tests with the fake engine the local lane's tests use):
  `a_visitor_job_waits_for_the_local_lane_and_the_lease`,
  `a_visitor_job_leaves_no_run_and_no_gallery_file_on_the_host`,
  `the_host_labels_visitor_results_as_ai_made`, `a_crafted_studio_ask_is_refused_by_the_hosts_checks`,
  `added_pictures_over_the_cap_are_refused`, `visitor_paths_never_use_names_from_the_guest`,
  `a_cancelled_media_job_deletes_its_files_on_the_host`, `a_dropped_stream_cancels_the_host_job`,
  `leftover_visitor_folders_are_emptied_at_start`.
- **CN3.12**: in spec.rs `the_other_computer_is_a_company_of_its_own` and
  `computer_models_pass_through_parse_catalog`; in errors.rs
  `a_run_on_the_other_computer_never_points_to_a_website_or_a_charge`, and
  `studio_errors_have_four_parts` with `Computer` in the loop; in manager_tests.rs (with the fake
  provider the cloud tests use, set to company computer) `a_computer_run_is_never_recorded_as_charged`,
  `a_wrong_type_from_a_computer_is_thrown_away`,
  `a_computer_run_whose_row_is_gone_still_reads_as_a_computer`; in src/store/studio.test.ts a
  computer endpoint makes pictures and video.
- **CN3.1** (against a fake host speaking the media protocol):
  `a_computer_endpoint_lists_the_hosts_models`, `a_paired_picture_lands_in_this_gallery_only`,
  `a_paired_run_shows_progress_and_stops`, `media_results_over_the_cap_are_refused`,
  `a_result_that_is_not_a_picture_or_video_is_refused`,
  `a_paired_job_nobody_checks_is_cancelled_on_the_host`, `the_computer_provider_reads_no_key`,
  `computer_runs_are_free_and_never_ask`; and `computer_rows_are_studio_endpoints_of_their_own` in
  studio/commands.rs, replacing part 1's `computer_rows_are_not_studio_endpoints` (4.5).
- **CN3.2**: `read_aloud_on_the_other_computer_returns_a_wav_and_keeps_nothing`,
  `cancelling_a_remote_read_cancels_it_on_the_host`, `a_wav_over_the_cap_is_refused`,
  `only_the_hosts_voices_can_be_asked_for`, `voice_prefs_with_read_on_load_in_an_older_reader`,
  `the_guests_own_voices_are_not_sent_without_od_11f`; frontend: the read-aloud wrapper passes the
  computer from the preference.
- **CN3.5** (two whole app sides in one process, real managers, fake engines):
  the end-to-end picture, video and read-aloud runs; `stopping_sharing_ends_media_jobs_and_deletes_their_files`;
  removing the pair mid-job; `transcribe_asks_are_refused_while_speech_stays_local`; the host's
  Studio and Voice folders unchanged afterwards.
- **CN3.4** (vitest): the computer group in the sheet; the chip in a new
  `src/components/studio/ModelChip.test.tsx`; the run card and viewer lines and
  `a_computer_run_shows_no_charge_line`; `a_computer_endpoint_names_the_computer_not_a_host` in
  `cost.test.ts`; Voice's Read aloud on field; preview screens as in 4.9.
- **CN3.3** (waiting): `recordings_are_not_kept_on_the_host`, `a_recording_over_the_cap_is_refused`,
  `speech_on_the_other_computer_returns_the_text`; **CN3.11** (waiting):
  `an_own_voice_sample_is_used_once_and_not_kept_on_the_host`.

### 4.14 What this Mac cannot check

- The real two-computer runs (the PC's graphics card making a picture for the Mac; reading aloud
  with the PC's voice): the owner's H-14 and H-15. Helpers test both sides in one process with fake
  engines; a real engine run on this Mac is possible only with a test data folder, never the
  installed app's.
- How the PC's own chat feels while a visitor job holds its card.
- Through the relay, large videos at real internet speed (H-11 with a picture is the closest check).

### 4.15 Owner-only steps

1. **H-14, Studio and Voice over the link.** On the Mac, in Studio, choose a model under On Gaming
   PC and make a picture. In a chat, read a reply aloud with Read aloud on set to the PC. Expected:
   the picture appears on the Mac and is kept only there; the PC's Studio gallery and Voice folder
   hold nothing new afterwards; the PC's audit log has rows with no prompt or text. (Only after
   OD-11f is yes: dictate a sentence with speech on the PC.)
2. **H-15, cancel and remove mid-job.** Start a long picture or video from the Mac; press Stop.
   Start another; on the PC, Remove the Mac. Expected: each job stops, the PC's temporary folder
   for visitors is empty, and the Mac shows that the PC removed it.

### 4.16 Steps

| Id | What | Tier | Agent | Effort | Hours | Depends on |
|---|---|---|---|---|---|---|
| CN3.8 | Words for Studio and Voice over the link | T1 | small-task | S | 1 | CN1.15, CN2.12 |
| CN3.12 | The other computer as a Studio company: `Company::Computer` in every match, never charged, its words | T3 | heavy-builder | M | 3 | CN2.8 |
| CN3.6 | The media link: protocol, the host's door, engines, `connect_list_engines` | T4 | critical-builder | M | 4.5 | CN1.9, CN2.8 |
| CN3.7 | Host: Studio jobs for a paired computer | T3 | heavy-builder | L | 5 | CN3.6, CN3.12 |
| CN3.1 | Guest: Studio on the other computer through part 1's computer row (`studio_company`, `PairedStudio`) | T3 | heavy-builder | L | 5 | CN3.6, CN3.12 |
| CN3.2 | Read aloud on the other computer | T3 | heavy-builder | M | 3 | CN3.6 |
| CN3.4 | UI: the computer in Studio and in Voice settings | T2 | builder | M | 2.5 | CN3.1, CN3.2, CN3.8 |
| CN3.5 | Two app sides in one process: end-to-end tests | T3 | heavy-builder | M | 3 | CN3.1, CN3.2, CN3.7 |
| CN3.9 | Docs for media over the link | T2 | builder | S | 1.5 | CN3.4, CN3.5, CN2.12 |
| CN3.10 | Media security sweep: checklist tests and fixes | T4 | critical-builder | S | 3 | CN3.9 |
| CN3.3 | Speech to text on the other computer (waits for OD-11f) | T3 | heavy-builder | M | 3 | CN3.10 |
| CN3.11 | Own voices read on the other computer (waits for OD-11f) | T3 | heavy-builder | M | 3 | CN3.2, CN3.3 |

Why CN3.6 waits for CN2.8: both parts edit `crates/connect/src/endpoint.rs`, `limits.rs`,
`src-tauri/src/connect/commands.rs`, `mod.rs` and `src/components/connect/contract.json`, and part
2's sweep may touch any of them, so the two parts run one after the other. That wait is outside the
item and does not count in its time. CN3.12 shares no file with part 2; it waits for CN2.8 only so
that part 3 starts as one block, and that wait is outside the item too. CN3.7 and CN3.1 wait for
CN3.12 because CN3.12 and CN3.7 both edit `studio/manager.rs` and `manager_tests.rs`, and CN3.1
builds on the company value. CN3.8 comes after CN2.12, which also adds to the words file (a shared
file, chained because it costs nothing in time).

Chain giving the item time under the safe defaults: CN3.6 (4.5) → CN3.7 (5) → CN3.5 (3) → CN3.9
(1.5) → CN3.10 (3) = 17 h; × 1.2 = **20.4 h**. (Through CN3.1 instead of CN3.7 it is the same;
through CN3.12 → CN3.7 it is 15.5 h; through CN3.4 it is 16.5 h.)

CN3.3 and CN3.11 wait for OD-11f and carry their own checklist pass; one yes or no answers OD-11f
for both. CN3.3 comes after the media sweep (CN3.10), because it edits the door and the engines
list, and CN3.11 comes after CN3.3, because both edit Voice settings and the media handlers. With
them the chain is 17 + 3 + 3 = 23 h; × 1.2 = **27.6 h**, over the 24-hour limit.

### 4.17 Skip decision

Not skipped under the safe defaults: 20.4 h. It waits for OD-11a and for CONNECT part 1, which is
itself skipped at 72 h unless the owner lifts the 24-hour limit for it (and for part 2's sweep, for
the shared files).

CN3.3 and CN3.11 are marked skipped for size (`skip_over_24h` true, estimate 27.6 h): with OD-11f
yes they would take the item past 24 hours. They need OD-11f = yes and the owner's word to go past
the limit for them; the other ten tasks stay within it either way.

---

## 5. Part 4: chats on both computers (C20 = CONNECT part 4), skipped

Skipped: the item takes 29.4 h, over the owner's 24-hour limit, and OD-11g's safe default builds
nothing past the design anyway. This section is the short design, so the item is ready when the
owner says yes.

### 5.1 What the person would get

A **Sync chats** switch per paired computer in My computers, off by default. With it on on both
computers, a chat written on one appears on the other within seconds on the same network (and away
from home if part 2's relay is on and the owner widens D-C7). Edits made on both while apart show as
branches; nothing is lost.

### 5.2 Today

- Chats, messages, tool calls, attachments, artifacts and their versions have only local integer
  ids (crates/store/src/schema.rs:19-30, :34-50, :83-98, :110-121, :262-285).
- A schema step is plain SQL: `Migration { sql }` (schema.rs:647) in `MIGRATIONS` (schema.rs:656).
  So filling a global id for existing rows cannot call Rust's `Uuid::now_v7()` inside the step.
- `uuid` has only the `v4` feature (Cargo.toml:109); `rusqlite` is built with `bundled` only
  (Cargo.toml:92), so no Rust functions are registered in SQL; `proptest` is a workspace dependency
  (Cargo.toml:169).
- No backup exists before a schema step today; A1.1 (copy before an upgrade, in the 0.5.0 plan) and
  C2 step 2 (backup and restore, C2.4 to C2.7) are the guards this item needs (see
  [design.md, "A1. The app never opens when the chat database can't be opened (step 1)"](../design.md)).

### 5.3 Data

- **C20.2, global ids.** The next free schema step at the end of `MIGRATIONS` at build time adds a
  nullable `uid TEXT` to the six tables, fills every existing row with a UUID v7 built in SQL (the
  row's `created_at` as the time part, check its unit first; `randomblob` for the rest; version and
  variant bits set), adds a unique index per table, and adds an `AFTER INSERT` trigger per table that
  fills `uid` the same way when an insert left it empty. Rows that arrive by sync carry their own
  `uid`. The local integer ids stay the keys of every query. The `v7` feature is added for Rust-side
  checks. A column added with `ALTER TABLE` cannot carry a non-constant default in SQLite, hence the trigger.
- **C20.3, change capture.** The next free step after that adds `sync_log` (seq, table, uid, op,
  origin, clock), `sync_peers` (device, last sent, last acknowledged, last seen), `sync_tombstones`
  (table, uid, deleted at, clock) and `sync_pending` (received rows waiting for a parent), plus
  triggers on the six tables. A message still streaming is logged only when it ends. A row applied
  from a peer carries that peer as its origin and is never offered back to it. The log is trimmed
  after acknowledgement but keeps at least 30 days.

### 5.4 Merge rules (C20.9)

- A message is written once; a finished message never changes. An edit is a new branch, as the
  leaf model does today. Two replies to the same message made apart become siblings.
- Title, system prompt and archived: last writer wins by a hybrid logical clock (wall time plus a
  counter and the device id, so skewed clocks still give one answer).
- `leaf_message_id` stays local (each computer shows the branch it chose). `model_ref` and
  `working_folder` travel as text and are marked "not on this computer" when they don't exist here.
- Tool calls travel as history only and are never run again. Attachments travel as metadata; their
  bytes are fetched when opened (C20.5). Received HTML and SVG artifact versions are stored with
  scripts stopped (`after_outside = 1`).
- Deletes: a deleted message branch is deleted on both; a deleted chat is archived on the other
  computer with a "Deleted on <name>" line and a Delete button (the default of D-C7's second
  question). "Delete on both", the other answer, is not built unless the owner picks it. Tombstones
  are kept 90 days.

### 5.5 Protocol (C20.4)

A fourth ALPN, `harnessui/sync/1`, one bi stream per session, part 1's framing with a cap of 4 MiB
for this stream. Messages: `Hello { v, schema, app }` (a schema mismatch pauses sync with words
asking to update both computers), `Have { seq }`, `Batch` (at most 256 items and 4 MiB), `Ack { seq }`,
`Changed { seq }`, `GetBlob { sha256 }` and `Blob` in 1 MiB pieces, at most 64 MiB a file, checked
against the hash before it is kept. The Gatekeeper admits it only when `syncChats` is on for that
device on both sides. `syncChats` is a new field of each `connectDevices` entry, saved in part 1's
`src-tauri/src/connect/settings.rs` (missing reads as false) and set through part 1's
`connect_set_device_allowed`, which gains an optional `syncChats` (no new command). Turning it off
removes the device from the sync ALPN's allowed set and closes its sync connection at once;
nothing already synced is deleted. Each batch is applied in one transaction and acknowledged only
after it is committed. Each session writes one audit row with counts only: "Synced chats with
<name>: <n> received, <n> sent" (its Rust copy in `src-tauri/src/connect/words.rs`, tested
against the words file as part 1 does).

### 5.6 Never synced

Settings, endpoints, the keychain, the audit logs, approved folders and grants, MCP servers,
skills, everything Voice keeps (`voice_*`), everything Studio keeps (`creation_*`, `gen_*`),
downloads and models, summaries, MCP tool preferences, licence acceptances, sources, tasks, pinned
instructions and tool outputs.

C20.3 keeps two lists in `crates/store/src/sync_log.rs`, synced and never synced, and its test
`every_table_is_marked_synced_or_not` reads `sqlite_master`, so a table another task adds without
a decision fails the test: whoever adds a table puts it on one list.

### 5.7 Screens and words

The Sync chats switch with one line of explanation, "Last synced 2 minutes ago", progress during the
first sync, "Not on this computer" marks on folder, model and attachment chips, and "Get it from
<name>" on an attachment (C20.6). Words in a `CHAT_SYNC` block (C20.7), with the audit row's text.
At 720×480 the switch row wraps under the computer's name. Docs (C20.7): README, ARCHITECTURE,
SECURITY.md, CHANGELOG, `docs/MILESTONES.md` (Phase 4), and `docs/SPEC.md`, whose rule "data stays
on the computer" gains "or on your own paired computers when you turn on Sync chats", written only
because OD-11g is yes, which building C20 needs anyway.

### 5.8 How it would keep the app rules

Only between the person's own paired computers, encrypted, off by default; no server, no account;
secrets and settings never travel; recordings are not part of chats' synced tables.

### 5.9 Threats and failures (to be finished in C20.1)

| Threat or failure | Answer |
|---|---|
| A paired computer is lost or stolen | Remove it: its pair key goes and sync stops at once |
| A crafted batch from a paired computer | Every item checked like local input: sizes capped, JSON checked by the same CHECK constraints, UUID v7 syntax, foreign keys; rows waiting for a parent are capped in number and age |
| A repeated or replayed batch | Applied by uid, so it changes nothing |
| Crash halfway through a batch | One transaction per batch; acknowledged after commit |
| Crash halfway through the schema step | A1.1's copy before the upgrade and C2's backup; the step runs only after the backup was written |
| An older build | Refuses the newer database: A1.2 words `MigrationError::TooNew` as too new, not a crash (C20.2's `an_older_build_refuses_the_upgraded_database_as_too_new`); its Hello does not match, so sync pauses |
| A received tool call | Stored as finished history; no resume or approval path picks it up (`tool_calls_are_never_run`) |
| Chat text in logs or audit | Logs hold no chat text; the audit row holds counts only (`logs_hold_no_chat_text`, `a_sync_session_writes_one_audit_row_with_counts_only`) |
| Something on the never-synced list sent | Batches hold only the synced tables (`nothing_on_the_never_synced_list_is_sent`); a new table must be marked (`every_table_is_marked_synced_or_not`) |
| Sync switched off mid-session | The session ends at once and nothing is deleted (`turning_sync_off_ends_the_session_and_deletes_nothing`) |

### 5.10 Owner decisions

OD-11g: is sync wanted at all (yes / no / not now; safe default: no sync, nothing past the
design); once yes, what a delete does on the other computer (the default above; "delete on both" is
not built unless chosen). OD-11a gates it as well, and so does part 1's 72 h skip; C20 itself is
29.4 h, so it also needs the owner to lift the 24-hour limit for it.

### 5.11 Tests (from the kit, kept as the plan)

C20.2: `upgrade_gives_every_synced_row_a_unique_uid`, an upgrade of a copy of a large,
real-shaped database (10,000 messages, branches, attachments, artifacts): every row gets a unique
uid, counts unchanged, under 10 s on the PC; runs only after the backup; and
`an_older_build_refuses_the_upgraded_database_as_too_new` (the build before, `MIGRATIONS.first(len
- 1)` with A1.1's helper). C20.3: one log row per change;
`a_streaming_message_is_logged_only_when_finished`;
`applied_rows_are_not_sent_back_to_their_origin`; trimming keeps unacknowledged rows;
`every_table_is_marked_synced_or_not`. C20.4 and C20.9: catch-up of 10,000 messages in batches, a
repeated batch changes nothing, a child before its parent waits, two computers writing apart end
with the same messages, title last-writer-wins with skewed clocks, a device without `syncChats`
refused, a batch over 4 MiB ends the session, `tool_calls_are_never_run` (C20.9),
`nothing_on_the_never_synced_list_is_sent`, `logs_hold_no_chat_text`,
`a_sync_session_writes_one_audit_row_with_counts_only` and
`turning_sync_off_ends_the_session_and_deletes_nothing` (C20.4). C20.6: "Sync chats is off by
default and explains itself" in `MyComputers.test.tsx`. C20.8: `random_interleavings_converge`,
property tests on two in-memory databases that end with the same chats, messages and tombstones.
They live in `crates/store/tests/` and pass changes through C20.3's log and C20.9's apply.
`crates/store` adds `proptest`, a workspace dependency (Cargo.toml:169) that `crates/agent` and
`crates/policy` already use, to its dev-dependencies. The two-endpoint loopback with the real store
is an app-level test.

### 5.12 What this Mac cannot check, and the owner's step

Two real computers writing apart, and the timing on the PC: **H-16**. 1. Switch on Sync chats on
both computers. 2. Write a chat on each. 3. Disconnect them, edit the same message on both, then
reconnect. Expected: both lists match, the edit shows as two branches, and the backup taken before
the schema step restores cleanly.

### 5.13 Steps

| Id | What | Tier | Agent | Effort | Hours | Depends on |
|---|---|---|---|---|---|---|
| C20.1 | Sync design (DESIGN ONLY) | T4 | critical-builder | S (design rate) | 2.5 | CN1.19 |
| C20.7 | Words and docs | T1 | small-task | S | 1 | C20.1, CN3.9, CN3.10 |
| C20.2 | Schema step: global ids | T4 | critical-builder | M | 4.5 | C20.1, A1.1, A1.2, A1.5a, A1.5b, C2.5b, C2.5d, C2.5e |
| C20.3 | Schema step and module: change capture | T4 | critical-builder | M | 4.5 | C20.2 |
| C20.9 | Applying and merging received changes | T4 | critical-builder | L | 7 | C20.3 |
| C20.4 | The sync protocol and session over the link | T4 | critical-builder | L | 7 | C20.3, C20.7, CN3.10 |
| C20.5 | Attachments fetched when opened | T3 | heavy-builder | M | 3 | C20.4 |
| C20.6 | UI: the switch, the status line, the marks | T2 | builder | M | 2.5 | C20.4, C20.7 |
| C20.8 | Property tests and two-endpoint loopback | T3 | heavy-builder | M | 3 | C20.4, C20.9 |
| C20.10 | Sync security sweep: checklist tests and fixes | T4 | critical-builder | S | 3 | C20.5, C20.6, C20.8 |

C20.0 (asking OD-11g) is the owner's and is not a task. C20.4 is built against a store interface
with a fake, in parallel with C20.9; C20.8 joins them. C20.4 comes after C20.7 because its audit
row's Rust copy is tested against C20.7's words; C20.7 comes after CN3.10, whose fixes may touch
SECURITY.md; C20.2 needs A1.2 for the too-new words.

Chain: C20.1 (2.5) → C20.2 (4.5) → C20.3 (4.5) → C20.9 (7) → C20.8 (3) → C20.10 (3) = 24.5 h;
× 1.2 = **29.4 h**.

### 5.14 Skip decision

**Skipped: over 24 hours (estimate 29.4 h).** Also waits for OD-11a, OD-11g and CONNECT part 1
(itself skipped at 72 h). All C20 tasks are listed with `build_now` false.

---

## 6. Not built under the safe defaults

| Id | What it would be | Why not built | Brief design if the owner says yes |
|---|---|---|---|
| CN2.6 | Ask the router to open a port (UPnP / NAT-PMP / PCP) | OD-11e safe default: off, iroh's `portmapper` feature not compiled | Compile the feature behind a setting "Ask my router to open a port", off by default; tests that it stays off unless set; a 13.6 line for the router contact. T4 S, 3 h |
| CN2.7 | A relay on the owner's Cloudflare account (Worker and Durable Object) | OD-11b safe default does not choose Cloudflare; it needs the owner's account (an account and possibly money) | Speak iroh's relay protocol over WebSocket for the pinned version, read from iroh-relay's handshake and relay protocol source of that exact version, with an allow list of device ids; conformance tests against `wrangler dev`; a re-check at every iroh minor update. T4 L, 7 h |
| CN2.9a, CN2.9 | A password on the own relay instead of editing its list | OD-11c safe default: no | Design addendum first (CN2.9a, 2.5 h), then the build: a "Relay password" field under My own relay, kept in the keychain as `connect.relay-token`, never in settings or logs; the one-entry map carries it as iroh's relay auth token (confirm the API at the pinned version); pairing is still required (the Gatekeeper refuses an unpaired computer with the right password). T4 M, 4.5 h |
| CN2.10 | A full account service | OD-11c safe default: no account; it breaks the "no account" rule and needs a server the owner runs | Only ever a written design with costs, the rule changes and a threat model; never built without the owner's written approval. Design, 2.5 h at the flat rate (the kit marks the service itself XL) |

**If the owner says yes to one of these, it goes here in the order:**
- CN2.9a and CN2.7 come after CN2.1: CN2.7's conformance tests use part 2's relay client, and
  CN2.9a designs on its one-entry relay map. Neither shares a file with the rest of part 2, so
  neither waits for the away sweep; CN2.7 carries its own checklist pass.
- CN2.6 and CN2.9 come after the media sweep (CN3.10). Part 3 edits the same endpoint, connect
  settings and My computers page.
- CN2.10 needs nothing first.

**Shared files.** CN2.6, CN2.9 and C20 (C20.4, C20.6, C20.7, C20.8, and C20.10 if its sweep finds a
fault) edit some of the same files:
- `crates/connect/src/endpoint.rs`;
- `src-tauri/src/connect/mod.rs`;
- `src/components/settings/MyComputers.tsx`;
- `SECURITY.md`.

They wait for different owner decisions. Chaining them ahead of time would make one wait for a
decision it does not need, so the plan leaves them unchained. If more than one is approved, the main
session builds them one after another: CN2.6, then CN2.9, then C20. C20.1 carries that note.

The decisions behind these tasks (OD-11b, OD-11c, OD-11e) are still asked, from the table in 3.9,
with OD-11a. The owner's hand checks for them, if built, are in 3.12, step 5.

## 7. Cross-area dependencies

- **connect-p1 (CONNECT part 1, kit ids):** CN1.1 (iroh in Cargo.lock, for the guide), CN1.2
  (`settings.rs` with `ConnectSettings` and `DeviceEntry`, and the 64-hex device id), CN1.3 (the
  decoder test CN2.2 turns around), CN1.6 (link, endpoint, `Status`), CN1.8b (the computer provider
  row CN3.1 reuses, and the Studio skip and test CN3.1 turns around; reached through CN1.9), CN1.9
  (commands, DTOs, contract, the 300-character cap CN2.2 moves), CN1.10 (My computers page),
  CN1.11a (pairing dialogs), CN1.15 (the `CONNECT` words block), CN1.16a and CN1.16b (the kit's CN1.16, split by the connect-p1 area:
  README and CHANGELOG, then ARCHITECTURE, SECURITY and `Reason::MyComputers`; CN1.16b's docs test
  of the limits), CN1.17 (part 1's stays-home test, which CN2.8 runs again with the relay off, and
  `secrets_tests.rs`, which CN2.2 extends), CN1.19 (part 1's security checklist record and fixes,
  its last build-side task: CN2.1 starts after it, so every part 1 file CN2.1 edits is settled, and
  C20.1 starts after it because the kit wants part 1 built and used before sync is designed in
  detail).
- **E6 (one door for what the app sends out):** E6.1 (`crates/net` and its `Reason` list) and E6.4
  (the contacts page and `NETWORK_CONTACTS`), for the relay's row in CN2.12 (the kit's rule that every 13.6 row has a reason).
- **A1 and C2 (database safety), for C20 only:**
  - A1.1: the copy before an upgrade, in the 0.5.0 plan, and `Migrations::first(n)` for the
    older-build test.
  - A1.2: the start-up words for a database that is too new (`MigrationError::TooNew`), for
    C20.2's older-build test.
  - The kit's A1.5 and C2.5, which the backup-undo area splits (backup-undo.md, 3.14 and 4.14;
    the ids are in its task list, `.cache/added/backup-undo.json`).
    - A1.5a: the copy routine and daily copies.
    - A1.5b: a damaged database is boxed and recovered.
    - C2.5b: the backup writer.
    - C2.5d: staging and restore.
    - C2.5e: applying a restore at start.

## 8. Risks for builders and reviewers

- **iroh API names.** The kit cites iroh 1.6.0 (`RelayMap`, `RelayMode::Custom`,
  `Endpoint::home_relay_status`, `iroh::test_utils::run_relay_server`, the relay auth token). CN2.1
  and CN3.6 start by confirming each name in the pinned version's source; nothing is guessed.
- **Part 1's names.** `ConnectStatus`, `PairWindowDto`, `PairResultDto`, `connectSettings`,
  `connectDevices` (kept in part 1's `src-tauri/src/connect/settings.rs`) and the `connect_*`
  commands come from the kit's Connect plan 4.9. Part 1's task list does not spell out every one
  of them. CN2.1, CN2.2 and CN3.6 start by reading the merged
  part 1 code and use its real names wherever they differ. Part 1's decoder refuses QR flag bit 0
  (its CN1.3). CN2.2 is the one task that changes that.
- **One relay only** depends on iroh not dialling other relays on its own; the test with two test
  relays proves it, and the stripping in `link.rs` is the fallback.
- **The QR size rule** (311 characters) is a design choice for webcams, not a QR limit; the owner's
  H-12 is the real check.
- **Visitor jobs share the host's local lane.** CN3.7 changes `manager/lane.rs`, which is long and
  carefully tested; the reviewer should check that the host's own runs keep their order, their
  lease and their restart rules.
- **`src-tauri/src/lib.rs` in part 3.** CN3.7 adds its start-up sweep call beside the other
  start-up sweeps (lib.rs:541-544); CN3.1 changes the Studio manager's `StoreProviders` (:486).
  Neither depends on the other, so they can be built side by side: the edits are in different
  places, CN3.7 (order 1012) is meant to merge first, and whichever merges second rebases and
  keeps both. Chaining them would push part 3 past 24 hours.
- **The follow path for a picture that answers `Job`** is believed kind-blind (manager.rs:1579-1605,
  :1651-1690); CN3.1 confirms it before relying on it.
- **CN3.12 touches only three places of `studio/manager.rs`** (`company_tag`, the paid check,
  `record_end`'s charge rule) and `company_of` in `manager/video.rs`. CN3.7 edits `manager.rs` and
  `manager/lane.rs` after it; the reviewer should check that neither changes how a cloud or local
  run is charged or worded.
- **Files shared with other areas** (found by comparing every task's files with the other areas'
  task lists; the main session orders these against this plan):
  - `src-tauri/src/studio/errors.rs` (CN3.12): engine D9.2a and D9.4 to D9.9; languages-ci C22.5b
    (Studio's errors keyed for translation: whichever comes second keys or words the other
    computer's branches too); studio C9.1, C9.4b, C13.3, C13.5.
  - `src-tauri/src/studio/manager.rs` and `manager_tests.rs` (CN3.12, CN3.7): backup-undo A1.5c
    (start-up sweeps set files aside after a database is replaced; `connect-visitors` is not one of
    those sweeps, because no database row ever names its files and they belong to a job for another
    computer, so CN3.7 empties it at start as designed); make-and-voice C6.4a (only if it needs a
    helper there).
  - `src-tauri/src/studio/manager/lane.rs` (CN3.7, and CN3.10 if its sweep finds a fault): studio
    C9.1, C9.4b, C13.5.
  - `src-tauri/src/studio/commands.rs` (CN3.1): make-and-voice C6.4a; studio C9.1, C9.4b, C13.3.
  - `src-tauri/src/studio/deps.rs` (CN3.1; CN3.5 and CN3.10 for fixes): network-safety E6.2d, which
    moves the endpoint clients into `crates/net`; CN3.1's `studio_company` and `paired` field follow
    wherever E6.2d moves them.
  - `src/components/studio/types.ts` (CN3.12): studio C7.1, C9.2, C9.4, C9.4i; make-and-voice
    C6.4a. `src/store/studio.ts` (CN3.12): studio C8.2, C8.4.
  - Studio screens (CN3.4): `ModelSheet.tsx` and its test, screens B20.2; `RunCard.tsx` and its
    test, studio C9.2, C9.5; `Viewer.tsx` and its test, screens B20.1 and studio C9.5, C13.3, C13.4.
  - `crates/net/src/lib.rs` (CN2.12): network-safety E6.1 (which creates it) and automation C19.3b.
  - Voice (CN3.2; CN3.11; CN3.5 for fixes): `src-tauri/src/voice/commands.rs`, `prefs.rs`,
    `contract_tests.rs`, and `src/components/voice/api.ts`, `api.test.ts`, `types.ts`,
    `contract.json`: engine D8.2b, D8.2c, D8.3a; make-and-voice C11.2, C11.6, C11.10, C21.5a,
    C21.5d, C21.6, C6.6b; A8.2.
  - Settings → Voice (CN3.4, CN3.3, CN3.11): `VoiceSettings.tsx` and its test: engine D8.3b; screens
    B16.1, B16.2, B16.3, B19.3; A8.2.
  - Dictation (CN3.3 only): `src-tauri/src/dictate/commands.rs` and `src/lib/dictate/api.ts`, engine
    D7.2 and make-and-voice C12.1; `src/store/dictate.ts`, B20.3; `DictateCard.tsx`, screens B19.2b
    and B4.1; `TalkPanel.tsx`, engine D7.3, D8.2b, languages-ci C22.2b8, A10, A8.1, A8.3, B5.1 to
    B5.3.
  - C20: `crates/store/src/schema.rs` (C20.2, C20.3), with ask-my-folder C1.3, automation C14.2 and
    C18.2, make-and-voice C21.3, network-safety E2.2 and E2.6, projects-prompts B13.2, C3.2a and
    C3.9, studio C9.4a, and A1.1: each schema step takes the next free number at the end of
    `MIGRATIONS` when it is built. `crates/store/src/lib.rs` and `chats.rs` are edited by many other
    tasks too. `FolderChip.tsx` (C20.6): languages-ci C22.2b7, projects-prompts B14.4 and C3.4d,
    screens B16.5, B1.1. `docs/SPEC.md` and `docs/MILESTONES.md` (C20.7): many areas' docs tasks.
  - `SECURITY.md` (CN2.8, CN2.12, CN3.9, CN3.10, C20.7, C20.10), `Cargo.toml`, `Cargo.lock` and
    `THIRD-PARTY-NOTICES.md` (CN2.1, C20.2, C20.8): many areas.
- **C20's schema steps** are the riskiest work in this file: append-only, tested with data, tried
  on a copy of the owner's data folder, never the real one.

## 9. Honest limits

- Nothing here can be built before the owner answers OD-11a, lifts the 24-hour limit for CONNECT
  part 1 (72 h), and part 1 lands. A yes on OD-11a alone builds nothing.
- Part 3 fits in 24 hours only under OD-11f's safe default; with OD-11f yes, CN3.3 and CN3.11 also
  need the limit lifted (27.6 h).
- No test contacts n0's relay or any outside server; real relay behaviour is the owner's to see.
- Two-computer behaviour, the Windows PC and a rented relay server are the owner's.
- Part 3's results through a relay may be slow for long videos; there is no resume of a broken
  transfer (a failed job is run again).
- Part 4 is designed briefly and skipped for size.

**Questions for the owner, in the order to ask them:**

1. OD-11a: may Connect listen on the home network while switched on? And, with it: may CONNECT
   part 1 go past the 24-hour limit (72 h)? Both are needed before anything in this file is built.
2. OD-11b: which relay for use away from home? The plan ships none switched on and offers n0's free
   relay (one region the person picks) and My own relay; Cloudflare (CN2.7) needs the owner's
   account and is not built.
3. OD-11c: a relay password or an account service instead of pairing? The plan builds neither.
4. OD-11e: may harnessUI ask the router to open a port? The plan does not.
5. OD-11f: may recordings and voice samples go to your own other computer, to be processed there and
   deleted? The plan keeps them on this computer. A yes also needs the 24-hour limit lifted for
   CN3.3 and CN3.11 (27.6 h).
6. OD-11g: is chat sync wanted, and if so, what does a delete do on the other computer? The plan
   builds nothing past the design; C20 is 29.4 h and needs the limit lifted as well.
7. Not decisions, but the owner's to choose: which n0 region, and whether to rent a server for an
   own relay (money).
