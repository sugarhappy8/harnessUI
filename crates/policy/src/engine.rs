//! The policy engine (ARCHITECTURE.md 13.3): every tool call becomes an [`Action`],
//! and [`evaluate`] decides whether it runs, is refused, or needs the user.
//!
//! The engine only reads policy state. Grants change through UI commands, never
//! through a tool or anything the model says (13.5).

use serde::{Deserialize, Serialize};

/// How dangerous an action is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Risk {
    /// May be covered by a grant for this chat.
    Normal,
    /// Always shows a card with Allow once / Deny only.
    AlwaysAsk,
    /// [0.6.5 E3.8a] A confined terminal command that wants internet access: always shows
    /// a once-only internet card in Ask first and Allow all (never covered by grants).
    NeedsInternet,
    /// [0.6.5 E3.8a] Set only by the agent turn runner after the user answered
    /// `AllowInternetOnce` on a `NeedsInternet` card; never trusted from a describer.
    InternetAllowed,
}

/// What a grant for this chat is keyed on (the "covers" column of 13.3).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, PartialOrd, Ord)]
#[serde(rename_all = "camelCase", tag = "type")]
pub enum Scope {
    /// Reads inside one approved folder (its canonical path).
    FileRead {
        folder: String,
    },
    /// Writes inside one approved folder.
    FileWrite {
        folder: String,
    },
    /// One exact command: resolved program, normalised arguments, working folder.
    Command {
        program: String,
        args: Vec<String>,
        cwd: String,
    },
    /// A read-only program, any arguments (path arguments held to approved folders).
    ReadOnlyProgram {
        program: String,
    },
    /// A plain sequence of commands (`a && b | c`): covered only when every part is.
    Commands {
        parts: Vec<Scope>,
    },
    GitRead {
        repo: String,
    },
    GitWrite {
        repo: String,
    },
    GitClone {
        host: String,
    },
    /// scheme + host + port.
    Site {
        origin: String,
    },
    Screenshots,
    /// One kind of input to the application that was in front at approval.
    ComputerInput {
        kind: String,
        app: String,
    },
    /// One external tool with exactly these arguments (canonical JSON).
    ExternalExact {
        server: String,
        tool: String,
        args: String,
    },
    /// One external tool, any arguments (the user ticked "allow any arguments").
    ExternalAny {
        server: String,
        tool: String,
    },
    /// Skills never prompt (D11).
    Skill,
    /// The app's own data for the current chat: artifacts, the task record, stored tool
    /// output, the chat's tool list. Never prompts (0.0.4): nothing outside the app is
    /// read or changed.
    AppData,
    /// Web search for this chat (0.0.4): `web_search` and `read_source`. One grant covers
    /// both: a search sends the question to the search service the user chose, and reading
    /// a source fetches a page that a search of this chat listed. Unlike [`Scope::AppData`]
    /// it prompts like any other scope.
    WebSearch,
    /// A task handed to a coding app installed on this computer (0.0.6, `ask_claude_code`
    /// and `ask_codex`): the app (`claudeCode`, `codex`) and the working folder it runs
    /// in. It sends the task, and what the app reads, to an online service under the
    /// user's own account, so it asks every time in Ask first and Allow all, and no grant
    /// covers it; in Full access it runs without a card (D11 as amended for 0.0.6).
    CodingApp {
        app: String,
        folder: String,
    },
    /// rea opening or checking a file (0.0.6, item 5: `open_binary` and the file checks of
    /// the built-in `reverse` server): a read of a file inside one approved folder (its
    /// canonical path) by a pinned program on this computer. A grant covers rea opening or
    /// checking other files in that folder in this chat; a [`Scope::FileRead`] grant does not
    /// cover it, and it does not cover the file tools.
    FileAnalysis {
        folder: String,
    },
    /// rea working on the file this chat opened, or reading a result this chat already got
    /// (0.0.6, item 5). Never prompts and is never granted, like [`Scope::AppData`], but it
    /// is not the app's own data: what comes back is content from outside the conversation.
    FileAnalysisSession,
    /// Saving a copy of a site's front end into an approved folder (0.0.7, P7:
    /// `browser_capture_site`): the site (scheme + host + port) the agent's browser opens
    /// and the canonical folder the copy is written into. A grant covers capturing pages of
    /// that site into that folder again in this chat. A [`Scope::Site`] or
    /// [`Scope::FileWrite`] grant does not cover it, and it covers neither.
    SiteCapture {
        origin: String,
        folder: String,
    },
    /// Searching or reading passages from the user's local library (0.6.5 C1.6:
    /// `search_library` and `read_passage`). One grant covers both for this chat.
    /// Read-only and non-network, so Allow all runs it without a card while Ask first
    /// asks once; its results still count as outside content for later outbound actions.
    Library,
    /// Creating a local picture, video clip, or voice clip from a chat (0.7.0 C6:
    /// `make_picture`, `make_clip`, `make_voice_clip`). Always asks once-only in Ask first
    /// and Allow all, and is never covered by a chat grant; Full access runs without a card.
    MakeMedia,
}

impl Scope {
    /// Whether the scope is, or holds, a task for a coding app ([`Scope::CodingApp`]).
    pub fn names_coding_app(&self) -> bool {
        match self {
            Scope::CodingApp { .. } => true,
            Scope::Commands { parts } => parts.iter().any(Scope::names_coding_app),
            _ => false,
        }
    }
}

/// Why an action still asks while its chat is in Allow all (0.0.4). The describer sets it;
/// the engine only reads it. In Ask mode it changes nothing: there [`Risk`] decides.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum KeepAsking {
    /// Deletes files or folders, or leaves a file empty.
    Delete,
    /// Discards work, changes the disk or the system, or runs with elevated rights.
    Destroy,
    /// Writes to a sensitive place: a `.git` folder, shell start-up files, git and ssh
    /// configuration, autostart locations.
    Sensitive,
    /// Spends money, sends or publishes in the user's name: a pay, buy, send or post
    /// button, `git push`.
    Publish,
    /// Input that reaches an application no grant covers (D7): a terminal or shell host,
    /// system settings, a password manager, the system's own shortcuts.
    ProtectedApp,
    /// An external tool its server marks destructive, or the user marked always-ask.
    MarkedDestructive,
    /// A command that hides what it runs (an encoded command), so nothing can be checked.
    Hidden,
}

/// A tool call, described for policy and for the approval card.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Action {
    pub server: String,
    pub tool: String,
    /// One line for the card (already sanitised by the describer).
    pub summary: String,
    /// The full preview: canonical path, resolved program, punycode host, diff…
    pub preview: String,
    pub scope: Scope,
    pub risk: Risk,
    /// Only reads (files, git status, page snapshots, screenshots).
    pub read_only: bool,
    /// Sends data off the machine or to another program (network, terminal, MCP).
    pub outbound: bool,
    /// Allow all (0.0.4): set when the action still asks while its chat is in Allow all,
    /// with the kind of reason. `None` (the default for a new tool): Allow all may run it
    /// without a card. Ask mode does not read this.
    #[serde(default)]
    pub keep_asking: Option<KeepAsking>,
    /// Allow all (0.0.4): the action can send data off the machine (it reaches the
    /// network, names a network program, or is a command that cannot be fully broken
    /// down). In Allow all such an action asks once untrusted content has entered the
    /// turn (D9). `false` for anything that stays on this machine. Ask mode does not read
    /// this: there `outbound` decides.
    #[serde(default)]
    pub network: bool,
    /// Set when the describer found a hard limit (13.3 step 2): no prompt.
    pub hard_limit: Option<String>,
    /// Tool-specific data the describer computed and the tool re-checks before its side
    /// effect (canonical path, the file hash the diff was computed against, …).
    #[serde(default)]
    pub payload: serde_json::Value,
}

/// What the agent loop knows about this turn.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TurnContext {
    /// The tool is enabled for this chat.
    pub tool_enabled: bool,
    /// Its server is running and initialised.
    pub server_ready: bool,
    /// The call was recovered from plain text, not a native tool call (8.3).
    pub recovered_from_text: bool,
    /// Untrusted content (a web page, file contents, a tool result) entered this turn (D9).
    pub untrusted_in_turn: bool,
    /// The chat is in Allow all (0.0.4): the engine answers the card itself, except for
    /// actions that keep asking. `false` is Ask mode, the behaviour of steps 3 to 7.
    pub allow_all: bool,
    /// The chat is in Full access (0.0.5): nothing asks. Only steps 1 and 2 (a tool that is
    /// off or not ready, and hard limits such as the app's own folders) still hold.
    pub full_access: bool,
    /// [0.7.0 C14] The turn was triggered by a scheduled task: runs in Ask-first posture,
    /// auto-allowing only local read-only file/git/library/skill/app-data scopes and asking
    /// once-only for everything else (never honoring Full access or Allow all).
    pub scheduled: bool,
}

/// The buttons a card offers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CardKind {
    /// Allow once / Deny.
    OnceOnly,
    /// Allow once / Allow for this chat / Deny.
    Grantable,
}

/// Why a card is shown, when it is not the ordinary case.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AskReason {
    Normal,
    AlwaysAsk,
    RecoveredFromText,
    UntrustedContentThenOutbound,
    /// The chat is in Allow all and this is one of the actions that still ask
    /// ([`Action::keep_asking`] says which kind).
    StillAsksInAllowAll,
    /// [0.6.5 E3.8a] Confined terminal command wants internet access; always once-only.
    NeedsInternet,
    /// [0.7.0 C14] Scheduled task requested an action outside local read-only scopes.
    Scheduled,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "type")]
pub enum Decision {
    /// Step 1: the model is told the tool is unavailable.
    Refused { reason: String },
    /// Step 2: a hard limit; no prompt.
    Denied { reason: String },
    /// Step 6.
    AllowedByGrant,
    /// The chat is in Allow all and nothing about the action keeps asking (0.0.4).
    AllowedByMode,
    /// The chat is in Full access (0.0.5): nothing asks.
    AllowedByFullAccess,
    /// [0.7.0 C14] Scheduled task auto-allowed local read-only scope.
    AllowedBySchedule,
    /// Steps 3, 4, 5, 7.
    Ask { card: CardKind, reason: AskReason },
}

/// Grants for one chat. Read-only to the engine.
pub trait Grants {
    fn covers(&self, scope: &Scope) -> bool;
}

impl Grants for std::collections::BTreeSet<Scope> {
    fn covers(&self, scope: &Scope) -> bool {
        // A task for a coding app or local media creation is never covered by a grant.
        if scope.names_coding_app() || matches!(scope, Scope::MakeMedia) {
            return false;
        }
        // rea's work on a chat's open file never asks, so nothing grants it (item 5).
        if matches!(scope, Scope::FileAnalysisSession) {
            return false;
        }
        self.contains(scope)
            || match scope {
                // A per-tool "any arguments" grant covers exact-argument calls.
                Scope::ExternalExact { server, tool, .. } => self.contains(&Scope::ExternalAny {
                    server: server.clone(),
                    tool: tool.clone(),
                }),
                Scope::Commands { parts } => {
                    !parts.is_empty() && parts.iter().all(|p| self.covers(p))
                }
                _ => false,
            }
    }
}

/// The evaluation order of ARCHITECTURE.md 13.3. Steps 1 and 2 hold in every mode. In
/// Full access ([`TurnContext::full_access`]) everything after them is allowed. In
/// Allow all ([`TurnContext::allow_all`]) steps 3 to 7 are replaced: an action that keeps
/// asking ([`Action::keep_asking`]) asks with Allow once / Deny, an action that can send
/// data out ([`Action::network`]) asks once untrusted content is in the turn, and
/// everything else is allowed by the mode.
pub fn evaluate(action: &Action, turn: &TurnContext, grants: &dyn Grants) -> Decision {
    // 1. Not enabled / server not ready.
    if !turn.tool_enabled {
        return Decision::Refused {
            reason: format!("the tool {} is not enabled in this chat", action.tool),
        };
    }
    if !turn.server_ready {
        return Decision::Refused {
            reason: format!("{} is not available right now", action.server),
        };
    }
    // 2. Hard limits.
    if let Some(reason) = &action.hard_limit {
        return Decision::Denied {
            reason: reason.clone(),
        };
    }
    // [0.7.0 C14] Scheduled runs never bypass approval via Full access or Allow all.
    // Only local read-only file/git/library/skill/app-data scopes run automatically;
    // everything else asks once-only with `AskReason::Scheduled`.
    if turn.scheduled {
        let local_read_only = matches!(
            action.scope,
            Scope::FileRead { .. }
                | Scope::GitRead { .. }
                | Scope::Library
                | Scope::Skill
                | Scope::AppData
                | Scope::FileAnalysisSession
        );
        if local_read_only && action.read_only && !action.outbound && action.risk == Risk::Normal {
            return Decision::AllowedBySchedule;
        }
        return Decision::Ask {
            card: CardKind::OnceOnly,
            reason: AskReason::Scheduled,
        };
    }
    // Full access (0.0.5): the user chose that nothing asks. Hard limits still hold. This
    // also covers a task for a coding app (D11, as amended for 0.0.6): in Full access the
    // terminal could start those apps without a card, so a card here would protect nothing,
    // and the owner's rule for Full access is that nothing asks.
    if turn.full_access {
        return Decision::AllowedByFullAccess;
    }
    // [0.6.5 E3.8a] Confined terminal commands wanting the internet always ask with a
    // once-only internet card in Ask first and Allow all; grants never cover the internet.
    // A stray InternetAllowed from a describer is treated identically.
    if matches!(action.risk, Risk::NeedsInternet | Risk::InternetAllowed) {
        return Decision::Ask {
            card: CardKind::OnceOnly,
            reason: AskReason::NeedsInternet,
        };
    }
    // A task for a coding app or local media creation always asks once-only in Ask first
    // and Allow all, whatever the describer said.
    if action.scope.names_coding_app() || matches!(action.scope, Scope::MakeMedia) {
        return Decision::Ask {
            card: CardKind::OnceOnly,
            reason: if turn.allow_all {
                AskReason::StillAsksInAllowAll
            } else {
                AskReason::AlwaysAsk
            },
        };
    }
    // Skills never prompt (D11), but only after the checks above.
    // The app's own data for the chat never prompts either (0.0.4), nor does rea's work on
    // the file this chat opened (0.0.6, item 5).
    if matches!(
        action.scope,
        Scope::Skill | Scope::AppData | Scope::FileAnalysisSession
    ) && action.risk == Risk::Normal
    {
        return Decision::AllowedByGrant;
    }
    // Allow all (0.0.4): the engine answers the card itself, unless the action is one that
    // keeps asking, or can send data out after untrusted content entered the turn (D9).
    // A call recovered from text is treated like a native one, and grants are not read.
    if turn.allow_all {
        if action.keep_asking.is_some() {
            return Decision::Ask {
                card: CardKind::OnceOnly,
                reason: AskReason::StillAsksInAllowAll,
            };
        }
        if turn.untrusted_in_turn && action.network {
            return Decision::Ask {
                card: CardKind::Grantable,
                reason: AskReason::UntrustedContentThenOutbound,
            };
        }
        return Decision::AllowedByMode;
    }
    // 3. Always ask.
    if action.risk == Risk::AlwaysAsk {
        return Decision::Ask {
            card: CardKind::OnceOnly,
            reason: AskReason::AlwaysAsk,
        };
    }
    // 4. Recovered from text and not a read.
    if turn.recovered_from_text && !action.read_only {
        return Decision::Ask {
            card: CardKind::OnceOnly,
            reason: AskReason::RecoveredFromText,
        };
    }
    // 5. Untrusted content then an outbound action (D9).
    if turn.untrusted_in_turn && action.outbound {
        return Decision::Ask {
            card: CardKind::Grantable,
            reason: AskReason::UntrustedContentThenOutbound,
        };
    }
    // 6. A grant for this chat.
    if grants.covers(&action.scope) {
        return Decision::AllowedByGrant;
    }
    // 7. Ask.
    Decision::Ask {
        card: CardKind::Grantable,
        reason: AskReason::Normal,
    }
}

/// External tool hints (13.3): only an explicit destructive mark, or the user's own
/// "always ask", raises a tool to always-ask. A read-only hint never skips a prompt,
/// and an absent hint is unknown, not destructive.
pub fn external_risk(destructive_hint: Option<bool>, user_always_ask: bool) -> Risk {
    if user_always_ask || destructive_hint == Some(true) {
        Risk::AlwaysAsk
    } else {
        Risk::Normal
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    fn action(scope: Scope, risk: Risk, read_only: bool, outbound: bool) -> Action {
        Action {
            server: "files".into(),
            tool: "write_file".into(),
            summary: String::new(),
            preview: String::new(),
            scope,
            risk,
            read_only,
            outbound,
            keep_asking: None,
            network: false,
            hard_limit: None,
            payload: serde_json::Value::Null,
        }
    }

    fn ready() -> TurnContext {
        TurnContext {
            tool_enabled: true,
            server_ready: true,
            ..Default::default()
        }
    }

    fn write_scope() -> Scope {
        Scope::FileWrite {
            folder: "/p".into(),
        }
    }

    #[test]
    fn step1_disabled_or_not_ready_is_refused() {
        let a = action(write_scope(), Risk::Normal, false, false);
        let mut t = ready();
        t.tool_enabled = false;
        assert!(matches!(
            evaluate(&a, &t, &BTreeSet::new()),
            Decision::Refused { .. }
        ));
        let mut t = ready();
        t.server_ready = false;
        assert!(matches!(
            evaluate(&a, &t, &BTreeSet::new()),
            Decision::Refused { .. }
        ));
    }

    #[test]
    fn step2_hard_limit_denies_even_with_a_grant() {
        let mut a = action(write_scope(), Risk::Normal, false, false);
        a.hard_limit = Some("outside approved folders".into());
        let grants: BTreeSet<Scope> = [write_scope()].into();
        assert_eq!(
            evaluate(&a, &ready(), &grants),
            Decision::Denied {
                reason: "outside approved folders".into()
            }
        );
    }

    #[test]
    fn step3_always_ask_ignores_grants() {
        let a = action(write_scope(), Risk::AlwaysAsk, false, false);
        let grants: BTreeSet<Scope> = [write_scope()].into();
        assert_eq!(
            evaluate(&a, &ready(), &grants),
            Decision::Ask {
                card: CardKind::OnceOnly,
                reason: AskReason::AlwaysAsk
            }
        );
    }

    #[test]
    fn step4_recovered_calls_ask_unless_reads() {
        let mut t = ready();
        t.recovered_from_text = true;
        let grants: BTreeSet<Scope> = [
            write_scope(),
            Scope::FileRead {
                folder: "/p".into(),
            },
        ]
        .into();
        let w = action(write_scope(), Risk::Normal, false, false);
        assert_eq!(
            evaluate(&w, &t, &grants),
            Decision::Ask {
                card: CardKind::OnceOnly,
                reason: AskReason::RecoveredFromText
            }
        );
        let r = action(
            Scope::FileRead {
                folder: "/p".into(),
            },
            Risk::Normal,
            true,
            false,
        );
        assert_eq!(evaluate(&r, &t, &grants), Decision::AllowedByGrant);
    }

    #[test]
    fn step5_untrusted_then_outbound_asks_even_with_grant() {
        let mut t = ready();
        t.untrusted_in_turn = true;
        let site = Scope::Site {
            origin: "https://example.com".into(),
        };
        let grants: BTreeSet<Scope> = [site.clone()].into();
        let nav = action(site.clone(), Risk::Normal, false, true);
        assert_eq!(
            evaluate(&nav, &t, &grants),
            Decision::Ask {
                card: CardKind::Grantable,
                reason: AskReason::UntrustedContentThenOutbound
            }
        );
        // Without untrusted content the grant applies.
        assert_eq!(evaluate(&nav, &ready(), &grants), Decision::AllowedByGrant);
        // Local writes are not outbound.
        let w = action(write_scope(), Risk::Normal, false, false);
        let wg: BTreeSet<Scope> = [write_scope()].into();
        assert_eq!(evaluate(&w, &t, &wg), Decision::AllowedByGrant);
    }

    #[test]
    fn step6_grant_scope_must_match_exactly() {
        let grants: BTreeSet<Scope> = [Scope::FileWrite {
            folder: "/p".into(),
        }]
        .into();
        let other = action(
            Scope::FileWrite {
                folder: "/q".into(),
            },
            Risk::Normal,
            false,
            false,
        );
        assert_eq!(
            evaluate(&other, &ready(), &grants),
            Decision::Ask {
                card: CardKind::Grantable,
                reason: AskReason::Normal
            }
        );
        // A read grant does not cover writes in the same folder.
        let rg: BTreeSet<Scope> = [Scope::FileRead {
            folder: "/p".into(),
        }]
        .into();
        let w = action(write_scope(), Risk::Normal, false, false);
        assert!(matches!(evaluate(&w, &ready(), &rg), Decision::Ask { .. }));
        // Commands: arguments and folder are part of the scope.
        let cmd = |args: &[&str], cwd: &str| Scope::Command {
            program: "/usr/bin/cargo".into(),
            args: args.iter().map(|s| s.to_string()).collect(),
            cwd: cwd.into(),
        };
        let g: BTreeSet<Scope> = [cmd(&["test"], "/p")].into();
        assert_eq!(
            evaluate(
                &action(cmd(&["test"], "/p"), Risk::Normal, false, true),
                &ready(),
                &g
            ),
            Decision::AllowedByGrant
        );
        assert!(matches!(
            evaluate(
                &action(cmd(&["test", "--release"], "/p"), Risk::Normal, false, true),
                &ready(),
                &g
            ),
            Decision::Ask { .. }
        ));
        assert!(matches!(
            evaluate(
                &action(cmd(&["test"], "/q"), Risk::Normal, false, true),
                &ready(),
                &g
            ),
            Decision::Ask { .. }
        ));
    }

    #[test]
    fn external_any_arguments_grant_covers_exact_calls() {
        let any: BTreeSet<Scope> = [Scope::ExternalAny {
            server: "s".into(),
            tool: "t".into(),
        }]
        .into();
        let call = action(
            Scope::ExternalExact {
                server: "s".into(),
                tool: "t".into(),
                args: "{\"a\":1}".into(),
            },
            Risk::Normal,
            false,
            true,
        );
        assert_eq!(evaluate(&call, &ready(), &any), Decision::AllowedByGrant);
        let other_tool = action(
            Scope::ExternalExact {
                server: "s".into(),
                tool: "u".into(),
                args: "{}".into(),
            },
            Risk::Normal,
            false,
            true,
        );
        assert!(matches!(
            evaluate(&other_tool, &ready(), &any),
            Decision::Ask { .. }
        ));
        let exact: BTreeSet<Scope> = [Scope::ExternalExact {
            server: "s".into(),
            tool: "t".into(),
            args: "{\"a\":1}".into(),
        }]
        .into();
        let different_args = action(
            Scope::ExternalExact {
                server: "s".into(),
                tool: "t".into(),
                args: "{\"a\":2}".into(),
            },
            Risk::Normal,
            false,
            true,
        );
        assert!(matches!(
            evaluate(&different_args, &ready(), &exact),
            Decision::Ask { .. }
        ));
    }

    #[test]
    fn command_sequences_need_every_part_covered() {
        let ls = Scope::ReadOnlyProgram {
            program: "/bin/ls".into(),
        };
        let test = Scope::Command {
            program: "/usr/bin/cargo".into(),
            args: vec!["test".into()],
            cwd: "/p".into(),
        };
        let seq = Scope::Commands {
            parts: vec![ls.clone(), test.clone()],
        };
        let only_ls: BTreeSet<Scope> = [ls.clone()].into();
        assert!(!only_ls.covers(&seq));
        let both: BTreeSet<Scope> = [ls, test].into();
        assert!(both.covers(&seq));
        assert!(!both.covers(&Scope::Commands { parts: vec![] }));
    }

    #[test]
    fn external_hints() {
        assert_eq!(external_risk(Some(true), false), Risk::AlwaysAsk);
        assert_eq!(external_risk(None, false), Risk::Normal);
        assert_eq!(external_risk(Some(false), false), Risk::Normal);
        assert_eq!(external_risk(Some(false), true), Risk::AlwaysAsk);
    }

    /// The app's own per-chat data (artifacts, task, stored output, tool list) behaves like
    /// skills: no card, but a tool that is off or a hard limit still stops the call, and a
    /// describer can still raise one of these to always-ask.
    #[test]
    fn app_data_does_not_prompt_but_respects_steps_1_to_3() {
        let a = action(Scope::AppData, Risk::Normal, false, false);
        assert_eq!(
            evaluate(&a, &ready(), &BTreeSet::new()),
            Decision::AllowedByGrant
        );
        let mut untrusted = ready();
        untrusted.untrusted_in_turn = true;
        untrusted.recovered_from_text = true;
        assert_eq!(
            evaluate(&a, &untrusted, &BTreeSet::new()),
            Decision::AllowedByGrant
        );
        let mut off = ready();
        off.tool_enabled = false;
        assert!(matches!(
            evaluate(&a, &off, &BTreeSet::new()),
            Decision::Refused { .. }
        ));
        let mut limited = a.clone();
        limited.hard_limit = Some("too large".into());
        assert!(matches!(
            evaluate(&limited, &ready(), &BTreeSet::new()),
            Decision::Denied { .. }
        ));
        let always = action(Scope::AppData, Risk::AlwaysAsk, false, false);
        assert!(matches!(
            evaluate(&always, &ready(), &BTreeSet::new()),
            Decision::Ask {
                card: CardKind::OnceOnly,
                ..
            }
        ));
    }

    /// Allow all (0.0.4), in the order of `evaluate`: what keeps asking asks with Allow
    /// once / Deny only; what can send data out asks once untrusted content is in the
    /// turn; everything else is allowed by the mode, grant or no grant, native call or
    /// recovered from text. The rows of what keeps asking are in `allow_all::tests`.
    #[test]
    fn allow_all_replaces_steps_3_to_7() {
        let allow_all = |untrusted: bool, recovered: bool| TurnContext {
            allow_all: true,
            untrusted_in_turn: untrusted,
            recovered_from_text: recovered,
            ..ready()
        };
        let none = BTreeSet::new();
        let granted: BTreeSet<Scope> = [write_scope()].into();
        let still_asks = Decision::Ask {
            card: CardKind::OnceOnly,
            reason: AskReason::StillAsksInAllowAll,
        };

        // A plain write: no card, also for a call recovered from text and after untrusted
        // content (it sends nothing out).
        let write = action(write_scope(), Risk::Normal, false, false);
        for (untrusted, recovered) in [(false, false), (true, false), (false, true), (true, true)] {
            for grants in [&none, &granted] {
                assert_eq!(
                    evaluate(&write, &allow_all(untrusted, recovered), grants),
                    Decision::AllowedByMode
                );
            }
        }
        // In Ask mode the same call asks, or runs under its grant.
        assert_eq!(
            evaluate(&write, &ready(), &none),
            Decision::Ask {
                card: CardKind::Grantable,
                reason: AskReason::Normal
            }
        );
        assert_eq!(
            evaluate(&write, &ready(), &granted),
            Decision::AllowedByGrant
        );

        // Every kind of "keeps asking" asks, whatever was granted.
        for kind in [
            KeepAsking::Delete,
            KeepAsking::Destroy,
            KeepAsking::Sensitive,
            KeepAsking::Publish,
            KeepAsking::ProtectedApp,
            KeepAsking::MarkedDestructive,
            KeepAsking::Hidden,
        ] {
            for risk in [Risk::Normal, Risk::AlwaysAsk] {
                let mut a = action(write_scope(), risk, false, false);
                a.keep_asking = Some(kind);
                for (untrusted, recovered) in [(false, false), (true, true)] {
                    assert_eq!(
                        evaluate(&a, &allow_all(untrusted, recovered), &granted),
                        still_asks,
                        "{kind:?}"
                    );
                }
            }
        }

        // An action that can send data out: allowed until untrusted content is in the
        // turn, then it asks as D9 does, grant or not.
        let mut fetch = action(write_scope(), Risk::Normal, false, true);
        fetch.network = true;
        assert_eq!(
            evaluate(&fetch, &allow_all(false, false), &none),
            Decision::AllowedByMode
        );
        assert_eq!(
            evaluate(&fetch, &allow_all(true, false), &granted),
            Decision::Ask {
                card: CardKind::Grantable,
                reason: AskReason::UntrustedContentThenOutbound
            }
        );
        // Outbound alone (a terminal command that stays on this machine) is not enough.
        let local = action(write_scope(), Risk::Normal, false, true);
        assert_eq!(
            evaluate(&local, &allow_all(true, false), &none),
            Decision::AllowedByMode
        );

        // Steps 1 and 2 come first.
        let mut off = allow_all(false, false);
        off.tool_enabled = false;
        assert!(matches!(
            evaluate(&write, &off, &granted),
            Decision::Refused { .. }
        ));
        let mut limited = write.clone();
        limited.hard_limit = Some("outside approved folders".into());
        assert!(matches!(
            evaluate(&limited, &allow_all(false, false), &granted),
            Decision::Denied { .. }
        ));
        // The app's own data and skills are recorded as before, not as allowed by the mode.
        for scope in [Scope::AppData, Scope::Skill] {
            assert_eq!(
                evaluate(
                    &action(scope, Risk::Normal, false, false),
                    &allow_all(true, true),
                    &none
                ),
                Decision::AllowedByGrant
            );
        }
    }

    /// The new facts have serde defaults: an action stored or sent without them reads as
    /// "nothing keeps asking, nothing leaves the machine".
    /// Full access (0.0.5): every kind of action that asks in the other modes is allowed,
    /// whatever entered the turn and however the call was written. A tool that is off or not
    /// ready, and a hard limit, still stop it.
    #[test]
    fn full_access_asks_nothing_but_keeps_the_hard_limits() {
        let full = |untrusted: bool, recovered: bool| TurnContext {
            recovered_from_text: recovered,
            untrusted_in_turn: untrusted,
            full_access: true,
            ..ready()
        };
        let none: BTreeSet<Scope> = BTreeSet::new();
        let kinds = [
            None,
            Some(KeepAsking::Delete),
            Some(KeepAsking::Destroy),
            Some(KeepAsking::Hidden),
            Some(KeepAsking::Publish),
            Some(KeepAsking::Sensitive),
            Some(KeepAsking::ProtectedApp),
            Some(KeepAsking::MarkedDestructive),
        ];
        for keep in kinds {
            for risk in [Risk::Normal, Risk::AlwaysAsk] {
                for (untrusted, recovered) in
                    [(false, false), (true, false), (false, true), (true, true)]
                {
                    let mut a = action(write_scope(), risk, false, true);
                    a.keep_asking = keep;
                    a.network = true;
                    assert_eq!(
                        evaluate(&a, &full(untrusted, recovered), &none),
                        Decision::AllowedByFullAccess,
                        "{keep:?} {risk:?} untrusted={untrusted} recovered={recovered}"
                    );
                }
            }
        }
        // Full access wins over Allow all when both are set.
        let mut both = full(true, false);
        both.allow_all = true;
        let mut delete = action(write_scope(), Risk::AlwaysAsk, false, false);
        delete.keep_asking = Some(KeepAsking::Delete);
        assert_eq!(
            evaluate(&delete, &both, &none),
            Decision::AllowedByFullAccess
        );
        // Hard limits and unavailable tools still stop it.
        let mut limited = action(write_scope(), Risk::Normal, false, false);
        limited.hard_limit = Some("the app's own folder".into());
        assert_eq!(
            evaluate(&limited, &full(false, false), &none),
            Decision::Denied {
                reason: "the app's own folder".into()
            }
        );
        let mut off = full(false, false);
        off.tool_enabled = false;
        assert!(matches!(
            evaluate(
                &action(write_scope(), Risk::Normal, true, false),
                &off,
                &none
            ),
            Decision::Refused { .. }
        ));
        let mut down = full(false, false);
        down.server_ready = false;
        assert!(matches!(
            evaluate(
                &action(write_scope(), Risk::Normal, true, false),
                &down,
                &none
            ),
            Decision::Refused { .. }
        ));
        assert!(
            !TurnContext::default().full_access,
            "Full access is never the default"
        );
    }

    #[test]
    fn the_allow_all_facts_default_to_nothing() {
        let old = serde_json::json!({
            "server": "files", "tool": "read_file", "summary": "", "preview": "",
            "scope": {"type": "appData"}, "risk": "normal", "readOnly": true,
            "outbound": false, "hardLimit": null
        });
        let a: Action = serde_json::from_value(old).unwrap();
        assert_eq!((a.keep_asking, a.network), (None, false));
        let mut b = a.clone();
        b.keep_asking = Some(KeepAsking::MarkedDestructive);
        let json = serde_json::to_value(&b).unwrap();
        assert_eq!(json["keepAsking"], "markedDestructive");
        assert_eq!(json["network"], false);
        assert_eq!(
            serde_json::to_value(AskReason::StillAsksInAllowAll).unwrap(),
            "stillAsksInAllowAll"
        );
        assert!(!TurnContext::default().allow_all, "Ask is the default mode");
    }

    /// Web search (0.0.4) is an ordinary grantable scope: it asks first and "Allow for
    /// this chat" covers later searches of that chat. An action of this scope that is
    /// marked outbound asks again once untrusted content is in the turn (D9), like any
    /// other. (The search tools themselves are not marked outbound; `search_cmd.rs` says
    /// why.)
    #[test]
    fn web_search_is_grantable_and_asks_again_after_untrusted_content() {
        let search = Action {
            server: "search".into(),
            tool: "web_search".into(),
            network: true,
            ..action(Scope::WebSearch, Risk::Normal, true, true)
        };
        let none: BTreeSet<Scope> = BTreeSet::new();
        let granted: BTreeSet<Scope> = [Scope::WebSearch].into();
        // The first search in a chat: a card that offers "Allow for this chat".
        assert_eq!(
            evaluate(&search, &ready(), &none),
            Decision::Ask {
                card: CardKind::Grantable,
                reason: AskReason::Normal
            }
        );
        assert_eq!(
            evaluate(&search, &ready(), &granted),
            Decision::AllowedByGrant
        );
        // Never without a card or a grant, unlike the app's own data.
        assert!(!none.covers(&Scope::WebSearch));
        assert!(!BTreeSet::from([Scope::AppData, Scope::Skill]).covers(&Scope::WebSearch));
        // After a tool result or an attachment entered the turn, it asks whatever was granted.
        let mut untrusted = ready();
        untrusted.untrusted_in_turn = true;
        assert_eq!(
            evaluate(&search, &untrusted, &granted),
            Decision::Ask {
                card: CardKind::Grantable,
                reason: AskReason::UntrustedContentThenOutbound
            }
        );
        // The same in Allow all: allowed by the mode, except after untrusted content.
        let mut allow_all = ready();
        allow_all.allow_all = true;
        assert_eq!(
            evaluate(&search, &allow_all, &none),
            Decision::AllowedByMode
        );
        allow_all.untrusted_in_turn = true;
        assert!(matches!(
            evaluate(&search, &allow_all, &granted),
            Decision::Ask {
                reason: AskReason::UntrustedContentThenOutbound,
                ..
            }
        ));
        // Switched off in the chat, it is refused like any tool.
        let mut off = ready();
        off.tool_enabled = false;
        assert!(matches!(
            evaluate(&search, &off, &granted),
            Decision::Refused { .. }
        ));
        assert_eq!(
            serde_json::to_value(Scope::WebSearch).unwrap(),
            serde_json::json!({"type": "webSearch"})
        );
    }

    /// A task for a coding app (0.0.6, D11 as amended) asks with Allow once / Deny in Ask
    /// first and Allow all, after a grant for exactly it, with or without untrusted
    /// content, native call or recovered from text, and runs without a card in Full access.
    /// The engine holds to this even for an action whose describer left out the always-ask
    /// facts. Steps 1 and 2 still come first, in every mode.
    #[test]
    fn a_coding_app_task_always_asks_and_no_grant_covers_it() {
        let scope = Scope::CodingApp {
            app: "claudeCode".into(),
            folder: "/p".into(),
        };
        let granted: BTreeSet<Scope> = [scope.clone()].into();
        assert!(
            !granted.covers(&scope),
            "a grant for exactly it must not cover it"
        );
        let both = Scope::Commands {
            parts: vec![scope.clone()],
        };
        assert!(!BTreeSet::from([scope.clone(), both.clone()]).covers(&both));
        struct Everything;
        impl Grants for Everything {
            fn covers(&self, _: &Scope) -> bool {
                true
            }
        }
        let full = Action {
            server: "coding_apps".into(),
            tool: "ask_claude_code".into(),
            keep_asking: Some(KeepAsking::Publish),
            network: true,
            ..action(scope.clone(), Risk::AlwaysAsk, false, true)
        };
        // A describer that forgot every fact: the scope alone decides.
        let bare = action(scope.clone(), Risk::Normal, true, false);
        for a in [&full, &bare] {
            for (untrusted, recovered) in
                [(false, false), (true, false), (false, true), (true, true)]
            {
                let ask = TurnContext {
                    untrusted_in_turn: untrusted,
                    recovered_from_text: recovered,
                    ..ready()
                };
                assert_eq!(
                    evaluate(a, &ask, &Everything),
                    Decision::Ask {
                        card: CardKind::OnceOnly,
                        reason: AskReason::AlwaysAsk
                    },
                    "Ask mode, untrusted {untrusted}, recovered {recovered}"
                );
                let all = TurnContext {
                    allow_all: true,
                    ..ask
                };
                assert_eq!(
                    evaluate(a, &all, &Everything),
                    Decision::Ask {
                        card: CardKind::OnceOnly,
                        reason: AskReason::StillAsksInAllowAll
                    },
                    "Allow all, untrusted {untrusted}, recovered {recovered}"
                );
                // Full access (D11 as amended for 0.0.6, D12): nothing asks, with or
                // without Allow all, a grant or untrusted content.
                for allow_all in [false, true] {
                    let full_access = TurnContext {
                        full_access: true,
                        allow_all,
                        ..ask
                    };
                    for grants in [&Everything as &dyn Grants, &BTreeSet::<Scope>::new()] {
                        assert_eq!(
                            evaluate(a, &full_access, grants),
                            Decision::AllowedByFullAccess,
                            "Full access, allow_all {allow_all}, untrusted {untrusted}, recovered {recovered}"
                        );
                    }
                }
            }
        }
        // Steps 1 and 2 come first in every mode, Full access included.
        for (allow_all, full_access) in [(false, false), (true, false), (false, true), (true, true)]
        {
            let mode = TurnContext {
                allow_all,
                full_access,
                ..ready()
            };
            let mut off = mode;
            off.tool_enabled = false;
            assert!(
                matches!(evaluate(&full, &off, &Everything), Decision::Refused { .. }),
                "group off, allow_all {allow_all}, full access {full_access}"
            );
            let mut not_ready = mode;
            not_ready.server_ready = false;
            assert!(
                matches!(
                    evaluate(&full, &not_ready, &Everything),
                    Decision::Refused { .. }
                ),
                "not ready, allow_all {allow_all}, full access {full_access}"
            );
            let mut limited = full.clone();
            limited.hard_limit = Some("the program is inside an approved folder".into());
            assert!(
                matches!(
                    evaluate(&limited, &mode, &Everything),
                    Decision::Denied { .. }
                ),
                "hard limit, allow_all {allow_all}, full access {full_access}"
            );
        }
        assert_eq!(
            serde_json::to_value(&scope).unwrap(),
            serde_json::json!({"type": "codingApp", "app": "claudeCode", "folder": "/p"})
        );
    }

    #[test]
    fn skills_do_not_prompt_but_respect_steps_1_and_2() {
        let s = action(Scope::Skill, Risk::Normal, true, false);
        assert_eq!(
            evaluate(&s, &ready(), &BTreeSet::new()),
            Decision::AllowedByGrant
        );
        let mut t = ready();
        t.tool_enabled = false;
        assert!(matches!(
            evaluate(&s, &t, &BTreeSet::new()),
            Decision::Refused { .. }
        ));
        let mut s2 = s.clone();
        s2.hard_limit = Some("outside".into());
        assert!(matches!(
            evaluate(&s2, &ready(), &BTreeSet::new()),
            Decision::Denied { .. }
        ));
    }

    /// rea (0.0.6, item 5) in the three modes. Opening or checking a file
    /// ([`Scope::FileAnalysis`]) is a read: in Ask first a card with "Allow for this chat",
    /// whose grant covers only rea in that folder (not the file tools, and a read grant does
    /// not cover rea); in Allow all and Full access it runs, also after untrusted content and
    /// when recovered from text, since it sends nothing out. Work on the chat's open file
    /// ([`Scope::FileAnalysisSession`]) never asks and is never granted; Full access is
    /// decided first, so it is recorded as Full access there. Steps 1 and 2 hold everywhere.
    #[test]
    fn file_analysis_is_a_grantable_read_and_session_work_never_asks() {
        let folder = || Scope::FileAnalysis {
            folder: "/p".into(),
        };
        let open = Action {
            server: "reverse".into(),
            tool: "open_binary".into(),
            ..action(folder(), Risk::Normal, true, false)
        };
        let session = Action {
            server: "reverse".into(),
            tool: "procedure_pseudo_code".into(),
            ..action(Scope::FileAnalysisSession, Risk::Normal, true, false)
        };
        let none: BTreeSet<Scope> = BTreeSet::new();
        let granted: BTreeSet<Scope> = [folder()].into();
        let read_granted: BTreeSet<Scope> = [Scope::FileRead {
            folder: "/p".into(),
        }]
        .into();
        let card = Decision::Ask {
            card: CardKind::Grantable,
            reason: AskReason::Normal,
        };
        let turns = |allow_all: bool, full_access: bool| {
            [(false, false), (true, false), (false, true), (true, true)].map(
                |(untrusted, recovered)| TurnContext {
                    untrusted_in_turn: untrusted,
                    recovered_from_text: recovered,
                    allow_all,
                    full_access,
                    ..ready()
                },
            )
        };

        // Ask first: a card that offers "Allow for this chat"; the grant covers the folder.
        for t in turns(false, false) {
            assert_eq!(evaluate(&open, &t, &none), card, "{t:?}");
            assert_eq!(evaluate(&open, &t, &granted), Decision::AllowedByGrant);
            assert_eq!(evaluate(&open, &t, &read_granted), card, "{t:?}");
            assert_eq!(evaluate(&session, &t, &none), Decision::AllowedByGrant);
        }
        assert!(!granted.covers(&Scope::FileRead {
            folder: "/p".into()
        }));
        assert!(!granted.covers(&Scope::FileAnalysis {
            folder: "/q".into()
        }));
        assert!(!read_granted.covers(&folder()));
        // Allow all: runs, grant or not, untrusted content or not.
        for t in turns(true, false) {
            for grants in [&none, &granted] {
                assert_eq!(
                    evaluate(&open, &t, grants),
                    Decision::AllowedByMode,
                    "{t:?}"
                );
            }
            assert_eq!(evaluate(&session, &t, &none), Decision::AllowedByGrant);
        }
        // Full access: runs, and session work is recorded as Full access.
        for allow_all in [false, true] {
            for t in turns(allow_all, true) {
                assert_eq!(
                    evaluate(&open, &t, &none),
                    Decision::AllowedByFullAccess,
                    "{t:?}"
                );
                assert_eq!(
                    evaluate(&session, &t, &none),
                    Decision::AllowedByFullAccess,
                    "{t:?}"
                );
            }
        }
        // Session work is never granted, even when the scope is in the set, and a describer
        // that raised it to always-ask gets Allow once / Deny only.
        let set: BTreeSet<Scope> = [Scope::FileAnalysisSession].into();
        assert!(!set.covers(&Scope::FileAnalysisSession));
        let raised = Action {
            risk: Risk::AlwaysAsk,
            ..session.clone()
        };
        assert_eq!(
            evaluate(&raised, &ready(), &set),
            Decision::Ask {
                card: CardKind::OnceOnly,
                reason: AskReason::AlwaysAsk
            }
        );
        // Steps 1 and 2 first, in every mode.
        for (allow_all, full_access) in [(false, false), (true, false), (false, true)] {
            let mode = TurnContext {
                allow_all,
                full_access,
                ..ready()
            };
            for a in [&open, &session] {
                let mut off = mode;
                off.tool_enabled = false;
                assert!(matches!(
                    evaluate(a, &off, &granted),
                    Decision::Refused { .. }
                ));
                let mut limited = a.clone();
                limited.hard_limit = Some("That file is in harnessUI's own folders.".into());
                assert!(matches!(
                    evaluate(&limited, &mode, &granted),
                    Decision::Denied { .. }
                ));
            }
        }
        assert_eq!(
            serde_json::to_value(folder()).unwrap(),
            serde_json::json!({"type": "fileAnalysis", "folder": "/p"})
        );
        assert_eq!(
            serde_json::to_value(Scope::FileAnalysisSession).unwrap(),
            serde_json::json!({"type": "fileAnalysisSession"})
        );
    }

    /// Website capture (0.0.7, P7: `browser_capture_site`) is a write into an approved
    /// folder after opening a site: in Ask first a card that offers "Allow for this chat",
    /// whose grant covers that site into that folder only; a grant for the site or for writes
    /// in the folder does not cover it, and it covers neither. Outbound, so it asks after
    /// untrusted content; in Allow all it asks then only when it opens another site
    /// (`network`); in Full access it runs. Hard limits hold in every mode.
    #[test]
    fn site_capture_has_its_own_grant_and_follows_the_modes() {
        let scope = |origin: &str, folder: &str| Scope::SiteCapture {
            origin: origin.into(),
            folder: folder.into(),
        };
        let capture = Action {
            server: "browser".into(),
            tool: "browser_capture_site".into(),
            network: true,
            ..action(scope("https://a.example", "/p"), Risk::Normal, false, true)
        };
        let none: BTreeSet<Scope> = BTreeSet::new();
        let granted: BTreeSet<Scope> = [scope("https://a.example", "/p")].into();
        let others: BTreeSet<Scope> = [
            Scope::Site {
                origin: "https://a.example".into(),
            },
            Scope::FileWrite {
                folder: "/p".into(),
            },
        ]
        .into();
        let card = Decision::Ask {
            card: CardKind::Grantable,
            reason: AskReason::Normal,
        };
        assert_eq!(evaluate(&capture, &ready(), &none), card);
        assert_eq!(evaluate(&capture, &ready(), &others), card);
        assert_eq!(
            evaluate(&capture, &ready(), &granted),
            Decision::AllowedByGrant
        );
        assert!(!granted.covers(&scope("https://b.example", "/p")));
        assert!(!granted.covers(&scope("https://a.example", "/q")));
        assert!(!granted.covers(&Scope::Site {
            origin: "https://a.example".into()
        }));
        assert!(!granted.covers(&Scope::FileWrite {
            folder: "/p".into()
        }));
        let untrusted = TurnContext {
            untrusted_in_turn: true,
            ..ready()
        };
        assert_eq!(
            evaluate(&capture, &untrusted, &granted),
            Decision::Ask {
                card: CardKind::Grantable,
                reason: AskReason::UntrustedContentThenOutbound
            }
        );
        let allow_all = TurnContext {
            allow_all: true,
            ..ready()
        };
        assert_eq!(
            evaluate(&capture, &allow_all, &none),
            Decision::AllowedByMode
        );
        assert_eq!(
            evaluate(
                &capture,
                &TurnContext {
                    untrusted_in_turn: true,
                    ..allow_all
                },
                &none
            ),
            Decision::Ask {
                card: CardKind::Grantable,
                reason: AskReason::UntrustedContentThenOutbound
            }
        );
        let same_site = Action {
            network: false,
            ..capture.clone()
        };
        assert_eq!(
            evaluate(
                &same_site,
                &TurnContext {
                    untrusted_in_turn: true,
                    ..allow_all
                },
                &none
            ),
            Decision::AllowedByMode
        );
        let full = TurnContext {
            full_access: true,
            untrusted_in_turn: true,
            ..ready()
        };
        assert_eq!(
            evaluate(&capture, &full, &none),
            Decision::AllowedByFullAccess
        );
        let mut limited = capture.clone();
        limited.hard_limit = Some("outside the approved folders".into());
        for t in [ready(), allow_all, full] {
            assert!(matches!(
                evaluate(&limited, &t, &granted),
                Decision::Denied { .. }
            ));
        }
        assert_eq!(
            serde_json::to_value(scope("https://a.example", "/p")).unwrap(),
            serde_json::json!({"type": "siteCapture", "origin": "https://a.example", "folder": "/p"})
        );
    }

    #[test]
    fn library_scope_asks_once_and_runs_in_allow_all() {
        let lib = Action {
            server: "library".into(),
            tool: "search_library".into(),
            ..action(Scope::Library, Risk::Normal, true, false)
        };
        let none: BTreeSet<Scope> = BTreeSet::new();
        let granted: BTreeSet<Scope> = BTreeSet::from([Scope::Library]);
        assert_eq!(
            evaluate(&lib, &ready(), &none),
            Decision::Ask {
                card: CardKind::Grantable,
                reason: AskReason::Normal
            }
        );
        assert_eq!(evaluate(&lib, &ready(), &granted), Decision::AllowedByGrant);
        // Allow all runs library without asking, even after earlier outside content.
        let allow_all = TurnContext {
            allow_all: true,
            untrusted_in_turn: true,
            ..ready()
        };
        assert_eq!(evaluate(&lib, &allow_all, &none), Decision::AllowedByMode);
        let full = TurnContext {
            full_access: true,
            ..ready()
        };
        assert_eq!(evaluate(&lib, &full, &none), Decision::AllowedByFullAccess);
        assert_eq!(
            serde_json::to_value(Scope::Library).unwrap(),
            serde_json::json!({"type": "library"})
        );
    }

    #[test]
    fn needs_internet_asks_once_only_in_ask_and_allow_all_and_never_by_grant() {
        let scope = Scope::Command {
            program: "/usr/bin/curl".into(),
            args: vec!["https://example.com".into()],
            cwd: "/p".into(),
        };
        let granted: BTreeSet<Scope> = BTreeSet::from([scope.clone()]);
        for risk in [Risk::NeedsInternet, Risk::InternetAllowed] {
            let act = action(scope.clone(), risk, false, true);
            // Ask first, even with a grant for the exact command: always once-only NeedsInternet.
            assert_eq!(
                evaluate(&act, &ready(), &granted),
                Decision::Ask {
                    card: CardKind::OnceOnly,
                    reason: AskReason::NeedsInternet,
                }
            );
            // Allow all: also once-only NeedsInternet.
            let allow_all = TurnContext {
                allow_all: true,
                ..ready()
            };
            assert_eq!(
                evaluate(&act, &allow_all, &granted),
                Decision::Ask {
                    card: CardKind::OnceOnly,
                    reason: AskReason::NeedsInternet,
                }
            );
            // Full access: allowed without asking.
            let full = TurnContext {
                full_access: true,
                ..ready()
            };
            assert_eq!(
                evaluate(&act, &full, &granted),
                Decision::AllowedByFullAccess
            );
        }
        assert_eq!(
            serde_json::to_value(AskReason::NeedsInternet).unwrap(),
            serde_json::json!("needsInternet")
        );
    }

    #[test]
    fn make_media_always_asks_once_only_except_in_full_access() {
        let act = action(Scope::MakeMedia, Risk::Normal, false, false);
        let granted: BTreeSet<Scope> = BTreeSet::from([Scope::MakeMedia]);
        assert!(!granted.covers(&Scope::MakeMedia));
        assert_eq!(
            evaluate(&act, &ready(), &granted),
            Decision::Ask {
                card: CardKind::OnceOnly,
                reason: AskReason::AlwaysAsk,
            }
        );
        let allow_all = TurnContext {
            allow_all: true,
            ..ready()
        };
        assert_eq!(
            evaluate(&act, &allow_all, &granted),
            Decision::Ask {
                card: CardKind::OnceOnly,
                reason: AskReason::StillAsksInAllowAll,
            }
        );
        let full = TurnContext {
            full_access: true,
            ..ready()
        };
        assert_eq!(
            evaluate(&act, &full, &granted),
            Decision::AllowedByFullAccess
        );
    }

    #[test]
    fn scheduled_turn_auto_allows_only_local_read_only_and_ignores_full_access() {
        let sched = TurnContext {
            scheduled: true,
            allow_all: true,
            full_access: true,
            ..ready()
        };
        let none = BTreeSet::new();
        let file_read = action(
            Scope::FileRead {
                folder: "/p".into(),
            },
            Risk::Normal,
            true,
            false,
        );
        assert_eq!(
            evaluate(&file_read, &sched, &none),
            Decision::AllowedBySchedule
        );

        let lib = action(Scope::Library, Risk::Normal, true, false);
        assert_eq!(evaluate(&lib, &sched, &none), Decision::AllowedBySchedule);

        let file_write = action(
            Scope::FileWrite {
                folder: "/p".into(),
            },
            Risk::Normal,
            false,
            false,
        );
        assert_eq!(
            evaluate(&file_write, &sched, &none),
            Decision::Ask {
                card: CardKind::OnceOnly,
                reason: AskReason::Scheduled,
            }
        );

        let web = action(Scope::WebSearch, Risk::Normal, true, true);
        assert_eq!(
            evaluate(&web, &sched, &none),
            Decision::Ask {
                card: CardKind::OnceOnly,
                reason: AskReason::Scheduled,
            }
        );
    }
}
