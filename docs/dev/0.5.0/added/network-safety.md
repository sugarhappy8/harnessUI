# Added to 0.5.0: network safety

One door for everything the app sends out, a browser profile per chat, the audit log and delete
words, and Allow all after reading a web page.

- Task: PLAN-network-safety | T4 | critical-builder | opus | mode: DESIGN ONLY (fix round 1)
- Written: 2026-12-10, on `claude/0.5.0-plan` at `18d896e` (the same commit as `claude/0.5.0`).
  Every "today" line below cites that commit.
- Items: E6.1-E6.5 with the E6 CI line, E4, E2.2-E2.5, E2.6, E10.4, E10.3 (a pointer), A2.2-A2.3
  (a pointer). The owner wants the whole kit shipped as one release, so everything planned here
  is part of 0.5.0. The kit filed these under other releases; this plan replaces those entries in
  [design.md, Not in 0.5.0](../design.md#not-in-050).
- Tasks: `.cache/added/network-safety.json` (20 entries, orders 1000-1180).
- Kit text: `build-kit/sections/E-reliability-safety.md` (E2, E4, E6, E10),
  `build-kit/sections/A-fixes.md` (A2), `build-kit/sections/F-owner.md` (F5, F7, decisions).

## 1. Summary and shared rules

### 1.1 What is planned

| Item | Tasks | Longest chain | Item time (chain x 1.2) | Gate | Built now |
|---|---|---|---|---|---|
| E6.1-E6.5 (one door, the page, DNS in the offline test) and E6.7 (CI line) | 9 | E6.1 7 h, E6.2b 5 h, E6.3 1 h, E6.5 3 h = 16 h (E6.2a or E6.2d give the same) | 19.2 h | safe default (E6-D2); E6.7 waits on OD-45 | 8 of 9 |
| E4 (a browser per chat, the real address, five more languages, its SECURITY.md section) | 5 | E4.1 7 h, E4.3 7 h, E4.5 1 h = 15 h | 18 h | safe default (OD-31, E4-D2) | 5 of 5 |
| E2.2-E2.5 (audit details removed on delete, 4 KB cap, secure delete, words) | 4 | E2.2 7 h, E2.4 7 h, E2.5 2.5 h = 16.5 h | 19.8 h | safe default (OD-6, E2-FP) | 4 of 4 |
| E2.6 (time limit, Erase audit history) | 1 | 7 h | 8.4 h (28.2 h if timed together with E2.2-E2.5, see 5) | ask before starting (OD-6) | 0 of 1 |
| E10.4 (Intel Mac with Metal picked by hand) | 1 | 1.5 h | 1.8 h | safe default (OD-34 = keep) | 1 of 1 |
| E10.3 | 0 | - | - | built as D3.1 by the engine area | - |
| A2.2-A2.3 | 0 new | (A2.2 3 h, A2.3 1 h, for information) | (4.8 h) | already in `tasks-all.json`, waiting on OD-3 | - |

No item is over 24 hours, so nothing is skipped for time. E6.7 and E2.6 are planned in full and
wait for the owner.

E6-D2, E4-D2 and E2-FP are the three questions that the kit's overview lists as "not yet rows in
F-owner.md" (E6 decision 2, E4 decision 2, E2's fingerprint question). The main session gives them
numbers OD-46 onward when it first adds them to `F-owner.md`; until then this plan uses these
labels.

### 1.2 Rules for every task here

- One branch per lane, cut from `claude/0.5.0`; the main session merges. Commits start with the
  task id. Nothing here touches `.github/workflows/` except E6.7, which has its own branch from
  `main` (`claude/0.5.0-ci-network-check`) and a draft PR.
- Never run the dev app against `~/Library/Application Support/io.github.sugarhappy8.harnessui`
  (the installed app's live data) and never use `~/harnessUI` as a test path. Database steps are
  tried on a copy in the scratch folder, and the copy is deleted afterwards. Never print what a
  copy holds; counts only.
- Schema steps: append at the end of `MIGRATIONS` (`crates/store/src/schema.rs:656-662` today
  holds V1-V5) with the next free number at build time. Never edit a shipped step. Tests use
  `MIGRATIONS.len()` and A1.1's `Migrations::first(n)` to upgrade a database that already holds
  data. A1.1 (the copy before an upgrade) is merged first.
- Words go in `src/lib/words.ts` in a block commented with the release and item, for example
  `// 0.5.0 (E6.4): Settings → What this app contacted.` The kit's word blocks are the starting
  text; where this plan changes a word, the change is listed in the item's section.
- A new Tauri command goes in every place: the handler with `crate::commands::only_main_window`,
  `src-tauri/commands.list`, `src-tauri/capabilities/main.json`, `generate_handler!` in
  `src-tauri/src/lib.rs`, `src/lib/ipc.ts`, `src/lib/types.ts`, a case in `src/lib/ipc.test.ts`, a
  case in `e2e/preview/mock/ipc.ts`. There is no `contract.json` for these areas.
- Tests: "existing tests pass unchanged" means their assertions never change. Where a signature
  changes, a test's call site gets the added argument, field or type, and nothing else.
- The app must keep working offline, and nothing here adds a call home. The new contact list is
  memory only. No new listener is opened anywhere.
- Screenshots for visible changes at 1200x800, 1024x768 and 720x480, light and dark, with
  `--strict`. Never committed.
- Files that several of these tasks edit, and how they are ordered: section 10.

## 2. E6.1-E6.5: one door for everything the app sends out

Connects to [design.md, E6.6](../design.md#e66-architecturemd-136-claims-one-network-module),
which makes ARCHITECTURE 13.6 honest about today first.

### 2.1 What you get

Every web request the app's own code makes goes through one small crate that knows why it is
being made. Settings gains a page, **What this app contacted**, that lists each time the app tried
to reach another computer since it started: when, why in plain words, and the address (scheme,
host and port only). A script fails the checks if anyone adds a web client outside that crate, and
the offline test can also catch DNS lookups.

### 2.2 Today

- Ten places outside tests build their own `reqwest` client: `crates/agent/src/client.rs:361`,
  `crates/mcp-host/src/http.rs:35`, `crates/models/src/hf.rs:786` (and the test-support
  `for_test` at `:813`, under `cfg(any(test, feature = "test-support"))`),
  `crates/reverse/src/install.rs:97`, `crates/runtime/src/llama/server.rs:238`,
  `crates/runtime/src/packs.rs:183`, `crates/search/src/fetch.rs:375`,
  `crates/search/src/provider/mod.rs:379` and `src-tauri/src/hub.rs:2078`. The kit's count of 13
  includes three builders inside test modules (`mcp-host/src/http.rs:182`,
  `search/src/fetch.rs:725` and `:745`).
- `server.rs:238` sits in the public `loopback_client_builder()` (`:237`), which returns a
  `reqwest::ClientBuilder`. Its users: `server.rs:282`, `llama/tts.rs:211`, `llama/asr.rs:101`,
  the sharing proxy (`src-tauri/src/share/proxy.rs:1402`), and four integration-test files:
  `crates/runtime/tests/loopback_client.rs:11,90` (it already pins "no proxy, no redirects"),
  `crates/runtime/tests/llama_endpoints.rs:16,81` (its helper at `:80` is declared
  `-> reqwest::Client`), `crates/runtime/tests/llama_server.rs:20` (four calls) and
  `crates/agent/tests/llama_memory.rs:39,199`.
- `packs.rs` builds its client in two entry points. `install_files` (`:541`, client at `:551`) is
  used by the engine packs (`install`, `:532`, called from `src-tauri/src/packs_cmd.rs:252`) and by
  Studio's Windows engine pack (`crates/runtime/src/sd/engine.rs:207`, its `InstallSpec` at `:197`;
  ARCHITECTURE 13.6 puts that download under "Studio on this computer"). `download_verified`
  (`:204`) is used by the reverse-engineering tools (`crates/reverse/src/install.rs:181`) and the
  agent's own Chrome for Testing download (`crates/browser/src/own.rs:570`, from
  `storage.googleapis.com`, `own.rs:29`). That last download has no row in ARCHITECTURE 13.6
  (`ARCHITECTURE.md:1356-1371`) and no reason in the kit's list. In-file tests call
  `download_verified` (`packs.rs:763`) and `install_files` (`:915`, `:949`, through `sd_spec` at
  `:897`).
- The agent decides "this computer" with `cloud::url_place` (`crates/agent/src/cloud.rs:103-148`):
  `localhost` in any case, 127.0.0.0/8 and 0.0.0.0, ::1 and ::, and the IPv4-mapped forms of those
  (`[::ffff:127.0.0.1]`, whose `is_loopback()` in std is false). `endpoint_url` (`cloud.rs:67-95`)
  first rewrites `localhost.` to `localhost` (`:87-93`) and gives a bare `host:port` an
  `http://`. `ClientConfig.loopback` (`client.rs:91`) comes from that rule (`:125`, `:155`), but it
  is a public field: `src-tauri/src/runtime_manager.rs:1651` sets it, and
  `crates/agent/tests/proxy.rs:53`, `redirects.rs:21` and `media_redirects.rs:65` turn it off for
  servers on 127.0.0.1. `loopback_detection` (`client.rs:1843-1853`) and `places_from_addresses`
  (`cloud.rs:1065-1106`) pin the rules.
- Redirect rules live in custom policies: `crates/agent/src/client.rs:332` and
  `crates/mcp-host/src/http.rs:47` (same origin only), `crates/runtime/src/packs.rs:187` (allowed
  hosts only, at most five), `crates/search/src/provider/mod.rs:389` (same host, no step down from
  https, at most three). Tests pin the first two (`crates/agent/tests/redirects.rs`,
  `media_redirects.rs`; `mcp-host/src/http.rs:181`, whose own client at `:182` is built from
  `same_origin_redirects()`); nothing pins the search provider's rule.
- The builder methods used at those sites are: `redirect`, `user_agent`, `connect_timeout`,
  `no_proxy`, `timeout`, `read_timeout`, `referer`, `pool_max_idle_per_host` and `dns_resolver`.
- `#[cfg(test)]` also marks single helpers high up in production files (`packs.rs:167`
  `host_allowed`, `hub.rs:1626` `removal_plan`), far above the production builders (`packs.rs:183`,
  `hub.rs:2078`) and the real test modules (`packs.rs:705`, `hub.rs:2247`).
- Integration tests (`crates/*/tests/`) and `src-tauri/src/share/tests.rs` (seven builders) make
  their own clients; files named `tests.rs` or `*_tests.rs` are always declared under
  `#[cfg(test)]` here.
- The updater plugin makes its own requests (`src-tauri/src/updates.rs:41`, registered at
  `src-tauri/src/lib.rs:719`). The MCP transport takes the app's client
  (`crates/mcp-host/src/connection.rs:565`, `StreamableHttpClientTransport::with_client`).
- `e2e/m8_offline.py:61-79` lists the 17 Settings pages; the test sees only what goes through its
  refusing proxy, not DNS lookups. `docs/MILESTONES.md:302-307` names both gaps as known issues.
- `scripts/check-spawn.sh` and its CI line (`.github/workflows/ci.yml:74`) are the model for the
  new check. It searches whole files and uses `// spawn-ok:` marks for exceptions, even in
  integration tests (`crates/agent/tests/llama_agent.rs:94`).

### 2.3 The net crate (E6.1)

A new workspace crate `crates/net`, added to `members` in the root `Cargo.toml`. It depends only on
crates already in `Cargo.lock`: `reqwest` 0.13.5 (same features as the workspace), `url`, `tokio`
if needed, and `hyper-util` 0.1.21 with `client-proxy` and `client-proxy-system` (already compiled
through reqwest's `system-proxy` feature). Run `cargo deny check` and `python scripts/notices.py`
anyway and confirm nothing new appears.

E6.1 also adds `net = { path = ... }` to the eight crates that will use it (`runtime`, `reverse`,
`browser`, `models`, `search`, `agent`, `mcp-host`, `src-tauri`), so that the later tasks never
touch a `Cargo.toml`. An unused path dependency is harmless until the move lands.

The surface, in short:

- `pub enum Reason`, one per row of ARCHITECTURE 13.6: `ModelSearchAndDownload`,
  `BackendDownload`, `CatalogRefresh`, `UpdateCheck`, `RemoteEndpoint`, `RemoteMcpServer`,
  `LocalEndpointProbe`, `WebSearch`, `ReadingSources`, `Studio`, `StudioOnThisComputer`, `Voice`,
  `SpeechModel`, `ReverseEngineeringDownload`, plus **`AgentBrowserDownload`** (new: the Chrome for
  Testing download). E6.1 adds the matching row to 13.6: "Agent browser download | the person
  clicks Download in Settings → Browser on a Mac with no browser installed |
  `storage.googleapis.com`, the pinned Chrome for Testing build". `Reason::ALL`, `as_str()` (the
  id the page uses) and `table_name()` (the 13.6 row name, without the version in brackets;
  `SpeechModel` maps to "Speaking instead of typing").
- `pub enum Place { ThisComputer, LocalNetwork, Internet }` and `pub fn place(&Url) -> Place`: the
  agent's rules of `cloud.rs:103-148`, moved here as they are, not rewritten. E6.2d makes
  `cloud::url_place` call it, so "this computer" means one thing everywhere. `place` does not
  rewrite `localhost.` (with the final dot, the system asks a name server, so it is `Internet`);
  the agent keeps rewriting it before it asks, as today.
- `pub fn client(reason) -> NetBuilder` and `pub fn loopback() -> NetBuilder`. `NetBuilder` has
  exactly the nine methods listed in 2.2 plus `build() -> Result<NetClient, reqwest::Error>`, so
  callers keep their error handling (`map_err`, `expect`, `HfError::from`). Nothing else is set:
  no default headers, no new user agent, the system proxy stays on unless `no_proxy()` is called,
  and with no `redirect` call the rule is reqwest's default (follow up to 10). A loopback builder
  always builds with no proxy and no redirects, whatever else is called on it, and pins `localhost`
  to 127.0.0.1 and ::1 with reqwest's `resolve_to_addrs`, so no name server is asked.
- `pub enum Redirect { None, Limited(usize), Custom(Arc<dyn Fn(&Hop) -> HopDecision + Send + Sync>) }`
  where `Hop` gives the status, the next URL and the previous URLs, and `HopDecision` is
  `Follow`, `Stop` or `Error(String)` (`Error` becomes reqwest's redirect error, so
  `is_redirect()` stays true). `net` turns this into reqwest's policy itself, so it knows whether a
  hop is followed and notes only followed hops. The four custom policies of 2.2 become
  `Redirect::Custom` closures with the same logic, in their own crates.
- `NetClient` (cheap to clone) has `get`, `post`, `put`, `delete`, `head`, `request(method, url)`
  and `execute(request)`. The first five call `request`. Each notes the contact before it returns
  reqwest's `RequestBuilder` (or sends), so callers keep chaining `bearer_auth`, `json`, `header`
  and `send`. `reason()` returns the client's reason, or `None` for a loopback client, so a
  caller's test can check the reason without a network. There is no `Deref` and no public inner
  client, so a caller cannot slip past the note. One narrow exception: `library_parts()` returns
  the inner `reqwest::Client` plus a `Noter`, for rmcp's transport (2.4, group d); the check script
  allows it only in `crates/mcp-host`.
- **How a loopback client refuses.** `request(method, url)` reads the URL first. For a loopback
  client and a URL whose host `place` does not call this computer, it hands reqwest a URL with no
  host instead, which reqwest refuses while building the request
  (`reqwest-0.13.5/src/into_url.rs:37`). So `send()` fails at once with an error whose
  `is_builder()` is true, and no connection is tried (`async_impl/request.rs:521-524`).
  `execute(request)` refuses the same way by swapping the request's URL for one whose scheme
  reqwest refuses before connecting (`async_impl/client.rs:2620-2628`). The check reads the URL,
  so IP literals are covered (a resolver never sees them); with no proxy and no redirects, the
  URL's host is the only place a loopback client can go.
- **What is noted.** A contact whose host `place` calls this computer is never noted, whichever
  client made it. The engines, a local endpoint such as Ollama on 127.0.0.1 or 0.0.0.0, and the
  local probe stay off the page, which lists contacts with other computers. Every other request
  and every followed redirect hop is noted.
- `pub fn note_outside(reason, &Url)`: notes a contact made by a client the app does not own (the
  updater plugin).
- `pub fn system_proxy_applies(&Url) -> bool`: hyper-util's system matcher
  (`Matcher::from_system()`: proxy variables, the Windows registry, macOS network settings; not PAC
  or WPAD), built at most once a minute. Used by E4.3.
- `pub fn contacts() -> Vec<Contact>`, newest first. `Contact { at_ms, reason, scheme, host,
  port, count }`. A note keeps only those fields: never the user name, password, path, query,
  fragment, headers or body. The log is a ring of 500 behind a `Mutex` whose poisoning is
  ignored (a note must never fail a request). A note for the same reason, scheme, host and port as
  one of the last 20 entries within 60 seconds raises that entry's `count` and time instead of
  adding a row, so one model download does not push everything else out.
- Tests use their own log (`client_with_log`, `note_outside_to`, hidden from docs) so parallel
  tests do not share the global ring. Because contacts with this computer are never noted, tests
  reach their 127.0.0.1 servers through made-up names (`noted.test`) that `dns_resolver` maps to
  127.0.0.1.

Log lines from `net` (debug level only) carry the reason and host, never a path or query.

### 2.4 Moving every client (E6.2a-E6.2d)

The kit asks for one PR per group. This plan has four groups, not five, because the reverse
preflight (`install.rs:97`) and the `download_verified` caller (`install.rs:181`) are in the same
file, so reverse joins the runtime group. No group edits `crates/net`, any `Cargo.toml` or
`Cargo.lock`. If a group needs a builder method that E6.1 did not provide, it stops and reports.
Each group runs its crates' tests before and after.

| Site today | Group | Reason | Kept exactly |
|---|---|---|---|
| `runtime/src/llama/server.rs:237` `loopback_client_builder()` | a | stays public as a thin wrapper: `pub fn loopback_client_builder() -> net::NetBuilder { net::loopback() }`; its users (`server.rs:282`, `tts.rs:211`, `asr.rs:101`, `share/proxy.rs:1402`) keep calling it; `tts.rs`'s `fn client` and the proxy's `Shared.client` (`proxy.rs:1328`) hold a `net::NetClient` | no proxy, no redirects, each caller's timeouts |
| `runtime/src/packs.rs:183` `client_for(hosts)` becomes `client_for(reason, hosts)` | a | `InstallSpec` gains `reason`: `install` (`:522`, the backends from `packs_cmd.rs:252`) passes `BackendDownload`, `sd/engine.rs:197` (Studio's Windows engine pack) passes `StudioOnThisComputer`; `download_verified` gains a first `reason` argument: `ReverseEngineeringDownload` (`install.rs:181`), `AgentBrowserDownload` (`own.rs:570`) | redirects only to the given hosts, at most five |
| `reverse/src/install.rs:97` preflight HEAD | a | `ReverseEngineeringDownload` | user agent, 15 s connect, 30 s total, no redirects |
| `models/src/hf.rs:786` API and download clients | b | `HfConfig` gains `reason` (default `ModelSearchAndDownload`); the two full `HfConfig` literals in `hub.rs` (`:102`, `:578`, the token check) set it | user agent, no redirects, 20 s connect, 60 s read |
| `models/src/hf.rs:813` `for_test` | b | `net::loopback()` (its servers are on 127.0.0.1) | no proxy, no redirects |
| `hub::hf_client` (`src-tauri/src/hub.rs:96`) and its 23 callers | b | a new `hub::hf_client_for(app, reason)`: `StudioOnThisComputer` in `studio/{import,local_cmd,local_models,loras,setup_cmd}.rs`, `Voice` in `voice/search.rs`, `SpeechModel` or `ModelSearchAndDownload` in `downloads.rs:2350` by the download's kind | token and mirror rules unchanged |
| `src-tauri/src/hub.rs:2078` catalog refresh | b | `CatalogRefresh` | user agent, default redirects and system proxy |
| `src-tauri/src/updates.rs` (plugin client) | b | `note_outside(UpdateCheck, endpoint)` just before each check | nothing else changes |
| `search/src/fetch.rs:375` guarded fetcher, per hop | c | `ReadingSources`; `Fetcher::with_reason(Reason::Studio)` at `src-tauri/src/lib.rs:492` for Studio's fetches | pinned resolver, no proxy, no redirects, no referer, no idle pool |
| `search/src/fetch.rs:725`, `:745` (two clients inside the test module) | c | `net::loopback()` with the same timeouts | they make a timeout and a refused-connection error for `Fetcher::failure` |
| `search/src/provider/mod.rs:379` | c | `WebSearch` | local: no proxy, no redirects; else the same-host rule |
| `agent/src/client.rs:361` `OpenAiClient::new` | d | always `net::client(config.reason)`: with `config.loopback`, `no_proxy()` and `Redirect::None` (today's exact settings, not `net::loopback()`, because the flag is public and set by hand, 2.2); otherwise the same-origin rule as `Redirect::Custom` and `no_proxy()` for a local network address, as today. `ClientConfig.reason` defaults to `RemoteEndpoint`; `Studio` comes through a new `providers::client_from_with_reason`, used at `src-tauri/src/studio/deps.rs:359`. `with_http_client` takes a `net::NetClient`. `cloud::url_place` calls `net::place` | same-origin redirects, no proxy for this computer and the local network |
| `mcp-host/src/http.rs:35` `build_client` | d | `RemoteMcpServer`; `same_origin_redirects()` returns a `net::Redirect`, so the test at `:182` builds its client with `net::client(Reason::RemoteMcpServer)` | same-origin 307/308 only, at most five, 15 s connect, read limit, no idle pool, user agent |

Signatures that many callers use stay as they are (`Fetcher::new(user_agent)`,
`providers::client_for`, `hub::hf_client`, `loopback_client_builder`), with a default reason, so
files that other lanes edit (`chat.rs`, `mcp_cmd.rs`, `evals/commands.rs`) are not touched.

Test call sites that change, assertions unchanged: `packs.rs:763` (the reason argument),
`packs.rs:899` in `sd_spec` (the `reason` field), `crates/runtime/tests/llama_endpoints.rs:80`
(its helper returns `net::NetClient` instead of `reqwest::Client`), `mcp-host/src/http.rs:182`
and `search/src/fetch.rs:725`, `:745` (their clients come from net).
`crates/runtime/tests/loopback_client.rs` (the pin on no proxy and no redirects, now through
net), `crates/runtime/tests/llama_server.rs` and `crates/agent/tests/llama_memory.rs` compile and
pass unedited: what they chain (`timeout`, `pool_max_idle_per_host`, `build`, then `get`, `post`,
`bearer_auth`, `json`, `send`) is all there.

rmcp's transport needs a `reqwest::Client` (`crates/mcp-host/src/connection.rs:565`). Group d
wraps it in a small type in `crates/mcp-host` that implements rmcp's `StreamableHttpClient`
(rmcp 3.9.0, `transport/streamable_http_client.rs:474`) by noting and then calling reqwest's own
implementation (`transport/common/reqwest/streamable_http_client.rs:68`).

`LocalEndpointProbe` exists to match its 13.6 row; the probe goes to 127.0.0.1, so it is never
noted.

### 2.5 The check script, its test and its CI line (E6.3, E6.7)

`scripts/check-net.sh [root]`, in the style of `scripts/check-spawn.sh`. The root is the repo root
found from the script's own path, as check-spawn.sh does, unless a folder is given. It searches the
`*.rs` files under `crates` and `src-tauri/src` for:

- `reqwest::Client::builder`, `reqwest::Client::new`, `reqwest::Client::default`, `reqwest::get(`,
  `ClientBuilder::new(`, `ClientBuilder::default(`, `reqwest::blocking::`;
- `StreamableHttpClientTransport::from_uri` (rmcp would make its own client);
- in a file that mentions `reqwest`, a bare `Client::builder(`, `Client::new(` or
  `Client::default(` preceded by a character that cannot be part of a name, written
  `(^|[^A-Za-z0-9_])`, not `\b`, so macOS grep reads it like GNU grep (`OpenAiClient::new` does
  not match);
- `library_parts(` outside `crates/mcp-host` and `crates/net`.

It skips `crates/net/`, any `tests/` folder, files named `tests.rs` or ending in `_tests.rs`, lines
that are only a comment, and lines carrying `// net-ok: <reason>`. It does not look for test
modules by `#[cfg(test)]`: that attribute also marks single helpers high up in production files
(2.2), so a rule built on it would hide the production code below them. A client inside an in-file
test module comes from net (2.4 moves the three that exist) or carries `// net-ok:`. The script
prints every hit as `path:line` and exits 1, or prints one pass line.

`scripts/check_net_test.py` (standard library) is its repeatable test. Each case copies the script
into a temporary tree and runs it there with relative paths, so Git Bash, WSL's bash and macOS bash
all work. The tree holds files shaped like today's code: a packs.rs-like file (a `#[cfg(test)]`
helper near the top, a builder below it, a test module at the end), a hub.rs-like file, a builder
in an unmarked test module, a marked one, files under `tests/` and named `tests.rs` and
`x_tests.rs`, a comment line naming a builder, `OpenAiClient::new(`, `library_parts(` in another
crate and a builder inside `crates/net`. Cases:
`test_a_builder_below_an_early_cfg_test_helper_is_caught`,
`test_an_unmarked_builder_in_a_test_module_is_caught`,
`test_marked_lines_test_files_and_comments_pass`, `test_names_that_end_in_client_are_not_clients`,
`test_library_parts_outside_mcp_host_is_caught`, `test_a_root_folder_can_be_given` and
`test_a_clean_tree_passes`.

E6.3 also rewrites the first paragraph of ARCHITECTURE 13.6 to claim the one module and the check,
extends E6.6's `test_network_section_claims_only_what_exists` so that a claim of the check also
needs `scripts/check-net.sh`, and removes the sentence about one network module from the known
issues at `docs/MILESTONES.md:302-307`. Other areas keep adding web clients through
`net::client` (section 12), so the main session runs `bash scripts/check-net.sh` and
`python3 -I scripts/check_net_test.py` again at the release gate, after every lane has merged.

E6.7 adds two lines to `.github/workflows/ci.yml`: `- run: bash scripts/check-net.sh` right after
`:74`, and `- run: python3 -I scripts/check_net_test.py` with the other script tests (`:78-102`).
It is a workflow change, so it waits for the owner's yes on OD-45, starts from F5.2's
`docs/dev/0.5.0/ci-proposals/network-check.yml.txt`, gets a T4 read, and goes on its own branch
from `main` with a draft PR. Because `main` has no `scripts/check-net.sh` until the release merges,
the owner merges this PR after the release PR.

### 2.6 The page (E6.4)

- Command `list_network_contacts` returns `net::contacts()` as
  `{ atMs, reason, scheme, host, port, count }` items. All places in 1.2.
- `src/components/NetworkContacts.tsx` (new file): the intro, a table When / Why / Address, newest
  first, "2 minutes ago" with the full time as a tooltip, `×3` after the address when `count` is
  more than 1, the "not in this list" line, a Refresh button, and the empty state. It loads when
  the tab opens and on Refresh.
- Placement: E6.4 comes after B15.3 (the kit names B15 for this page, and the screens plan asks
  every added page to come after B15.3). Add `{ value: "network", label: NETWORK_CONTACTS.tab,
  group: "advanced", keywords: [...] }` to `SETTINGS_SECTIONS` in `src/components/settings/sections.ts`
  right after `audit`, raise the page counts in `sections.test.ts` by one, and add the page's
  content panel to `src/components/SettingsDialog.tsx`. Add the label to `SETTINGS_PAGES` in
  `e2e/m8_offline.py` (one more entry than before; other areas add pages too) and a reply to
  `e2e/preview/mock/ipc.ts`.
- Words: the kit's `NETWORK_CONTACTS` block, with four changes. The intro says the app **tried**
  to reach another computer (a note is written before sending, so a failed try is listed too).
  `reason` gains `AgentBrowserDownload: "Downloading the agent's browser"`.
  `StudioOnThisComputer` reads "Studio, getting a model or its engine" (Studio's Windows engine
  pack is noted under it). A `refresh: "Refresh"` word is added.
- 720x480: the table scrolls inside the page; a long host is cut with an ellipsis and shown whole
  in a tooltip; the intro and the outside line wrap.
- Docs: ARCHITECTURE 13.6, one sentence on the page; CHANGELOG Added (the page) and Known limits
  (the list does not cover the agent's browser, git, the update download, MCP programs or terminal
  commands, and it is cleared when the app quits); SECURITY.md "## Secrets and privacy", right
  after "Every network use is listed in ARCHITECTURE.md 13.6" (`SECURITY.md:506-507`): a short
  paragraph pointing to the page and saying what it keeps (when, why, scheme, host, port; never
  what was sent); README.md's privacy bullet (`README.md:5`): one sentence naming the page.

### 2.7 DNS in the offline test (E6.5)

- `e2e/dns_recorder.py` (new file): listens on UDP and TCP port 53 of 127.0.0.1, writes every
  question name to a file, and answers "no such name". `--self-test` uses a free high port, sends
  one crafted question and checks it was recorded and refused. It runs on this Mac.
- `e2e/m8_offline.py --namespace`, run as `xvfb-run -a unshare -rnm python3 -I e2e/m8_offline.py
  --namespace` (the X server stays outside, everything else inside). Inside the namespace it
  first brings the loopback link up (`ip link set lo up`; a new network namespace starts with it
  down, which the kit does not mention), bind-mounts a `resolv.conf` that names 127.0.0.1, starts
  the recorder, then starts the dev server, tauri-driver and the app as it does today. It fails if
  any question other than `localhost` was asked, and fails loudly if the namespace cannot be made.
- On Ubuntu 24.04 the run first needs `sudo sysctl -w kernel.apparmor_restrict_unprivileged_userns=0`.
  `e2e/README.md` says so.
- `docs/MILESTONES.md:302-307`: the DNS known issue is rewritten to say the offline gate sees DNS
  lookups in its Linux `--namespace` run (E6.5 comes after E6.3, which edits the same lines).
- The namespace part is Linux only. It is written and reviewed on this Mac, and the run is left to
  the owner (WSL) or to E7.3-ci, so neither the PR nor CHANGELOG claims that it ran.

### 2.8 App rules and decisions

- Works offline, no telemetry, data stays here: the log is memory only, never written, never sent,
  cleared when the app quits (E6-D2, safe default built). Nothing new is contacted.
- No account, secrets: a note never keeps a path, query, header or user name, so no key or token
  can land in it.
- E6-D2 (kit E6 decision 2): keep the list in memory only. Safe default: yes. Keeping it on disk
  would need the owner's word.
- OD-45: the CI lines. Safe default: not added; E6.7 waits.

### 2.9 Tests

- `crates/net/src/lib.rs`: `a_request_is_noted_with_its_reason_and_host_only`,
  `a_note_never_keeps_user_name_path_or_query`, `a_redirect_to_another_host_is_noted`,
  `a_stopped_redirect_is_not_noted`, `loopback_refuses_a_host_that_is_not_loopback` (an IP literal
  such as 192.0.2.1 and a name: the error's `is_builder()` is true, so no connection was tried),
  `loopback_accepts_exactly_what_the_agent_calls_this_computer` (one row per form: `localhost`,
  `LOCALHOST`, 127.0.0.1, 127.0.0.2, `[::1]`, 0.0.0.0, `http://0:8080`, `[::]`,
  `[::ffff:127.0.0.1]` accepted; `[::ffff:10.0.0.1]`, 192.168.1.5, `localhost.`,
  `localhost.example.com`, `api.localhost`, `api.example.com` refused),
  `place_sorts_addresses_as_the_agent_does` (the URL rows of `cloud.rs:1065-1106`),
  `loopback_requests_are_not_noted` (also a `net::client` request to 127.0.0.1, `localhost` or
  0.0.0.0), `the_ring_keeps_the_last_500`, `repeated_requests_to_one_host_share_a_row`,
  `every_row_of_architecture_13_6_has_a_reason` (reads `ARCHITECTURE.md`, both directions),
  `system_proxy_check_follows_the_given_settings` (a matcher built from given values, never the
  process environment). Local test servers on 127.0.0.1 only, reached through made-up names.
- Group a-d: every existing test keeps its assertions (2.4 lists the call sites that change). New
  where nothing pins the rule today or the code is new:
  `search::provider::tests::a_search_redirect_to_another_host_is_still_refused` (nothing pins
  `provider/mod.rs:389`), `models::hf::tests::hub_clients_carry_the_configured_reason`,
  `mcp_host::http::tests::an_mcp_post_through_the_wrapper_is_noted`,
  `updates::tests::the_update_check_is_noted_without_its_path`. The kit's
  `endpoint_client_still_follows_only_same_origin_redirects` is not added: the agent's
  `redirects.rs` and `media_redirects.rs` already pin that rule and must pass unchanged.
- `python3 -I scripts/check_net_test.py` (2.5); `scripts/docs_test.py`
  `test_network_section_claims_only_what_exists`, extended by E6.3.
- `commands_list_matches_capabilities` covers the new command; `src/lib/ipc.test.ts` gains its
  case.
- Vitest `src/components/NetworkContacts.test.tsx`: "lists contacts newest first with the reason
  in plain words", "says nothing has left the computer when the list is empty", "names what the
  list does not cover".
- `python3 -I e2e/dns_recorder.py --self-test`.
- Preview screens: the page empty and with rows, three sizes, light and dark.

### 2.10 What this Mac cannot check, and owner steps

- The namespace run (Linux only; no Linux or containers on this Mac). The owner runs it in WSL on
  the PC, or E7.3-ci runs it in CI once the owner says yes to it (OD-45).
- The Windows registry branch of `system_proxy_applies`.
- Owner, Windows PC: open Settings → What this app contacted right after start (at most the update
  check); search for a model: one "Searching for or downloading a model" row for the Hugging Face
  host and no path; chat with the local model: no new row.
- Owner: merge E6.7's PR after the release PR (only if OD-45 says yes).

### 2.11 Tasks, chain and skip decision

| Task | Tier | Hours | After |
|---|---|---|---|
| E6.1 net crate, place, reasons, notes, ring | T4 L | 7 | - |
| E6.2a runtime, reverse, sharing proxy | T3 L | 5 | E6.1 |
| E6.2b models, hub, Hub callers, updater | T3 L | 5 | E6.1, E10.4 (both edit `hub.rs`) |
| E6.2c search | T3 M | 3 | E6.1 |
| E6.2d agent, mcp-host | T3 L | 5 | E6.1 |
| E6.3 check-net.sh, its test, 13.6 claim | T1 S | 1 | E6.2a-d, E6.6 |
| E6.4 the page | T2 M | 2.5 | E6.1, B15.3 |
| E6.5 DNS recorder, namespace run | T3 M | 3 | E6.4 (`m8_offline.py`), E6.3 (`docs/MILESTONES.md`) |
| E6.7 CI lines (waits on OD-45) | T2 S | 1.5 | E6.3, F5.2, F5.3 |

Longest chain inside the item: E6.1, E6.2b (or E6.2a, E6.2d), E6.3, E6.5 = 16 h, x 1.2 = 19.2 h.
E10.4 and B15.3 belong to other items and do not count. Under 24 h: built.

## 3. E4: a browser per chat, and the address the browser really reached

### 3.1 What you get

Each chat's browser tabs live in their own browser context, so a sign-in, cookie or cached page in
one chat is never seen in another, and it is forgotten when the chat is deleted, the browser
restarts or the app quits. A chat can turn on **Keep sign-ins for this chat** to use the saved
profile on disk instead; only such chats share it. Settings → Browser gains **Clear saved
sign-ins**. A page whose real connection went to your own network or this computer is not read.
The risky-button words also cover Spanish, French, German, Portuguese and Italian.

### 3.2 Today

- One profile and one set of tabs for every chat: the TODO at `crates/browser/src/session.rs:190-192`;
  `State` at `:194-213` holds one global `active` tab, one `chat_id` and one list of notes.
  `--user-data-dir` comes from `browser_cmd.rs:63` (`<app local data>/browser-profile`).
- New tabs: `Target.createTarget` with no context (`session.rs:474`, in `ensure_tab` at `:456`).
- Downloads are refused, not saved: `Browser.setDownloadBehavior` with `deny` at
  `session.rs:411`, sent without a `browserContextId`, so it covers the default context only. The
  kit's line "downloads per context go to the same download folder as today" does not match.
- The browser call sets the chat with `browser.set_chat(ctx.chat.chat_id)`
  (`crates/browser/src/server.rs:1284`; `set_chat` at `session.rs:561`); the chat comes from
  `mcp_host::ChatContext` (`crates/mcp-host/src/builtin.rs:111`). A held request's card goes to
  `hold_owner` (`session.rs:277`).
- `Network.enable` is sent only for the capture tool (`session.rs:980`, `:995`, `:1038`).
- The address check resolves the name itself (`check_url`, `crates/browser/src/netpolicy.rs:274`)
  and Chrome resolves it again (TODO at `:265`). Chrome is started with no proxy flag
  (`crates/browser/src/launch.rs:35-80`), so it follows the system proxy settings.
- Tests reach 127.0.0.1 only on the ports in `test_allowed_loopback_ports`
  (`crates/browser/src/config.rs:55`); `test_dns_overrides` (`:63`) and `test_extra_args` (`:59`)
  exist for rebinding tests.
- The risky words are English only (`crates/browser/src/intent.rs:97-98`, `CONSEQUENTIAL` at
  `:99`), matched as whole words (`consequential_verb`, `:149`).
- Per-chat tool settings: `ChatTools` (`src-tauri/src/turns.rs:199-218`, no
  `deny_unknown_fields`; its literals use `..Default::default()`), saved by commands such as
  `set_chat_thinking` (`src-tauri/src/mcp_cmd.rs:1764`); the switches are in
  `src/components/ToolsPanel.tsx`.
- SECURITY.md has no section on the agent's browser; "## Website capture (0.0.7)" runs from `:160`
  to `:258`.

### 3.3 A context per chat (E4.1)

- `State` gains `contexts: HashMap<i64, String>` (chat to `browserContextId`) and the reverse map.
  Each tab records its owning chat; `active` and the notes become per chat; a set of forgotten
  chats stops a late call from bringing a deleted chat's context back.
- `set_chat(chat_id, keep_signins)`: a chat without the switch gets its own context from
  `Target.createBrowserContext` the first time it needs a tab; right after creating it, send
  `Browser.setDownloadBehavior` with `deny`, `eventsEnabled: true` and that `browserContextId`,
  so downloads stay refused everywhere. A chat with the switch uses the default context (the saved
  profile) but still sees only its own tabs. The browser server keeps an in-memory map of the
  chats that keep sign-ins (`set_keep_signins(chat, keep)`, off when unknown) and passes the value
  to `set_chat`; E4.1 adds the map, E4.2 fills it. `mcp_host::ChatContext` is not changed, because
  several places build it field by field (`src-tauri/src/approvals.rs:824`, `turns.rs:1839`,
  `mentions.rs:149` and others).
- Every entry point (`ensure_tab`, navigation, the capture tool in `capture/run.rs`, the page tools
  in `page.rs`) asks for the chat's context. A new target is matched to its chat by
  `targetInfo.browserContextId` in `on_attached` (`session.rs:796`), so a pop-up stays with the chat
  that opened it. A target in an unknown context is closed.
- A held request's card goes to the chat that owns the tab, not to the last caller.
- Delete: `src-tauri/src/chat.rs:532` (`delete_chat`), after the store delete succeeds, calls
  `forget_chat`: close the chat's tabs, `Target.disposeBrowserContext`, drop its entries, add it to
  the forgotten set. A keep-signins chat only has its tabs closed. A failed store delete forgets
  nothing.
- Quit: the browser process stops with the app, and contexts made this way live in memory only,
  so they end with it. If the browser restarts for any other reason, the contexts are gone too;
  E4.2's words say so.
- Remove the TODO at `session.rs:190-192`.
- Docs: ARCHITECTURE 9.3 (contexts per chat) and CHANGELOG Changed. SECURITY.md is E4.5's (3.7).

### 3.4 Keep sign-ins and Clear saved sign-ins (E4.2)

- `ChatTools` gains `browser_keep_signins: bool` with `#[serde(default, skip_serializing_if =
  "std::ops::Not::not")]`, like the other switches; old rows read false. When a turn starts,
  `turns.rs` tells the browser server the chat's choice (where it reads the chat's tool settings,
  `:1823`); the new command tells it at once, so a change applies from the next browser step.
- New command `set_chat_browser_keep_signins(chatId, keep)` in `browser_cmd.rs`, in the style of
  `set_chat_thinking` and reusing its `change_chat_prefs` helper (`mcp_cmd.rs:1391`, made
  `pub(crate)`). The switch sits in `ToolsPanel.tsx` with the browser tools, with its help text
  under it.
- New command `clear_browser_signins()`: stops the agent's browser if it runs (a running call ends
  with the browser's usual "closed" error), waits for the process to exit (Windows holds the files
  until then), renames `browser-profile` to `browser-profile.clearing-<time>` inside the same
  folder, then deletes that folder. Start-up removes any leftover `browser-profile.clearing-*`.
  The path is checked with the shared path checks: it must be the app's own profile folder, and a
  symbolic link is never followed.
- Settings → Browser: the line about chats (replacing the sentence at `BrowserSettings.tsx:104`),
  the button, a confirm dialog and the "cleared" note.
- Words: the kit's `BROWSER_CHATS` block without `refusedAddress` (that text is a Rust constant
  in `crates/browser`, E4.3, so it has one copy). One change: the help text says the chat's browser
  forgets cookies and sign-ins when the chat is deleted, **the browser restarts** or the app quits.
- 720x480: the switch label and help text wrap under the browser tools; the confirm dialog fits.
- Docs: CHANGELOG (Keep sign-ins, Clear saved sign-ins). SECURITY.md is E4.5's.

### 3.5 The real address (E4.3)

- Send `Network.enable` on every page session and every out-of-process frame session, not only
  during capture.
- On `Network.responseReceived`, read `response.remoteIPAddress` and `remotePort` and pass them to
  a new pure function `netpolicy::remote_address_verdict(url, ip, port, policy, proxied)`:
  - no address (cache, service worker, prefetch): allowed;
  - a proxy applies (`proxied` is true when the app ever passes Chrome a proxy, or
    `net::system_proxy_applies(url)`): skipped;
  - the port differs from the URL's effective port: skipped (a proxy chosen by PAC or WPAD
    answers on its own port);
  - otherwise classify the address with the same function `check_url` uses; a class the chat's
    policy refuses is a refusal.
- On a refusal: mark the tab refused, send `Page.navigate` to `about:blank`, and make every page
  tool for that tab (snapshot, read, screenshot, and the acting tools) return the refusal text, a
  Rust constant next to `NOT_OPEN` in `crates/browser/src/server.rs` with the kit's
  `refusedAddress` wording. The mark clears when a later navigation's document passes. The tool
  result carries the refusal, so the existing audit row of that call records it; no new audit
  writer.
- Honest limits (CHANGELOG Known limits here, SECURITY.md in E4.5): a page script may already have
  read the answer before the tab is blanked; requests from workers are not watched outside
  capture; behind a proxy the check is skipped; a proxy on your network that listens on the page's
  own port can make a page refused (turn on private networks for that chat).
- Remove the TODO at `netpolicy.rs:265`.
- Docs: ARCHITECTURE 9.3 (the check), CHANGELOG Fixed and Known limits.

### 3.6 Risky words in five more languages (E4.4)

Add the same meanings as the English list (buy, pay, send, submit, order, delete, confirm, sign up,
log in, book, subscribe, transfer, donate) in Spanish, French, German, Portuguese and Italian to
`CONSEQUENTIAL`, written as the matcher sees them: lower case, accents kept, punctuation as spaces
("s inscrire"). Common button forms count: infinitive and imperative ("comprar", "compra";
"kaufen", "jetzt kaufen"). Change the TODO at `intent.rs:97-98` to name the languages. CHANGELOG
Known limits names the languages covered.

### 3.7 The SECURITY.md section (E4.5)

E4.1, E4.2 and E4.3 all change what SECURITY.md should say, and E4.2 and E4.3 run side by side,
so one small docs task writes it after them and after E4.4 (whose languages it names): a new
section "## The agent's browser (0.5.0)" right after "## Website capture (0.0.7)" (that is, before
`SECURITY.md:259`). It also comes after E2.5, only because both edit SECURITY.md (section 10).

It says: each chat has its own browser context in memory, forgotten when the chat is deleted, the
browser restarts or the app quits; downloads stay refused in every context; a chat with Keep
sign-ins uses the saved profile, which only such chats share, and Clear saved sign-ins removes only
the app's own profile folder; the real-address check and its four limits (3.5); the risky words
cover English and the five languages. Every claim must match the code as merged.
`docs/MILESTONES.md`: checked, nothing to change (the kit asks to remove "the M6 TODOs", but
`docs/MILESTONES.md:210-236` has none; the TODOs it means are the code comments that E4.1, E4.3
and E4.4 remove).

### 3.8 App rules and decisions

- Data stays here: per-chat contexts are memory only; the saved profile stays where it is; nothing
  is sent. Clear saved sign-ins deletes only the app's own profile folder.
- OD-31 (languages): the E-section's table wins over F-owner's row (F-owner.md:585 says so for
  E-section decisions), so the default built is Spanish, French, German, Portuguese and Italian.
- E4-D2 (today's shared sign-ins): safe default built: they stay in the saved profile, only chats
  with Keep sign-ins use it, and Clear saved sign-ins is added.

### 3.9 Tests

- `crates/browser/tests/browser_e2e.rs` (real Chrome; on this Mac with `HARNESS_BROWSER_E2E=1`):
  E4.1: `a_cookie_set_in_one_chat_is_not_seen_in_another`,
  `deleting_a_chat_disposes_its_browser_context`,
  `a_call_for_a_deleted_chat_does_not_bring_its_context_back`,
  `a_download_in_a_chat_context_is_refused`, `a_chat_that_keeps_signins_uses_the_saved_profile`
  (crate level, through `set_chat(chat, true)`), `a_popup_stays_with_the_chat_that_opened_it`,
  `a_hold_raised_in_one_chat_goes_to_that_chat`; the existing
  `a_card_raised_outside_a_call_goes_to_the_chat_that_used_the_browser` (`:1527`) still passes.
  E4.3: `a_page_whose_real_address_is_private_is_not_read`: `test_dns_overrides` maps
  `rebind.test` to a public address for the app's check, while Chrome gets
  `--host-resolver-rules="MAP rebind.test 127.0.0.1"` through `test_extra_args`. The rebind server
  listens on its own port, which is left out of `test_allowed_loopback_ports`, so that only the new
  check can refuse it (with the port allowed, `check_ip` would pass it and the test would prove
  nothing); the test sees the page read before E4.3's code and refused after.
- `crates/browser/src/netpolicy.rs`: `a_private_remote_address_is_refused`,
  `an_empty_remote_address_is_not_a_refusal`, `the_check_is_skipped_behind_a_proxy`,
  `a_connection_on_another_port_is_not_a_refusal`, `a_chat_that_allows_private_networks_is_not_refused`.
- `crates/browser/src/intent.rs`: `risky_words_are_caught_in_spanish`, `..._in_french`,
  `..._in_german`, `..._in_portuguese`, `..._in_italian`, `ordinary_words_in_those_languages_are_not_risky`.
- `src-tauri/src/turns.rs`: `chat_tools_without_keep_signins_read_as_false`.
  `src-tauri/src/browser_cmd.rs`: `clearing_removes_only_the_profile_folder`,
  `a_leftover_clearing_folder_is_removed_at_start`, `a_linked_profile_folder_is_not_followed`.
- Vitest: `BrowserSettings.test.tsx` "says each chat has its own browser and offers Clear saved
  sign-ins"; `ToolsPanel.test.tsx` "shows Keep sign-ins for this chat with the browser tools".
- E4.5: `python3 -I scripts/docs_test.py` passes with the new section.
- Preview screens: Settings → Browser with the new line and button, the confirm dialog, the tools
  panel with the switch; three sizes, light and dark.

### 3.10 What this Mac cannot check, and owner steps

- Windows: the profile folder lock while clearing, and the Windows proxy settings.
- A real proxy chosen by PAC or WPAD.
- Owner, Windows PC (the kit's hand check): sign in to a throwaway account in chat A; chat B is
  signed out; turn on Keep sign-ins in chat A, quit and reopen: still signed in there, chat B
  still signed out; delete chat A without the switch and check the browser forgot it.
- Owner, if a proxy is at hand: set a system proxy and check pages still load in the agent's
  browser (the check is skipped).
- Owner: ask a speaker of each added language to read the word list.

### 3.11 Tasks, chain and skip decision

| Task | Tier | Hours | After |
|---|---|---|---|
| E4.1 context per chat | T4 L | 7 | - |
| E4.2 keep sign-ins, Clear saved sign-ins | T3 L | 5 | E4.1 |
| E4.3 the real address | T4 L | 7 | E4.1, E6.1 |
| E4.4 five more languages | T2 S | 1.5 | - |
| E4.5 the SECURITY.md section | T1 S | 1 | E4.2, E4.3, E4.4, E2.5 (SECURITY.md) |

Longest chain inside the item: E4.1, E4.3, E4.5 = 15 h, x 1.2 = 18 h (E6.1 and E2.5 belong to other
items and do not count). Under 24 h: built.

## 4. E2.2-E2.5: the audit log after Delete chat

Connects to [design.md, E2.1](../design.md#e21-honest-words-when-deleting-a-chat) (the honest
0.5.0 words, already planned) and
[design.md, A1](../design.md#a1-the-app-never-opens-when-the-chat-database-cant-be-opened-step-1)
(the copy before an upgrade).

### 4.1 What you get

Deleting a chat now also empties what its tools were given in the audit log: each of its audit
rows keeps the tool, the decision and the time, and shows "Removed when the chat was deleted".
New audit rows keep at most about 4 KB of details. The space a deleted chat used is wiped, the
search index forgets its words, and the file can shrink. The delete question says all of that,
including the copies made before an update.

### 4.2 Today

- `audit_log` is append-only by two triggers (`crates/store/src/schema.rs:380-399`): no delete,
  and no update once `result_status` is set or of any column but the result. Its columns
  (`schema.rs:350-367`) are id, ts, chat_id, server, tool, arguments, preview, risk, decision,
  decided_by, note, result_status, result_summary, duration_ms and parent_audit_id
  (`allowed_by_mode` is one of the values of `decision`, not a column). It has no foreign key to
  `chats` on purpose (`schema.rs:125`), so a deleted chat's rows stay whole. `recursive_triggers`
  is on (`crates/store/src/actor.rs:169-172`), so `INSERT OR REPLACE` fires the delete trigger.
- `delete_chat` (`crates/store/src/chats.rs:457-482`) deletes in one transaction; the command
  (`src-tauri/src/chat.rs:532-555`) stops the chat's turn first.
- `configure` (`crates/store/src/actor.rs:159-176`) sets no `secure_delete` and no `auto_vacuum`.
  `messages_fts` (`schema.rs:64-81`) is FTS5 with external content and keeps deleted words until
  it merges. The bundled SQLite is 3.54.1, so FTS5's `secure-delete` option exists, and its
  `VACUUM` applies a new `auto_vacuum` in WAL mode too (only a page-size change is skipped under
  WAL: `libsqlite3-sys-0.39.1/sqlite3/sqlite3.c:162445-162462`).
- Audit arguments are stored whole: `audit_entry` (`src-tauri/src/turns.rs:1221-1283`) caps the
  preview at 20,000 characters and the summary at 500, not the arguments. About ten other places
  write audit rows (`approvals.rs:250`, `studio/manager.rs:1447`, `lane.rs:294`,
  `share/proxy.rs:1962-2048` and others), all through `append_audit`
  (`crates/store/src/audit.rs:159`). The list command returns `store::AuditRow` itself
  (`src-tauri/src/permissions.rs:312`).
- The store crate has no `sha2` dependency; the workspace pins `sha2 = "0.11"` (`Cargo.toml:101`).
- SECURITY.md "## Audit log" (`:628-638`) says rows keep the full arguments and that a finished
  row is never changed.
- E2.1 (base plan) puts an interim body into `DELETE_CHAT.body` ("... The audit log in Settings
  keeps a record of each tool this chat used and what the tool was given ...") with the test
  "the delete question says the audit log keeps the tool record", a block comment naming 0.6.0,
  and a CHANGELOG 0.5.0 Fixed line ([design.md, E2.1](../design.md#e21-honest-words-when-deleting-a-chat)).
  Once E2.2 ships in the same release, those words are false.

### 4.3 The schema step and the removal (E2.2)

One schema step at the end of `MIGRATIONS`, number decided at build time:

- `ALTER TABLE audit_log ADD COLUMN redacted_at INTEGER;` (no table rebuild).
- Replace `audit_log_no_rewrite` with three update triggers whose conditions never overlap:
  1. Not removed before or after (`OLD.redacted_at IS NULL AND NEW.redacted_at IS NULL`): today's
     rule, unchanged (only the result may be filled in, once).
  2. The removal (`OLD.redacted_at IS NULL AND NEW.redacted_at IS NOT NULL`): refused unless id,
     ts, chat_id, server, tool, risk, decision, decided_by, result_status, duration_ms and
     parent_audit_id are unchanged (every column of the table except the four that the removal
     empties and `redacted_at`), `arguments` is a JSON object whose `redacted` is true
     (`json_extract(NEW.arguments, '$.redacted') IS 1`), `preview` is empty, and `note` and
     `result_summary` are NULL.
  3. After the removal (`OLD.redacted_at IS NOT NULL`): refused, except a late result on a row
     that had none: `result_status` and `duration_ms` may be set once while `result_summary`
     stays NULL and nothing else changes.
- `audit_log_no_delete` stays. No trigger writes to another table, so nothing recurses.
- Turn on FTS5 secure delete in the same step:
  `INSERT INTO messages_fts(messages_fts, rank) VALUES('secure-delete', 1);` (kept in the
  index's own config table).

In the store:

- `delete_chat` removes the details of every audit row of that chat in the same transaction as
  the delete: `arguments` becomes `{"redacted": true, "bytes": <n>, "sha256": "<hex>"}` (n and the
  fingerprint of the stored arguments text), `preview` becomes empty, `note` and
  `result_summary` NULL, `redacted_at` the time. If the delete fails, nothing is removed.
- `complete_audit` (`audit.rs:199`) on a removed row keeps no summary.
- `append_audit` for a chat that no longer exists writes the row already removed (the store actor
  runs calls one at a time, so the check and the insert cannot be split).
- `AuditRow` (`audit.rs:84`) gains `redacted: bool`. The JSON Lines export gains that key; the
  CSV columns stay as they are (the arguments cell shows the removal object).
- `sha2 = { workspace = true }` in `crates/store/Cargo.toml` (already in the lock; run
  `cargo deny check` and `python scripts/notices.py`). E6.1 also changes `Cargo.lock`, which is
  not on the list of shared files, so E2.2 comes after E6.1 (section 10).
- The fingerprint follows E2-FP: one constant in `audit.rs`. If the owner says no fingerprint,
  the key is left out and the tests change with it.
- Docs: ARCHITECTURE 13.7 ("full arguments" becomes "arguments, removed when the chat is
  deleted"); CHANGELOG Changed. SECURITY.md is written once for E2, by E2.5 (4.6).

Old versions: a database with the new step has a newer `user_version`, so an older app shows A1.2's
"made by a newer version" box and changes nothing; A1.1's copy taken before the upgrade lets the
person go back.

### 4.4 The 4 KB cap (E2.3)

In `append_audit`, so every writer gets it: any string longer than 512 characters keeps its first
512 characters plus "… (<n> more characters)", cut on a character boundary; if the result is
still over 4,096 bytes, the arguments become
`{"truncated": true, "bytes": <n>, "sha256": "<hex>", "keys": [<top-level keys>]}`. The result is
always valid JSON (the table's `json_valid` check). Short arguments are stored unchanged. The
preview keeps today's 20,000-character cap. E2.3 does not change `crates/store/src/lib.rs` and
does not touch SECURITY.md (E2.5 writes the cap's sentence there).

### 4.5 Secure delete and compaction (E2.4)

- `configure` sets `PRAGMA secure_delete = ON` on every connection, so freed space is written over
  with zeros.
- A new database gets `PRAGMA auto_vacuum = INCREMENTAL` before its first table (set it before
  `journal_mode` on an empty file).
- After each chat delete, on the store actor: if the file is not yet incremental, switch it once
  with `PRAGMA auto_vacuum = INCREMENTAL; VACUUM;`, but only when the data folder has at least
  twice the size of `app.db` plus its WAL free, and the temporary folder (where SQLite builds the
  copy) has at least the file's size free; otherwise skip, log why without any path, and try at the
  next delete. When it is incremental: `PRAGMA incremental_vacuum`. Then
  `PRAGMA wal_checkpoint(TRUNCATE)`.
- The free-space numbers come from a function that E2.4 adds to A1.1's `OpenOptions` and that
  `src-tauri/src/lib.rs` fills from `reverse::diskspace::free_bytes`, as A1.1 does for its copy,
  so `chat.rs` is not touched.
- The one full `VACUUM` also wipes text of chats deleted before this version. The dialog's button
  shows "Deleting…" while it runs (E2.5).
- Docs: ARCHITECTURE section 12 Storage (secure delete, compaction, the free-space rule);
  CHANGELOG Changed and Known limits: an SSD may keep old blocks; copies made before an update
  keep a deleted chat until newer copies replace them; the first delete after the update can take
  a few seconds while the file is compacted once. SECURITY.md is E2.5's (4.6).

### 4.6 Words and the audit view (E2.5)

- The delete question in `src/components/Sidebar.tsx` gets its final words. E2.5 **replaces**
  E2.1's interim text, test and CHANGELOG line instead of adding beside them, because with E2.2 in
  the same release the interim sentence (the audit log keeps what each tool was given) is false:
  - `DELETE_CHAT.body` becomes the kit's final body (messages, files and pictures are removed;
    this cannot be undone), and the block gains the kit's `audit`, `copies` and `deleting` lines
    and `confirm: "Delete chat"`; the block comment becomes `// 0.5.0 (E2.1, E2.5): the delete
    question in the chat list.` (it no longer names 0.6.0);
  - E2.1's vitest "the delete question says the audit log keeps the tool record" is replaced by
    "the delete question says what the audit log keeps after a delete" (the asserted behaviour
    changed on purpose; this is not a loosened test, and the PR says so);
  - E2.1's CHANGELOG 0.5.0 Fixed line is replaced by the Changed line for the removal (deleting a
    chat removes what its tools were given from the audit log, and the space is wiped).
- The tests that find the button by name (`Sidebar.test.tsx:380`, `:469`, `:738`, `:744`) change
  with "Delete chat".
- The copies line shows only when A1.1's copies exist: `app_info` (`src-tauri/src/commands.rs:23`)
  gains `upgradeCopies: boolean`, read once from the data folder; `AppInfo` in `src/lib/ipc.ts:65` (not `types.ts`) and the
  mock reply change with it. No new command.
- Settings → Audit log (`PermissionsSettings.tsx:272-370`): a removed row shows its time, tool and
  decision, and "Removed when the chat was deleted" in the What column, with the kit's
  `AUDIT_REDACTED` explanation as a tooltip. `AuditRow` in `types.ts` gains `redacted`.
- SECURITY.md "## Audit log" (`SECURITY.md:628-638`), the one SECURITY.md change for E2, written
  here because E2.5 comes after E2.2, E2.3 and E2.4 and so describes what they built: what a
  deleted chat's rows keep (tool, decision, time, the removal note and, per E2-FP, the
  fingerprint); the two updates the triggers allow and nothing else; the sentence "A finished row
  is never changed" reworded (its details are removed when its chat is deleted); deleted text is
  written over and the file shrinks; new rows keep at most about 4 KB of arguments.
  `docs/SPEC.md`: checked, nothing to change (`docs/SPEC.md:52` lists "delete" and promises
  nothing about the audit log).
- 720x480: the dialog's three paragraphs scroll inside it; the audit table keeps its scroll.

### 4.7 App rules and decisions

- Data stays here; nothing is sent. Removal makes the database hold less, never more.
- OD-6: the E-section's table wins (00-OVERVIEW says so), so (a) removal on delete, (c) the cap
  and (d) secure delete and compaction are built; (b) waits (E2.6).
- E2-FP (keep a SHA-256 fingerprint of removed details): safe default yes, built as one constant.
  The same constant governs the fingerprint in the cap's summary.

### 4.8 Tests

- `crates/store/src/schema.rs`: `redaction_migration_keeps_every_audit_row_of_the_previous_version`
  (a database built with `Migrations::first(MIGRATIONS.len() - 1)` and rows in every state,
  then upgraded), `audit_log_allows_one_redaction_and_nothing_else`,
  `audit_log_refuses_to_undo_or_repeat_a_redaction`, `audit_log_still_refuses_deletes` (also
  `INSERT OR REPLACE`), `filling_in_the_result_still_works_after_the_migration`,
  `a_late_result_on_a_redacted_row_keeps_no_summary`, `fts_secure_delete_is_on`.
- `crates/store/src/chats.rs`: `deleting_a_chat_redacts_its_audit_rows_in_the_same_transaction`,
  `deleting_a_chat_leaves_other_chats_audit_rows_alone`, `a_failed_delete_redacts_nothing`.
- `crates/store/src/audit.rs`: `an_audit_row_for_a_deleted_chat_is_written_redacted`,
  `audit_arguments_are_capped_at_4_kb_and_stay_valid_json`, `short_arguments_are_stored_unchanged`,
  `a_cap_never_splits_a_character` (the kit put the cap tests in `turns.rs`; they move with the cap).
- `crates/store/src/actor.rs`: `deleted_text_is_not_left_in_the_database_files` (a marker word in
  a message, delete, then the bytes of `app.db` and `app.db-wal` do not contain it),
  `the_first_delete_switches_to_incremental_compaction_once`,
  `compaction_is_skipped_without_enough_free_space`, `a_new_database_starts_with_incremental_compaction`.
- Vitest: `Sidebar.test.tsx` "the delete question says what the audit log keeps after a delete"
  (replaces E2.1's test), "shows the copies line only when copies exist";
  `PermissionsSettings.test.tsx` "shows a removed audit row with its tool, decision and time only".
- Preview screens: the delete question with and without the copies line, and the audit log with a
  removed row; three sizes, light and dark.

### 4.9 What this Mac cannot check, and owner steps

- Windows file handling of `VACUUM` and the WAL on the owner's PC.
- Owner, Windows PC, on a copy of the data folder: write a message with a made-up word, delete the
  chat, quit, and search the copy's `app.db*` files for the word: not found.
- Owner: the first delete after the update on a large database (it may take a few seconds while
  the button says "Deleting…").

### 4.10 Tasks, chain and skip decision

| Task | Tier | Hours | After |
|---|---|---|---|
| E2.2 schema step, removal on delete, FTS secure delete | T4 L | 7 | A1.1, E6.1 (`Cargo.lock`) |
| E2.3 4 KB cap | T3 M | 3 | E2.2 |
| E2.4 secure delete, compaction | T4 L | 7 | E2.2 |
| E2.5 words, audit view, E2's SECURITY.md text | T2 M | 2.5 | E2.1, E2.2, E2.3, E2.4, E6.4 (SECURITY.md) |

Longest chain inside the item: E2.2, E2.4, E2.5 = 16.5 h, x 1.2 = 19.8 h (E2.2, E2.3, E2.5 is
12.5 h; A1.1, E2.1, E6.1 and E6.4 belong to other items and do not count). Under 24 h: built.

## 5. E2.6: a time limit and "Erase audit history" (waits for the owner)

What the user would get: Settings → Audit log offers "Keep the audit log for" (forever, 30, 90 or
365 days) and **Erase audit history** with a confirm. Design in brief:

- A schema step (after E2.2's) adds a one-row ticket table and changes `audit_log_no_delete` so a
  delete passes only when a ticket for the same time range was written in the same transaction.
  The store writes the ticket, deletes, removes the ticket, all in one transaction; nothing else
  can delete rows. The trigger only reads the ticket table, so nothing recurses.
- A setting for the period; old rows are erased at start-up and once a day while the app runs,
  then compacted as in E2.4.
- Commands `set_audit_keep_days` and `erase_audit_history`, in all places.
- SECURITY.md "## Audit log": the erase path and the period. E2.6 comes after E2.3 and E2.5 (store
  files, `PermissionsSettings.tsx`) and after E4.5, the last of the other SECURITY.md writers.
- Tests: `audit_rows_are_deleted_only_with_a_ticket`, `erasing_keeps_rows_newer_than_the_limit`,
  `a_crash_during_erase_leaves_every_row` (the transaction rolls back), vitest for the setting and
  the confirm.

OD-6 option (b): ask the owner before starting. One task, T4 L, 7 h; timed on its own, 8.4 h. The
kit counts E2.2-E2.6 as one item; timed that way, the chain E2.2, E2.4, E2.5, E2.6 is 23.5 h,
x 1.2 = 28.2 h, over 24 h. The split is honest because E2.6 is not built now, waits for its own
owner answer, and can start only after E2.5 has merged, so it is a separate stretch of work of
about 8.4 h. The owner should know the combined figure when answering OD-6 (b): built in the same
release as E2.2-E2.5, the audit-log work as a whole takes about 28 hours of helper time.

## 6. E10.4 (Intel Mac with Metal) and E10.3

**E10.4.** On a Mac with an Intel processor, `detect` (`src-tauri/src/hub.rs:137-208`) skips Metal
whenever `auto_prefers_cpu()` holds (`:147-152`, TODO at `:149`), even when the person picked
Metal in Settings → Local models, so the model suggestions are sized for system memory. Change:
move the choice into a pure function that takes the probes, the memory, the Intel flag and the
picked backend (`defaults.backend`, read as `load_settings.rs:734` reads it). With Metal picked by
hand on such a Mac, size by `runtime::pick_device` on the Metal probe and report a graphics card
target (`Target::Gpu`, backend "metal", `intel_mac: false`); with Auto, keep today's CPU result.
Test: `hub::tests::intel_mac_with_metal_picked_is_sized_by_the_graphics_card`, plus
`intel_mac_on_auto_still_uses_the_cpu`. OD-34's safe default keeps the Intel build, so it is built
(after F7.3). This Mac has Apple silicon: only the unit test runs here; an Intel Mac check is the
owner's, if a tester exists. No new words. `docs/MILESTONES.md:97` (Intel suggestions sized for
system memory on first run) stays true, because first run uses Auto. T2 S, 1.5 h (item 1.8 h).

**E10.3** is the same change as D3.1 (the task note stored with its message,
`src-tauri/src/task/when.rs:69-73`). The engine area plans and builds it; nothing here.

## 7. A2.2 and A2.3 (already planned)

Both are in `.cache/plan/tasks-all.json` (orders 120 and 122, "Waiting on the owner"), with the
design in [design.md, A2](../design.md#a2-allow-all-after-the-model-has-read-outside-content).
They wait for OD-3; no new entry is written here. Three points for the builder and the T4 read
when they are built:

1. The new asks must also cover a script runner reached through an MCP tool that runs commands:
   the verdict is computed in `crates/policy/src/command.rs`, so a tool that ends there inherits
   it, and the tests should show one such call asking.
2. The `(PS, "npx eslint .")` row already noted in A2.2's mismatches must move to the asking test.
3. Option (c) (`TurnShared.wrote_after_untrusted`, `src-tauri/src/turns.rs:631`) must reset per
   reply, not per chat.

A2.2's entry (t4_read true) carries only point 2 today. This plan may write only its own two
files, so **the main session copies points 1 and 3 into A2.2's `today_mismatches` (or scope) in
`tasks-all.json`** before A2.2 is briefed.

## 8. Threats and failures

Each line: the threat or failure, then the answer.

### E6
| Threat or failure | Answer |
|---|---|
| A note keeps a key or token from a URL (user name, path, query) | tests `a_note_never_keeps_user_name_path_or_query`, `a_request_is_noted_with_its_reason_and_host_only` |
| Someone adds a web client outside the door | `scripts/check-net.sh` (E6.3) and its test `scripts/check_net_test.py`, which plants builders in packs.rs- and hub.rs-shaped files; the main session runs both again at the release gate; CI lines E6.7 (wait on OD-45) |
| A test-module rule hides production code below a `#[cfg(test)]` helper | by design: the check never skips by `#[cfg(test)]`; test `test_a_builder_below_an_early_cfg_test_helper_is_caught` |
| rmcp makes its own client behind the app's back | the check refuses `StreamableHttpClientTransport::from_uri`; the transport keeps `with_client` and the noting wrapper; test `an_mcp_post_through_the_wrapper_is_noted` |
| A redirect to another host goes unseen | test `a_redirect_to_another_host_is_noted`, `a_stopped_redirect_is_not_noted` |
| The move changes what is sent (a key follows a redirect to another host; a proxy rule lost; a local endpoint at 0.0.0.0 or `[::ffff:127.0.0.1]` refused) | the agent keeps today's exact settings through `net::client`, never `net::loopback()`; `place` is moved, not rewritten; `loopback_detection`, `places_from_addresses`, `proxy.rs`, `proxy_this_computer.rs`, `redirects.rs`, `media_redirects.rs` and `http.rs:181` pass unchanged; new `a_search_redirect_to_another_host_is_still_refused`; review compares each site with the table in 2.4 |
| A loopback client reaches another computer | tests `loopback_refuses_a_host_that_is_not_loopback` (IP literal and name, refused before connecting), `loopback_accepts_exactly_what_the_agent_calls_this_computer` |
| The log grows without end, or one download pushes everything out | tests `the_ring_keeps_the_last_500`, `repeated_requests_to_one_host_share_a_row` |
| A poisoned lock makes requests fail | by design: the lock's poison is ignored; a note never returns an error |
| A crash halfway | nothing is on disk; by design |
| An old app version | no data changes; by design |
| An attacker on the same network | no listener is added; the page reads memory over the main window's IPC only; by design |
| A DNS lookup the proxy cannot see | E6.5's namespace run; open on this Mac (Linux only), run by the owner or E7.3-ci |

### E4
| Threat or failure | Answer |
|---|---|
| A page in one chat uses another chat's sign-in | test `a_cookie_set_in_one_chat_is_not_seen_in_another` |
| A deleted chat's context stays alive or comes back | tests `deleting_a_chat_disposes_its_browser_context`, `a_call_for_a_deleted_chat_does_not_bring_its_context_back` |
| Downloads become possible in the new contexts | test `a_download_in_a_chat_context_is_refused` |
| A pop-up or an approval card lands in the wrong chat | tests `a_popup_stays_with_the_chat_that_opened_it`, `a_hold_raised_in_one_chat_goes_to_that_chat` |
| DNS rebinding by whoever controls a name's answers | test `a_page_whose_real_address_is_private_is_not_read` (its server's port kept out of `test_allowed_loopback_ports`), `a_private_remote_address_is_refused` |
| False refusals behind a proxy | tests `the_check_is_skipped_behind_a_proxy`, `a_connection_on_another_port_is_not_a_refusal`; the same-port case is a written Known limit |
| A page script reads the rebound answer before the tab is blanked; workers outside capture | open, written as Known limits (CHANGELOG, SECURITY.md) |
| Clear saved sign-ins deletes the wrong folder | tests `clearing_removes_only_the_profile_folder`, `a_linked_profile_folder_is_not_followed` |
| A crash halfway through clearing | test `a_leftover_clearing_folder_is_removed_at_start` |
| An old app version reads a chat with the new switch | serde ignores the unknown key; if it saves the chat back, the switch is dropped and the chat stops keeping sign-ins, the safe side; test `chat_tools_without_keep_signins_read_as_false` covers the other direction |
| A foreign word inside a longer word triggers a card | test `ordinary_words_in_those_languages_are_not_risky` |

### E2
| Threat or failure | Answer |
|---|---|
| The audit history is rewritten through the new removal path | tests `audit_log_allows_one_redaction_and_nothing_else`, `audit_log_refuses_to_undo_or_repeat_a_redaction`, `audit_log_still_refuses_deletes` |
| A trigger names a column that does not exist and refuses every update | the column list in 4.3 is the V2 table's; test `filling_in_the_result_still_works_after_the_migration` |
| A crash halfway through a delete | one transaction; test `a_failed_delete_redacts_nothing`; a crash during `VACUUM` leaves the file whole (SQLite's own journal) |
| The step loses audit rows | test `redaction_migration_keeps_every_audit_row_of_the_previous_version`; A1.1's copy before the upgrade |
| An old app version opens the new file | A1.2's "newer version" box; nothing is changed; by design |
| Deleted text stays in free pages, the WAL or the search index | test `deleted_text_is_not_left_in_the_database_files`, `fts_secure_delete_is_on` |
| A late result or a late row puts details back | tests `a_late_result_on_a_redacted_row_keeps_no_summary`, `an_audit_row_for_a_deleted_chat_is_written_redacted` |
| The disk fills during compaction | test `compaction_is_skipped_without_enough_free_space` |
| The cap breaks the JSON check or splits a character | tests `audit_arguments_are_capped_at_4_kb_and_stay_valid_json`, `a_cap_never_splits_a_character` |
| The delete question contradicts itself (interim and final words both shown) | E2.5 replaces E2.1's body, test and CHANGELOG line (4.6); vitest "the delete question says what the audit log keeps after a delete" |
| A fingerprint confirms a guessable detail to someone who guesses it | owner decision E2-FP (default yes) |
| An SSD keeps old blocks | open, a Known limit in CHANGELOG |
| An attacker on the same network | nothing here touches the network; by design |

### E10.4
| Threat or failure | Answer |
|---|---|
| Wrong sizing makes a model too big for the card | test `intel_mac_with_metal_picked_is_sized_by_the_graphics_card` |

## 9. Owner decisions

| Id | Question | Options | Safe default built |
|---|---|---|---|
| OD-45 | Add the network check and its test to CI (E6.7)? | yes / no / later | not added; E6.7 waits |
| E6-D2 (OD-46+) | Keep the contact list in memory only? | memory only / on disk | memory only, cleared on quit |
| OD-31 | Which languages for the risky words? | the owner's list | Spanish, French, German, Portuguese, Italian (the E-section's table wins) |
| E4-D2 (OD-46+) | Today's shared sign-ins | keep in the saved profile / clear them | kept, used only by chats with Keep sign-ins; Clear saved sign-ins added |
| OD-6 | Audit log after a delete and its retention | (a) remove details on delete, (b) time or size limit and Erase, (c) 4 KB cap, (d) secure delete and compaction | (a), (c) and (d) built; (b) asked before starting (E2.6, about 8.4 h more) |
| E2-FP (OD-46+) | Keep a SHA-256 fingerprint of removed details? | yes / no | yes |
| OD-34 | Keep the Intel Mac build? | keep with tester / keep untested / drop | keep; E10.4 built |
| OD-3 | More approval cards in Allow all after outside content (A2.2-A2.3)? | (a) more cards / (b) words only / (c) tighter | not built; A2.1 alone (already planned) |

## 10. Steps (all tasks, in build order)

| Order | Id | Tier | Agent | Hours | After | Gate |
|---|---|---|---|---|---|---|
| 1000 | E10.4 | T2 | builder | 1.5 | F7.3 | OD-34 safe default |
| 1010 | E6.1 | T4 | critical-builder | 7 | - | E6-D2 safe default |
| 1020 | E4.4 | T2 | builder | 1.5 | - | OD-31 safe default |
| 1030 | E4.1 | T4 | critical-builder | 7 | - | E4-D2 safe default |
| 1040 | E2.2 | T4 | critical-builder | 7 | A1.1, E6.1 | OD-6, E2-FP safe default |
| 1050 | E6.2a | T3 | heavy-builder | 5 | E6.1 | none |
| 1060 | E6.2b | T3 | heavy-builder | 5 | E6.1, E10.4 | none |
| 1070 | E6.2c | T3 | heavy-builder | 3 | E6.1 | none |
| 1080 | E6.2d | T3 | heavy-builder | 5 | E6.1 | none |
| 1090 | E6.4 | T2 | builder | 2.5 | E6.1, B15.3 | E6-D2 safe default |
| 1100 | E4.2 | T3 | heavy-builder | 5 | E4.1 | E4-D2 safe default |
| 1110 | E4.3 | T4 | critical-builder | 7 | E4.1, E6.1 | none |
| 1120 | E2.3 | T3 | heavy-builder | 3 | E2.2 | OD-6, E2-FP safe default |
| 1130 | E2.4 | T4 | critical-builder | 7 | E2.2 | OD-6 safe default |
| 1140 | E6.3 | T1 | small-task | 1 | E6.2a, E6.2b, E6.2c, E6.2d, E6.6 | none |
| 1150 | E6.5 | T3 | heavy-builder | 3 | E6.4, E6.3 | none |
| 1160 | E2.5 | T2 | builder | 2.5 | E2.1, E2.2, E2.3, E2.4, E6.4 | OD-6 safe default |
| 1165 | E4.5 | T1 | small-task | 1 | E4.2, E4.3, E4.4, E2.5 | none |
| 1170 | E6.7 | T2 | builder | 1.5 | E6.3, F5.2, F5.3 | OD-45, owner yes needed |
| 1180 | E2.6 | T4 | critical-builder | 7 | E2.3, E2.5, E4.5 | OD-6 (b), ask before starting |

Other areas number their tasks from 1000 too, so the order numbers only rank these tasks among
themselves; for a task outside this file (E6.4 after B15.3, which the screens list numbers 1507),
`depends_on` decides.

Shared files that need no chaining: `src/lib/words.ts`, `src/lib/ipc.ts`, `src/lib/types.ts`,
`src/lib/ipc.test.ts`, `e2e/preview/mock/ipc.ts`, `src-tauri/commands.list`,
`src-tauri/capabilities/main.json`, `src-tauri/src/lib.rs`, `e2e/preview/shoot.mjs`,
`CHANGELOG.md`, `README.md`, `ARCHITECTURE.md`, `scripts/docs_test.py`. Every other file that two
of these tasks edit gets an edge, even where git would merge the hunks on its own.

Chains made only because two tasks edit the same file:

- E6.2b after E10.4 (`hub.rs`); E6.5 after E6.4 (`m8_offline.py`) and after E6.3
  (`docs/MILESTONES.md:302-307`); E6.4 after B15.3 (`SettingsDialog.tsx`, `sections.ts`,
  `m8_offline.py`; the kit names B15 for this page).
- E2.3 and E2.4 after E2.2 (store files); E2.6 after E2.3 and E2.5 (store files,
  `PermissionsSettings.tsx`).
- E4.2 and E4.3 after E4.1 (browser files).
- `Cargo.lock`: E2.2 after E6.1 (the net crate and `sha2` for the store). A reviewer suggested
  dropping this edge because cargo regenerates the file; it stays because `Cargo.lock` is not on
  the shared list. It costs only wall-clock time: E6.1 is among the first tasks built, and E2.2
  also waits for A1.1.
- SECURITY.md, one chain across the three items: E6.4 ("## Secrets and privacy"), then E2.5
  ("## Audit log"), then E4.5 (the new browser section), then E2.6 if it is built. To keep this
  chain short, each item has exactly one SECURITY.md writer among the tasks built now: E2.2 and
  E2.4 leave their SECURITY.md text to E2.5, and E4.1-E4.3 leave theirs to E4.5. E6.4 goes first
  because other areas wait for it (CN1.16b, CN2.12, and E6.5 here); E4.5 goes last because nothing
  waits for it. E2.5 waiting for E6.4 can delay the last E2 words by a few hours when the screens
  area is late, but it changes no item time.

## 11. Where the kit does not match the code

- E6: the 13 builders include three inside test modules; the sharing proxy
  (`src-tauri/src/share/proxy.rs:1402`) also uses the loopback builder; the agent's Chrome for
  Testing download (`crates/browser/src/own.rs:570`) has no 13.6 row and no reason.
- E6: `packs.rs` builds its client for two entry points, not one: `install_files` serves the
  engine packs and Studio's Windows engine pack (`sd/engine.rs:207`, "Studio on this computer");
  `download_verified` serves the reverse-engineering tools and the agent's browser.
- E6: `loopback_client_builder()` is public and four integration-test files use it; it stays as a
  thin wrapper returning `net::NetBuilder`. One of those files (`llama_endpoints.rs:80`) declares
  its helper `-> reqwest::Client` and gets a one-line type change, so not all four compile
  unedited (a reviewer note said they would).
- E6: the agent's "this computer" (`cloud.rs:103-148`) is wider than "a loopback IP or localhost":
  it also takes 0.0.0.0, `0`, `[::]` and IPv4-mapped forms. `net` takes over that classifier, and
  the agent keeps its exact client settings instead of moving to `net::loopback()`.
- E6.3: the kit's skip of "test code" cannot be done by `#[cfg(test)]` here, because single
  helpers carry it high up in production files (`packs.rs:167`, `hub.rs:1626`); the check uses
  file names and `// net-ok:` marks instead. The kit's four patterns also miss
  `Client::builder()` after `use reqwest::Client`, `Client::default()`, `reqwest::blocking` and
  rmcp's `from_uri`; all are added.
- E6.5: a new network namespace starts with the loopback link down; the dev server and
  tauri-driver must start inside the namespace too.
- E6 words: a note is written before sending, so "reached" overclaims; the intro says "tried to
  reach". The Studio reason's word names the engine too.
- E4: downloads are refused today (`session.rs:411`), not saved to a folder, and the refusal
  covers only the default context; each new context needs its own.
- E4.1's test list includes the keep-sign-ins and real-address tests, which need E4.2's switch
  and E4.3's check; here each test sits with the task that makes it pass (the keep-sign-ins test
  at crate level in E4.1).
- E4's "docs/MILESTONES.md: remove the M6 TODOs": the M6 section (`docs/MILESTONES.md:210-236`)
  has no such line; the TODOs are code comments that E4.1, E4.3 and E4.4 remove.
- E4: the kit puts `refusedAddress` in `words.ts`, but tool results are Rust text; it lives only
  in `crates/browser`.
- E2: the kit's 4 KB cap sits in `turns.rs`, but about ten other places write audit rows; the cap
  moves to `append_audit`. The kit's free-space rule (the file's size) does not cover the WAL and
  SQLite's temporary copy; this plan asks for twice the size in the data folder and the size in
  the temporary folder.
- E2.2: the kit lists FTS secure delete under E2.2's step and its test under E2.4; both sit in
  E2.2 here.
- E2: the kit's words block keeps an interim `body050` beside `body`; with E2.2 in the same
  release, E2.5 replaces E2.1's interim body, test and CHANGELOG line instead (4.6).
- E2: "docs/SPEC.md if it promises delete removes everything": `docs/SPEC.md:52` only says
  "delete"; nothing to change.
- `ARCHITECTURE.md` 13.6 first paragraph (`:1354`) overclaims today; E6.6 fixes it in the base
  plan.

## 12. Cross-area dependencies

- A1.1 before E2.2 and E2.4 (copy before an upgrade, `Migrations::first`, `OpenOptions`); E2.1
  before E2.5; E6.6 before E6.3; F5.2 and F5.3 before E6.7; F7.3 before E10.4 (all in
  `tasks-all.json`).
- B15.3 (screens area, `build-kit/sections/B2-other-design.md`) before E6.4: the kit names B15 for
  this page, and the screens plan asks C5.3a, CN1.10, E6.4 and C1.7 to come after B15.3 so each new
  page goes into `sections.ts` and the counts line up.
- E7.3-ci (CI and languages area: the namespace step in the draft e2e workflow) and E5.6
  (confinement area: the e2e probe that nothing leaves a preview) need E6.5. The CI area's E7.1a
  docs test skips `e2e/dns_recorder.py` by name as a helper, which matches E6.5; E7.1a and E6.5
  both edit `e2e/README.md`, so the main session merges one before starting the other.
- Other areas build on this plan's ids: C19.3a needs E6.2d and C19.3b needs E6.1 (MCP sign-in,
  automation area); CN1.16b and CN2.12 need E6.1 and E6.4 (Connect). Each adds its reason to
  `crates/net` and its word to `NETWORK_CONTACTS.reason` together with its 13.6 row, or
  `every_row_of_architecture_13_6_has_a_reason` fails. If a task of another area adds a 13.6 row
  before E6.1 lands, E6.1 adds that row's reason.
- D3.1 (engine area) closes E10.3.
- Every schema step in every area (here E2.2 and E2.6) appends to the end of `MIGRATIONS`; the
  main session runs those tasks one after another.
- Any task in any area that adds a web client after E6.3 must use `net::client` (or
  `net::loopback()` for this computer); the main session reruns `scripts/check-net.sh` and
  `scripts/check_net_test.py` at the release gate.
- The main session copies two A2.2 points into `tasks-all.json` (section 7).
