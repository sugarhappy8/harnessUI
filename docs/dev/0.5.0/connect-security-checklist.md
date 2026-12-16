# Connect Part 1 — Security Checklist & Threat Record (0.6.0, CN1.19)

This record maps every line of the 18-item Connect Part 1 security checklist and all 29 threats in
`docs/dev/0.5.0/added/connect-p1.md` §5 to the implementation file, enforcement point, and automated
verification test.

---

## Part 1 — The 18-Item Security Checklist

| # | Requirement | Implementation (`file:line`) | Automated Test / Proof |
|---|---|---|---|
| 1 | Off by default; nothing listens on the network and `connect.device-key` is never read from the keychain when sharing is off and nothing is in use | `src-tauri/src/connect/mod.rs` (`start_saved`, `ensure_node`) | `connect::tests::with_sharing_off_nothing_listens_on_the_network` |
| 2 | Same network only: `iroh` built with `default-features = false`, `tls-ring`, relays disabled, `portmapper` and `metrics` not compiled, no external address publishing | `Cargo.toml` (`iroh`), `crates/connect/src/endpoint.rs` (`ConnectNode::start`) | `connect::endpoint::tests::the_endpoint_uses_no_relay_and_no_address_publishing_in_phase_1`; `scripts/docs_test.py` (`ConnectDeps`) |
| 3 | End-to-end encrypted QUIC (TLS 1.3) with both Ed25519 raw public keys pinned; unknown peers rejected right after handshake, refusals counted & capped in memory and never audited | `crates/connect/src/endpoint.rs` (`Gatekeeper`) | `connect::endpoint::tests::unknown_peers_are_rejected_after_the_handshake`, `unknown_peer_refusals_are_counted_and_capped` |
| 4 | Pairing ALPNs closed whenever no pairing window is open | `crates/connect/src/endpoint.rs` (`Gatekeeper::accept`) | `connect::endpoint::tests::pairing_alpns_are_closed_without_a_window` |
| 5 | Pairing window single-use, expires after 5 minutes, max 3 wrong tries closes window, max 10 windows per hour, 120 s host answer timeout, host *Pair* confirmation required | `crates/connect/src/pairing.rs` (`PairWindowState`, `handle_pair_qr`, `handle_pair_code`) | `connect::pairing::tests::a_pairing_secret_works_once`, `a_pairing_window_expires_after_five_minutes`, `three_wrong_tries_close_the_window`, `eleven_windows_in_an_hour_are_refused`, `the_host_answer_times_out_after_120_seconds`, `no_pairing_is_saved_without_the_hosts_yes`, `a_second_guest_gets_used_while_the_host_decides` |
| 6 | SPAKE2 six-digit pairing confirmation cryptographically binds both endpoint IDs; check code shown on both screens | `crates/connect/src/pake.rs`, `crates/connect/src/sas.rs` | `connect::pake::tests::confirmation_binds_both_endpoint_ids`, `spake2_with_a_different_code_fails_confirmation`; `connect::sas::tests::check_code_formats_with_leading_zeros` |
| 7 | Blinded mDNS discovery names rotate every 10 minutes (`HMAC-SHA256` keyed by pair key); TXT holds no name, device id or key; pairing announcement withdrawn when window closes | `crates/connect/src/discovery.rs` | `connect::discovery::tests::blinded_names_change_every_ten_minutes_and_match_on_both_sides`, `blinded_txt_records_hold_no_name_or_key`, `the_pairing_announcement_holds_only_version_id_name_port_and_addresses`; `connect::pairing::tests::the_pairing_announcement_is_withdrawn_when_the_window_closes` |
| 8 | Peer inference path reuses share proxy request rebuilding (32 MiB cap, `chat_template_kwargs` stripped, tools/files/paths blocked) plus per-peer rate/concurrency caps (3 concurrent, 60/min -> 429) and `my-computers` audit rows with no message text | `src-tauri/src/share/proxy.rs` (`serve_peer`, `PeerLimiter`, `AUDIT_SERVER_PEERS`) | `share::tests::peer_requests_skip_the_key_but_keep_every_other_check`, `a_fourth_request_from_one_computer_gets_429`, `sixty_one_requests_a_minute_get_429`, `loopback_sharing_is_unchanged_by_the_peer_path` |
| 9 | Guest loopback tunnel listens on `127.0.0.1` only, requires per-device keychain bearer key, checks `Host` is loopback port, rejects any `Origin` header and unknown paths | `src-tauri/src/connect/tunnel.rs` (`DeviceTunnel`, `handle_request`) | `connect::tunnel::tests::the_tunnel_listens_on_loopback_only`, `the_tunnel_refuses_requests_without_its_key_or_with_a_foreign_host`, `the_tunnel_refuses_an_origin_header_and_unknown_paths`, `pair_then_chat_through_the_tunnel_end_to_end` |
| 10 | Computer provider rows (`kind = "computer"`) cannot be edited/deleted through Endpoints commands, never enter Studio endpoints or eval profiles, and never leak `cloud_host` | `src-tauri/src/providers.rs`, `src-tauri/src/studio/catalog.rs`, `src-tauri/src/evals/profile.rs`, `src-tauri/src/chat.rs`, `src/components/settings/Endpoints.tsx` | `providers::tests::computer_kind_maps_to_generic_and_is_guarded`, `studio::catalog::tests::computer_rows_are_not_studio_endpoints`, `evals::profile::tests::a_computer_row_has_no_profile_identity`; `Connect.test.tsx` (`Endpoints renders paired computer providers as read-only`) |
| 11 | Secrets (`connect.device-key`, `connect.pair.<id>`, tunnel bearer keys) live only in OS keychain (`store::SecretStore`), wrapped in `Zeroizing`, and never appear in logs or audit rows | `src-tauri/src/connect/settings.rs`, `provider.rs`, `audit.rs` | `connect::secrets_tests::secrets_never_appear_in_logs_or_audit`; `connect::audit::tests::session_rows_never_hold_keys_codes_or_message_text` |
| 12 | Immediate revocation: pressing *Remove* or disabling *Can use this computer* closes live QUIC links at once and deletes pair key, tunnel key, provider row and device record | `src-tauri/src/connect/mod.rs` (`remove_device`, `set_device_allowed`), `provider.rs` | `connect::endpoint::tests::a_removed_device_can_no_longer_connect`, `switching_off_can_use_closes_its_connection`; `connect::provider::tests::remove_deletes_the_pair_key_provider_tunnel_key_and_device` |
| 13 | Crash-safe two-step pairing save & removal, keychain failure rollback, and startup repair of missing/edited computer providers | `src-tauri/src/connect/provider.rs` (`save_pairing_safely`, `remove_device_safely`, `repair_on_startup`) | `connect::provider::tests::a_pairing_cut_off_after_the_keys_were_saved_is_cleaned_at_next_start`, `a_remove_cut_off_halfway_finishes_at_next_start`, `pairing_with_a_failing_keychain_saves_nothing`, `a_missing_provider_row_is_made_again_at_start`, `a_computer_providers_address_is_put_back_at_start` |
| 14 | Camera permission gated to main window's own origin ONLY while scanning (max 5 minutes), frames decoded in memory and capped, tracks stopped on close/tab switch/unmount | `src-tauri/src/mic_permission.rs`, `src-tauri/src/connect/scan.rs`, `src/components/connect/ScanCamera.tsx` | `mic_permission::tests::camera_is_allowed_only_while_scanning`, `camera_is_denied_to_other_pages_and_windows`, `camera_permission_ends_after_five_minutes`; `connect::scan::tests::oversized_or_short_frames_are_refused`; `Connect.test.tsx` (`camera_tracks_are_stopped_on_close_tab_change_and_unmount`) |
| 15 | QR rendered as pure React SVG `<rect>` elements with no `innerHTML`, `dangerouslySetInnerHTML`, `<img>`, or `data:` URI | `src/components/connect/QrPicture.tsx` | `Connect.test.tsx` (`the_qr_is_drawn_as_svg_rects_without_inner_html`) |
| 16 | Remote model loading is off by default (`allow_remote_load = false`) and uses opaque session-rotated HMAC keys, never filesystem paths | `src-tauri/src/connect/bridge.rs`, `crates/connect/src/protocol.rs` | `connect::bridge::tests::an_unknown_key_is_refused`, `the_load_list_has_names_and_keys_but_no_paths`; `connect::protocol::tests::load_key_is_opaque_deterministic_and_rotates_with_session_key` |
| 17 | All 17 Tauri commands enforce `only_main_window`, match `commands.list`, `capabilities/main.json` and `contract.json`; macOS `entitlements.plist` carries microphone + camera only and `Info.plist` carries Local Network, Camera, and Bonjour keys | `src-tauri/src/connect/commands.rs`, `commands.list`, `capabilities/main.json`, `Info.plist`, `entitlements.plist` | `connect::commands::tests::every_connect_command_is_for_the_main_window_only`, `commands::tests::commands_list_matches`, `commands::tests::open_url_scope_is_the_three_privacy_panes`, `connect::contract_tests`, `api.wire.test.ts`; `scripts/docs_test.py` (`MacEntitlements`, `ConnectPlist`) |
| 18 | Clean shutdown within 2 seconds on exit; no child processes spawned (keep-awake uses in-process `keepawake` thread); no reqwest clients outside `crates/net` | `src-tauri/src/connect/mod.rs` (`shutdown`), `awake.rs`, `src-tauri/src/lib.rs` (`RunEvent::Exit`) | `connect::tests::connect_stops_at_quit_within_two_seconds`; `scripts/check-spawn.sh`; `scripts/check-net.sh` |

---

## Part 2 — All 29 Threats (`connect-p1.md` §5)

### Someone on the same network
1. **Connects to QUIC port:** `connect::endpoint::tests::unknown_peers_are_rejected_after_the_handshake`, `unknown_peer_refusals_are_counted_and_capped`.
2. **Tries pairing ALPNs without window:** `connect::endpoint::tests::pairing_alpns_are_closed_without_a_window`.
3. **Reads traffic:** QUIC + TLS 1.3 with pinned raw Ed25519 keys (`crates/connect/src/endpoint.rs`, iroh `tls-ring`).
4. **Tracks laptop via mDNS:** `connect::discovery::tests::blinded_names_change_every_ten_minutes_and_match_on_both_sides`, `blinded_txt_records_hold_no_name_or_key`, `the_pairing_announcement_holds_only_version_id_name_port_and_addresses`.
5. **Impersonates host during typed pairing:** `connect::pake::tests::confirmation_binds_both_endpoint_ids`, `spake2_with_a_different_code_fails_confirmation`.
6. **Guesses 6-digit code:** `connect::pairing::tests::three_wrong_tries_close_the_window`, `eleven_windows_in_an_hour_are_refused`, `no_pairing_is_saved_without_the_hosts_yes`.
7. **Races photographed QR / hostile name:** `connect::pairing::tests::a_pairing_secret_works_once`, `a_pairing_window_expires_after_five_minutes`, `a_second_guest_gets_used_while_the_host_decides`, `a_name_is_trimmed_cleaned_and_cut_to_40`.
8. **Floods streams/messages/requests:** `connect::link::tests::a_fifth_bi_stream_is_refused`, `connect::protocol::tests::pairing_messages_over_64_kib_close_the_stream`, `share::tests::a_fourth_request_from_one_computer_gets_429`, `sixty_one_requests_a_minute_get_429`.
9. **Malformed bytes:** `connect::payload::tests::payload_decode_never_panics`, `connect::protocol::tests::protocol_decode_never_panics`, `crates/connect/tests/failures.rs` (`malformed_control_json_and_stream_before_hello_close_with_code_two`, `thirty_three_mib_body_is_refused`).
10. **Asks for files/tools/llama extras over link:** `share::tests::peer_requests_skip_the_key_but_keep_every_other_check`.

### Someone or something on either computer
11. **Web page DNS rebinding / fetch to localhost tunnel:** `connect::tunnel::tests::the_tunnel_refuses_requests_without_its_key_or_with_a_foreign_host`, `the_tunnel_refuses_an_origin_header_and_unknown_paths`, `the_tunnel_listens_on_loopback_only`.
12. **Another local program on guest uses tunnel:** Requires per-device keychain bearer key (by design, same model as share proxy).
13. **Camera misused by other page/window or left open:** `mic_permission::tests::camera_is_allowed_only_while_scanning`, `camera_is_denied_to_other_pages_and_windows`, `camera_permission_ends_after_five_minutes`; `connect::scan::tests::oversized_or_short_frames_are_refused`; `Connect.test.tsx` (`camera_tracks_are_stopped_on_close_tab_change_and_unmount`).
14. **Secrets in logs or audit:** `connect::secrets_tests::secrets_never_appear_in_logs_or_audit`, `connect::audit::tests::session_rows_never_hold_keys_codes_or_message_text`.
15. **Stolen paired computer:** `connect::endpoint::tests::a_removed_device_can_no_longer_connect`, `switching_off_can_use_closes_its_connection`, `connect::provider::tests::remove_deletes_the_pair_key_provider_tunnel_key_and_device`.
16. **Compromised host answers with harmful tool calls:** Remote replies enter the unchanged guest agent loop and approval policy (by design).
17. **Remote load by arbitrary path:** `connect::bridge::tests::an_unknown_key_is_refused`, `the_load_list_has_names_and_keys_but_no_paths`.
18. **Contacts outside server:** `connect::endpoint::tests::the_endpoint_uses_no_relay_and_no_address_publishing_in_phase_1`, `scripts/docs_test.py` (`ConnectDeps`), CI `unshare -n` namespace step (Wave 6), owner check H-9.

### Crash halfway
19. **Crash mid-pairing after saving keys:** `connect::provider::tests::a_pairing_cut_off_after_the_keys_were_saved_is_cleaned_at_next_start`.
20. **Crash mid-removal:** `connect::provider::tests::a_remove_cut_off_halfway_finishes_at_next_start`.
21. **Keychain fails mid-pairing:** `connect::provider::tests::pairing_with_a_failing_keychain_saves_nothing`.
22. **Host vanishes mid-stream:** `crates/connect/tests/failures.rs` (`host_gone_mid_stream_ends_guest_stream_cleanly`), `turns::computer_failure_tests::computer_cut_off_keeps_cut_off_code_for_continue_and_names_cause`.
23. **Guest vanishes mid-stream:** `share::tests::a_closed_stream_stops_the_generation_on_the_host`, `crates/connect/tests/failures.rs` (`guest_gone_mid_stream_stops_host_generation`).
24. **Crash with open pairing window:** Window state is in-memory only; pairing ALPNs refused when no window is open; normal close withdraws announcement (`connect::pairing::tests::the_pairing_announcement_is_withdrawn_when_the_window_closes`).
25. **Quit while connected:** `connect::tests::connect_stops_at_quit_within_two_seconds`.

### Older or newer harnessUI with new data
26. **Older version reads DB:** Settings are read by key and unknown keys/audit servers are ignored harmlessly (by design).
27. **Older version deletes/edits computer provider:** `connect::provider::tests::a_missing_provider_row_is_made_again_at_start`, `a_computer_providers_address_is_put_back_at_start`.
28. **Older harnessUI on peer:** Reports unreachable (by design).
29. **Newer harnessUI on peer:** `connect::link::tests::a_newer_hello_version_is_answered_with_version_one`, `an_alpn_mismatch_reports_a_newer_or_older_app`, `unknown_message_types_get_unsupported_and_are_ignored`; `connect::payload::tests::a_qr_from_a_newer_app_says_so`.
