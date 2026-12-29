//! The state machine behind [`super::run_turn`].

use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

use futures_util::StreamExt;
use serde_json::{Map, Value};
use tokio_util::sync::CancellationToken;

use super::{
    Approval, ApprovalRequest, CallDecision, CompactionStage, CompactionSummary,
    MAX_INVALID_CALLS_PER_TOOL, MAX_MISTAKES, NO_ANSWER_MESSAGE, SUMMARISING_NOTE,
    SUMMARY_FAILED_NOTE, TOOLS_REJECTED_NOTE, TurnDeps, TurnEvent, TurnInput, TurnOutcome,
    TurnStatus, UsageTotals, repeat_limit, repeat_warning_at,
};
use crate::client::ProviderKind;
use crate::context::{
    ContextBudget, KEPT_RESULT_IMAGES, PinnedDoNotFit, SUMMARY_CHARS_PER_TOKEN, ToolsDoNotFit,
    call_groups, cut_summary, drop_old_result_images, estimate_message, estimate_request,
    fold_instruction, group_digits, picture_room, pictures_left_out_note, pinned_allowance,
    stub_results, summarisable_prefix, summary_instruction, tokens_for_chars, tokens_with_words,
    truncate_head_tail, turn_starts,
};
use crate::error::{ProviderError, chat_too_long};
use crate::estimate::{BASELINE_CHARS_PER_TOKEN, TokenCalibrator};
use crate::history::{
    CallRecord, CallStatus, HistoryMessage, Part, ResultRecord, STOPPED_TEXT, UNKNOWN_TOOL_NAME,
    normalize,
};
use crate::parse::{
    Recovered, RecoveryContext, ToolInfo, cut_off_call, recover_tool_calls, repair_arguments,
    strip_tool_markup, unfinished_call, writes_tool_result,
};
use crate::prompt::{
    Preamble, Projection, RUN_SUBAGENT, Reach, SystemParts, ToolGuide, append_result_note,
    pinned_for_prompt, project, sanitize_schema, schema_has_raw_control_tokens, system_message,
};
use crate::stream::{
    AccumulatedToolCall, ArgumentsStatus, FinishReason, StreamEvent, Timings, ToolCallAccumulator,
    Usage,
};
use crate::types::{
    ChatMessage, ChatRequest, ContentPart, MessageContent, Role, ToolChoice, ToolSpec,
};

/// How long a tool may take to return after the turn is cancelled before the loop stops
/// waiting for it.
const CANCEL_GRACE: Duration = Duration::from_millis(250);
/// The longest tool description sent to the model, in characters.
const MAX_DESCRIPTION_CHARS: usize = 2_000;
/// Compaction summaries one request may trigger (stage 2 of ARCHITECTURE.md 8.4).
const MAX_SUMMARY_ROUNDS: u32 = 4;
/// Candidate summary requests counted before a round gives up on finding one that fits.
const MAX_SUMMARY_FIT_TRIES: usize = 6;
/// [0.0.7] The app's tool that runs a tool that is on but not in the turn's list.
const CALL_TOOL: &str = "call_tool";
/// [0.0.7] The app note for the one retry after a reply that wrote a tool result itself.
const WROTE_A_RESULT_NOTE: &str = super::WROTE_A_RESULT_NOTE;
/// [0.0.7] What the user is told when the retry wrote one too.
const MADE_UP_RESULT_NOTE: &str = super::MADE_UP_RESULT_NOTE;

/// Which summary a request writes ([`Turn::write_summary`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SummaryKind {
    /// The old summary rewritten under a smaller context's cap.
    Fold,
    /// A summary of the oldest earlier messages, folding in the summary before it.
    Earlier,
}

/// What stage 2 would do next, decided by one function for the turn and its preview.
enum SummaryPlan {
    /// Nothing earlier needs summarising (none left, or what stays verbatim fits).
    Nothing,
    /// One round: the summary request for the oldest `prefix` earlier messages.
    Round { prefix: usize, request: ChatRequest },
    /// Not even the oldest whole turn fits in a summary request.
    DoesNotFit,
}

mod carry_over;
mod inert;
mod preview;

pub(super) use carry_over::summarise_chat;
pub(super) use preview::preview;

/// What to do after a response was handled.
enum Next {
    /// Make the next model call.
    Continue,
    /// End the turn now.
    End(TurnStatus),
    /// End the turn after one wrap-up request.
    WrapUp(TurnStatus),
}

/// One streamed response.
#[derive(Debug, Default)]
struct Reply {
    content: String,
    reasoning: String,
    calls: Vec<AccumulatedToolCall>,
    finish: Option<FinishReason>,
    usage: Option<Usage>,
    /// The stream ended without the server saying the reply was finished.
    unfinished: bool,
}

enum Attempt {
    Done(Reply),
    /// The turn was cancelled; `content` is what streamed before.
    Cancelled {
        content: String,
        reasoning: String,
    },
    Failed(ProviderError),
}

/// The arguments of a call as they arrived.
#[derive(Debug, Clone)]
enum RawArgs {
    /// Parsed JSON (any type; repair turns a double-encoded string into an object).
    Value(Value),
    /// Not JSON at all.
    Unreadable(String),
    /// Cut off by the output limit.
    CutOff,
    /// A recovered marker call that cannot run.
    Failed(String),
}

/// A call waiting to be processed.
struct Pending {
    record: CallRecord,
    verdict: Verdict,
}

/// The result of checking a call before anything runs.
enum Verdict {
    /// Ready for policy.
    Ready,
    /// Unknown tool, unreadable or invalid arguments: a mistake.
    Invalid(String),
    /// Cut off by the output limit.
    CutOff,
}

/// What processing one call means for the rest of the response and the turn.
enum Flow {
    Continue,
    /// Do not run the rest of this response.
    StopRest(String),
    /// The turn was cancelled.
    Stopped,
    MistakeBudget,
    LoopDetected,
    /// The same tool was cut off twice.
    OutputLimit(String),
}

/// One processed call.
struct Processed {
    result: ResultRecord,
    decision: CallDecision,
    action: Option<policy::Action>,
    full_text: Option<String>,
    ui: Option<Value>,
    flow: Flow,
}

impl Processed {
    fn synthetic(call: &CallRecord, status: CallStatus, notes: Vec<String>, flow: Flow) -> Self {
        let decision = match &status {
            CallStatus::Cancelled => CallDecision::Cancelled,
            CallStatus::Refused => CallDecision::Refused {
                reason: notes.first().cloned().unwrap_or_default(),
            },
            _ => CallDecision::NotEvaluated,
        };
        Self {
            result: ResultRecord::synthetic(call, status, notes),
            decision,
            action: None,
            full_text: None,
            ui: None,
            flow,
        }
    }
}

pub(super) struct Turn<'a> {
    deps: TurnDeps<'a>,
    input: TurnInput,
    cancel: CancellationToken,
    tools: Vec<ToolInfo>,
    /// Enabled tools left out because their schema has a control token where it cannot
    /// be cleaned.
    withheld_tools: Vec<String>,
    /// [0.0.7] Those and the kept-back tools with such a schema: the tool list leaves them out.
    unlisted_tools: Vec<String>,
    tools_on: bool,
    specs: Vec<ToolSpec>,
    exact_counting: bool,
    system: String,
    /// The chat before this turn (messages covered by the summary removed).
    earlier: Vec<HistoryMessage>,
    /// Leading messages of `earlier` summarised during this turn.
    earlier_skip: usize,
    /// Compaction stage 1 applied.
    stub_earlier: bool,
    /// This turn's messages: the user's message, then everything the turn appends.
    turn: Vec<HistoryMessage>,
    /// Where the appended messages start in `turn`.
    new_from: usize,
    /// Calls of this turn whose results are stubbed (stage 3).
    stubbed: HashSet<String>,
    summary: Option<CompactionSummary>,
    /// A summary of earlier messages could not be made: no more are tried in this turn.
    summary_failed: bool,
    /// The old summary could not be rewritten under this context's cap: it is cut for this
    /// turn and not tried again in it. Summaries of earlier messages are still tried.
    fold_failed: bool,
    /// [`SUMMARY_FAILED_NOTE`] was sent (once per turn).
    failure_noted: bool,
    budget: ContextBudget,
    calibrator: TokenCalibrator,
    /// Correction for counts after the server rejected a request as too long.
    overflow_scale: f64,
    usage: UsageTotals,
    step: u32,
    mistakes: u32,
    mistakes_by_tool: HashMap<String, u32>,
    last_call: Option<(String, Value)>,
    repeats: u32,
    denied: Vec<(String, Value, Option<String>)>,
    untrusted: bool,
    cut_offs: HashMap<String, u32>,
    last_max_tokens: u32,
    /// The wrap-up instruction, appended to the last result in the wrap-up request only.
    wrap_note: Option<String>,
    /// [0.0.7] A note for the next request only: the model wrote a tool result itself
    /// ([`WROTE_A_RESULT_NOTE`]). Cleared as soon as that request is built.
    retry_note: Option<&'static str>,
    truncation_noted: bool,
    /// [0.4.0 A3] Stage 2 summarises every earlier message, not only what does not fit
    /// ([`summarise_chat`]); set only there.
    summarise_all: bool,
    /// [0.5.0 A7] The server turned a request down because of the tools of connected servers
    /// and the turn asked again without them ([`TurnOutcome::external_tools_rejected`]).
    external_tools_rejected: bool,
}

impl<'a> Turn<'a> {
    pub(super) fn new(deps: TurnDeps<'a>, mut input: TurnInput, cancel: CancellationToken) -> Self {
        // The messages the summary stands for are left out before normalising, while the
        // stored results still carry their ids.
        let (_, history) = split_covered(std::mem::take(&mut input.history), &covered_ids(&input));
        let history = normalize(history);
        let split = history
            .iter()
            .rposition(|message| message.role == Role::User)
            .unwrap_or(history.len());
        let mut earlier = history;
        let turn = earlier.split_off(split);
        // Untrusted content already in the turn: an attachment, or the output of a call made
        // before the turn was interrupted and resumed (D9).
        let untrusted = turn.iter().any(|message| {
            message.parts.iter().any(|part| match part {
                Part::Attachment { .. } => true,
                Part::ToolResult(result) => !result.text.is_empty() || !result.images.is_empty(),
                _ => false,
            })
        });
        // A tool whose schema has a control token where it cannot be cleaned is not offered
        // (and so cannot be called); the user is told at the start of the turn.
        let clean = |tool: &ToolInfo| {
            !schema_has_raw_control_tokens(&tool.input_schema, deps.sanitizer)
                && deps
                    .tools
                    .llama_schema(&tool.name)
                    .is_none_or(|s| !schema_has_raw_control_tokens(&s, deps.sanitizer))
        };
        let (tools, withheld): (Vec<ToolInfo>, Vec<ToolInfo>) = if input.caps.tools {
            deps.tools.tools().into_iter().partition(clean)
        } else {
            (Vec::new(), Vec::new())
        };
        let withheld_tools: Vec<String> = withheld.into_iter().map(|tool| tool.name).collect();
        // [0.0.7] The tool list leaves such a tool out whether or not this turn shows it, so
        // the system message does not change on the turn it is first shown.
        let mut unlisted_tools = withheld_tools.clone();
        if input.caps.tools {
            unlisted_tools.extend(
                deps.tools
                    .kept_back()
                    .into_iter()
                    .filter(|tool| !clean(tool))
                    .map(|tool| tool.name),
            );
        }
        let tools_on = !tools.is_empty();
        let exact_counting =
            input.caps.local && deps.client.config().kind == ProviderKind::LlamaServer;
        let calibrator = input.calibrator.clone();
        let new_from = turn.len();
        let mut this = Self {
            deps,
            cancel,
            tools,
            withheld_tools,
            unlisted_tools,
            tools_on,
            specs: Vec::new(),
            exact_counting,
            system: String::new(),
            earlier,
            earlier_skip: 0,
            stub_earlier: false,
            turn,
            new_from,
            stubbed: HashSet::new(),
            summary: input.summary.clone(),
            summary_failed: false,
            fold_failed: false,
            failure_noted: false,
            budget: ContextBudget::new(input.caps.n_ctx, 0),
            calibrator,
            overflow_scale: 1.0,
            usage: UsageTotals::default(),
            step: 0,
            mistakes: 0,
            mistakes_by_tool: HashMap::new(),
            last_call: None,
            repeats: 0,
            denied: Vec::new(),
            untrusted,
            cut_offs: HashMap::new(),
            last_max_tokens: 0,
            wrap_note: None,
            retry_note: None,
            truncation_noted: false,
            summarise_all: false,
            external_tools_rejected: false,
            input,
        };
        this.specs = this.tool_specs();
        this.rebuild_system();
        // [0.5.0 A7] A remote model whose server already turned the tools of connected servers
        // down starts without them: no failing first request and no note. Here, not in the
        // loop, so the Context tab's preview is the request the turn sends.
        if this.input.start_without_external_tools
            && !this.input.caps.local
            && this.has_external_tools_to_drop()
        {
            this.drop_external_tools();
        }
        this
    }

    pub(super) async fn run(mut self) -> TurnOutcome {
        let status = self.run_inner().await;
        self.finish(status)
    }

    async fn run_inner(&mut self) -> TurnStatus {
        // The turn starts at the last user message; anything after it may only be the calls
        // and results of an interrupted turn, never an answer (that turn is over).
        let answered = self
            .turn
            .last()
            .is_some_and(|m| m.role == Role::Assistant && !m.has_tool_calls());
        if answered
            || self
                .turn
                .first()
                .is_none_or(|message| message.role != Role::User)
        {
            return failed(
                "no_user_message",
                "There is no message to answer: the chat does not end with a user message.",
            );
        }
        if !self.withheld_tools.is_empty() {
            self.emit(TurnEvent::AppNote {
                text: format!(
                    "Not offered to the model: {}. Their settings from the server contain text \
                     the model could mistake for chat markup. Turn them off, or ask the \
                     server's author to fix them.",
                    self.withheld_tools.join(", ")
                ),
            });
        }
        // A summary written when the model had a larger context is folded under this
        // context's cap before anything is measured, so it cannot crowd out the tools.
        if let Err(status) = self.fold_summary().await {
            return status;
        }
        if let Err(status) = self.measure().await {
            return status;
        }
        loop {
            if self.cancel.is_cancelled() {
                return TurnStatus::Stopped;
            }
            self.step += 1;
            self.emit(TurnEvent::StepStarted { step: self.step });
            let reply = match self.request(ToolChoice::Auto, false).await {
                Ok(reply) => reply,
                Err(status) => return status,
            };
            match self.handle_reply(reply).await {
                Next::Continue => {}
                Next::End(status) => return status,
                Next::WrapUp(status) => return self.wrap_up(status).await,
            }
        }
    }

    fn finish(mut self, status: TurnStatus) -> TurnOutcome {
        let answered = self
            .turn
            .last()
            .is_some_and(|m| m.role == Role::Assistant && !m.has_tool_calls() && !m.is_blank());
        let has_user = self.turn.first().is_some_and(|m| m.role == Role::User);
        if !answered && has_user {
            self.append(HistoryMessage::stopped());
        }
        let outcome = TurnOutcome {
            status,
            messages: self.turn[self.new_from.min(self.turn.len())..].to_vec(),
            usage: self.usage,
            summary: self.summary.clone(),
            budget: Some(self.budget),
            calibrator: self.calibrator.clone(),
            external_tools_rejected: self.external_tools_rejected,
        };
        self.emit(TurnEvent::Finished {
            outcome: outcome.clone(),
        });
        outcome
    }

    // ----- events and messages -------------------------------------------------------------

    fn emit(&self, event: TurnEvent) {
        self.deps.sink.event(event);
    }

    fn append(&mut self, message: HistoryMessage) {
        self.emit(TurnEvent::MessageCompleted {
            message: message.clone(),
        });
        self.turn.push(message);
    }

    fn chars_per_token(&self) -> f64 {
        if self.exact_counting {
            BASELINE_CHARS_PER_TOKEN
        } else {
            self.calibrator.chars_per_token()
        }
    }

    // ----- prompt --------------------------------------------------------------------------

    /// 0.4.0 A6: the turn offers tools from a connected server and the app's own tools too, so
    /// a request can be made again with the own ones alone. Never true when none would be left:
    /// switching every tool off is not what this does. [0.5.0 A7] Also what lets a turn start
    /// without them for a model whose server turned them down before.
    fn has_external_tools_to_drop(&self) -> bool {
        let tools = &self.deps.tools;
        self.tools_on
            && self.tools.iter().any(|t| !tools.is_builtin(&t.name))
            && self.tools.iter().any(|t| tools.is_builtin(&t.name))
    }

    /// 0.4.0 A6: leaves the tools of connected servers out for the rest of the turn: the
    /// system message's tool list and guide stop naming them, and a call to one gets the usual
    /// "No such tool" answer. Nothing is replayed: the rejected request produced no reply and
    /// ran no tool, `self.turn` is untouched, and earlier results stay in the history.
    fn drop_external_tools(&mut self) {
        let (own, dropped): (Vec<ToolInfo>, Vec<ToolInfo>) = std::mem::take(&mut self.tools)
            .into_iter()
            .partition(|t| self.deps.tools.is_builtin(&t.name));
        self.unlisted_tools
            .extend(dropped.into_iter().map(|t| t.name));
        self.tools = own;
        self.specs = self.tool_specs();
        self.rebuild_system();
    }

    fn tool_specs(&self) -> Vec<ToolSpec> {
        let llama = self.deps.client.config().kind == ProviderKind::LlamaServer;
        self.tools
            .iter()
            .map(|tool| {
                let schema = if llama {
                    self.deps
                        .tools
                        .llama_schema(&tool.name)
                        .unwrap_or_else(|| tool.input_schema.clone())
                } else {
                    tool.input_schema.clone()
                };
                let description: String = tool
                    .description
                    .chars()
                    .take(MAX_DESCRIPTION_CHARS)
                    .collect();
                ToolSpec::function(
                    tool.name.clone(),
                    self.deps.sanitizer.clean(&description),
                    sanitize_schema(&schema, self.deps.sanitizer),
                )
            })
            .collect()
    }

    fn rebuild_system(&mut self) {
        self.system = self.system_text(true);
    }

    /// The system message, with the user's pinned instructions or (to measure what they
    /// take) without them.
    fn system_text(&self, with_pinned: bool) -> String {
        let preamble = self.tools_on.then(|| {
            self.input
                .preamble
                .clone()
                .unwrap_or_else(|| Preamble::for_this_os(Vec::new()))
        });
        let pinned: &[String] = if with_pinned { &self.input.pinned } else { &[] };
        let tool_guide = self.tool_guide();
        system_message(
            &SystemParts {
                chat_prompt: &self.input.system_prompt,
                pinned,
                preamble: preamble.as_ref(),
                tool_guide: tool_guide.as_ref(),
                skills_index: self.input.skills_index.as_deref(),
                loaded_skills: &self.input.loaded_skills,
                summary: self.summary.as_ref().map(|s| s.text.as_str()),
            },
            self.deps.sanitizer,
        )
    }

    /// [0.0.7] The tool list and guide for the system message: only when tools are on, and
    /// without the tools that are never offered (`unlisted_tools`). How the model reaches a
    /// listed tool this turn does not offer is decided here, from the tools the turn offers:
    /// through `call_tool` only when the turn has it (a small context may have no room for
    /// it). That only changes when the turn's tools change, so the cached prompt is lost no
    /// more often than before.
    fn tool_guide(&self) -> Option<ToolGuide> {
        let guide = self.input.tool_guide.as_ref().filter(|_| self.tools_on)?;
        let mut guide = if self.unlisted_tools.is_empty() {
            guide.clone()
        } else {
            guide.without(&self.unlisted_tools)
        };
        let offered = |name: &str| self.tool(name).is_some();
        // A tool this host never runs (a helper's `run_subagent`) is not one the turn left out:
        // a helper's list then reads as its turn's, and keeps the cached prompt.
        let refused = |name: &str| self.deps.tools.refusal(name).is_some();
        guide.reach = if offered(CALL_TOOL) {
            Reach::CallTool
        } else if guide.names().all(|name| offered(name) || refused(name)) {
            Reach::All
        } else {
            Reach::Only(
                guide
                    .names()
                    .filter(|name| offered(name))
                    .map(str::to_owned)
                    .collect(),
            )
        };
        Some(guide)
    }

    fn projection(&self) -> Projection {
        Projection {
            tools: self.input.caps.tools,
            vision: self.input.caps.vision,
            preserve_reasoning: self.input.caps.preserve_reasoning,
            images_in_tool_results: self.input.caps.images_in_tool_results,
        }
    }

    /// The messages to send: earlier turns (after the summary, stage-1 stubs applied) and
    /// this turn (stage-3 stubs applied), normalised.
    fn view(&self) -> Vec<HistoryMessage> {
        let cpt = self.chars_per_token();
        let mut messages = self.earlier[self.earlier_skip..].to_vec();
        if self.stub_earlier {
            stub_results(&mut messages, |_| true, cpt);
        }
        let mut turn = self.turn.clone();
        if !self.stubbed.is_empty() {
            stub_results(&mut turn, |call| self.stubbed.contains(&call.id), cpt);
        }
        // App notes for the turn (a regenerate's earlier side effects) belong to the turn's own
        // user message, after its attachments and outside every delimiter. Attached here, not
        // to "the last user-role message" of the projection, they stay in one place for the
        // whole turn even when flattened results or image messages follow (8.5 "Stable
        // prefix").
        if !self.input.app_notes.is_empty()
            && let Some(user) = turn.first_mut().filter(|m| m.role == Role::User)
        {
            let notes = self
                .input
                .app_notes
                .iter()
                .map(|note| format!("[App note] {}", self.deps.sanitizer.clean(note.trim())))
                .collect::<Vec<_>>()
                .join("\n");
            user.parts.push(Part::Text(notes));
        }
        messages.extend(turn);
        drop_old_result_images(&mut messages, KEPT_RESULT_IMAGES);
        normalize(messages)
    }

    fn build_request(
        &self,
        messages: Vec<ChatMessage>,
        choice: ToolChoice,
        thinking_off: bool,
    ) -> ChatRequest {
        let template = &self.input.template;
        let mut request = ChatRequest::new(template.model.clone(), messages);
        request.temperature = template.temperature;
        request.top_p = template.top_p;
        request.top_k = template.top_k;
        request.extra = template.extra.clone();
        if self.tools_on {
            request.tools = self.specs.clone();
            request.tool_choice = Some(choice);
            request.parallel_tool_calls = Some(false);
        }
        if self.input.caps.thinking {
            // [0.0.7 P5] Claude's Messages API is told whether to think either way.
            let off = thinking_off || !self.input.thinking;
            request.thinking = Some(!off);
            if off {
                disable_thinking(&mut request, self.deps.client.config().kind);
            } else if self.input.thinking_limit != crate::ThinkingLimit::NoLimit {
                request.thinking_level = Some(self.input.thinking_limit);
            }
        }
        self.mark_failed_results(&mut request.messages);
        request
    }

    /// [0.0.7 P5] Marks the tool results of calls that failed, were refused or did not run,
    /// for servers that carry that apart from the text (Claude's `is_error`).
    fn mark_failed_results(&self, messages: &mut [ChatMessage]) {
        let failed: HashSet<&str> = self
            .earlier
            .iter()
            .chain(self.turn.iter())
            .flat_map(HistoryMessage::tool_results)
            .filter(|result| result.status != CallStatus::Ok)
            .map(|result| result.call_id.as_str())
            .collect();
        if failed.is_empty() {
            return;
        }
        for message in messages.iter_mut().filter(|m| m.role == Role::Tool) {
            message.is_error = message
                .tool_call_id
                .as_deref()
                .is_some_and(|id| failed.contains(id));
        }
    }

    fn request_for_view(
        &self,
        view: &[HistoryMessage],
        choice: ToolChoice,
        thinking_off: bool,
    ) -> ChatRequest {
        let sanitizer = self.deps.sanitizer;
        let mut messages = project(view, &self.system, &self.projection(), sanitizer);
        if let Some(note) = &self.wrap_note {
            append_result_note(&mut messages, note, sanitizer);
        }
        if let Some(note) = self.retry_note {
            append_result_note(&mut messages, note, sanitizer);
        }
        self.build_request(messages, choice, thinking_off)
    }

    // ----- counting and compaction ---------------------------------------------------------

    /// Counts a request: exactly on the local llama-server, otherwise estimated and
    /// calibrated. Returns the count to budget with and the baseline estimate.
    async fn count(&self, request: &ChatRequest) -> Result<(u32, u32), TurnStatus> {
        let baseline = estimate_request(request);
        let mut count = None;
        if self.exact_counting {
            let counted = tokio::select! {
                biased;
                () = self.cancel.cancelled() => return Err(TurnStatus::Stopped),
                counted = self.deps.client.count_tokens(request) => counted,
            };
            // A failed count falls back to the estimate; the request itself reports real
            // problems.
            count = counted.ok().flatten();
        }
        let count = count.unwrap_or_else(|| self.calibrator.calibrate(baseline));
        Ok((scale(count, self.overflow_scale), baseline))
    }

    /// Measures the fixed overhead F and checks that the pinned instructions and the tools
    /// fit (ARCHITECTURE.md 8.4).
    async fn measure(&mut self) -> Result<(), TurnStatus> {
        let fixed = self.fixed_overhead(true).await?;
        self.budget = ContextBudget::new(self.input.caps.n_ctx, fixed);
        // The pins are in F, so the budget above counts them; they are checked against a
        // share of their own, and the tools against theirs without the pins.
        let unpinned = self.check_pinned(fixed).await?;
        if self.tools_on && !ContextBudget::new(self.budget.n_ctx, unpinned).tools_fit() {
            let without = self.fixed_overhead(false).await?;
            let refusal = ToolsDoNotFit {
                tool_count: self.tools.len(),
                tool_tokens: fixed.saturating_sub(without),
                fixed_overhead: fixed,
                n_ctx: self.budget.n_ctx,
                budget: self.budget.budget,
            };
            return Err(failed("tools_do_not_fit", refusal.message()));
        }
        self.emit(TurnEvent::Budget {
            budget: self.budget,
        });
        Ok(())
    }

    /// Checks that the user's pinned instructions fit their share of the context, and
    /// returns the fixed overhead without them (`fixed` when nothing is pinned, without
    /// another count). Pins are never shortened or left out to make a turn fit: one that
    /// cannot carry them does not start, and says how much they take.
    async fn check_pinned(&self, fixed: u32) -> Result<u32, TurnStatus> {
        let plain = self.system_text(false);
        if plain == self.system {
            return Ok(fixed);
        }
        let unpinned = self.fixed_overhead_of(plain, true).await?;
        let refusal = PinnedDoNotFit {
            pin_count: pinned_for_prompt(&self.input.pinned, self.deps.sanitizer).len(),
            pinned_tokens: fixed.saturating_sub(unpinned),
            allowed_tokens: pinned_allowance(&self.budget),
            n_ctx: self.budget.n_ctx,
        };
        if refusal.pinned_tokens > refusal.allowed_tokens {
            return Err(failed("pinned_do_not_fit", refusal.message()));
        }
        Ok(unpinned)
    }

    async fn fixed_overhead(&self, with_tools: bool) -> Result<u32, TurnStatus> {
        self.fixed_overhead_of(self.system.clone(), with_tools)
            .await
    }

    async fn fixed_overhead_of(&self, system: String, with_tools: bool) -> Result<u32, TurnStatus> {
        // Some templates refuse a conversation without a user message; a one-character one
        // costs a token or two.
        let messages = vec![ChatMessage::system(system), ChatMessage::user(".")];
        let mut probe = self.build_request(messages, ToolChoice::Auto, false);
        if !with_tools {
            probe.tools.clear();
        }
        Ok(self.count(&probe).await?.0)
    }

    /// Builds the request for the next model call, compacting until it fits under the
    /// trigger (or at least under the budget). Returns the request and its baseline estimate.
    async fn prepare(
        &mut self,
        choice: ToolChoice,
        thinking_off: bool,
    ) -> Result<(ChatRequest, u32, u32), TurnStatus> {
        // A server that reported a smaller context than expected (`on_overflow`) can leave
        // the summary longer than this context allows: fold it, then measure F again.
        if self.fold_summary().await? {
            let fixed = self.fixed_overhead(true).await?;
            self.budget = ContextBudget::new(self.budget.n_ctx, fixed);
            self.emit(TurnEvent::Budget {
                budget: self.budget,
            });
        }
        let mut summaries = 0;
        loop {
            if self.cancel.is_cancelled() {
                return Err(TurnStatus::Stopped);
            }
            let view = self.view();
            let mut request = self.request_for_view(&view, choice, thinking_off);
            let (count, baseline) = self.count(&request).await?;
            if count > self.budget.trigger {
                if self.can_shorten_earlier() {
                    self.stub_earlier = true;
                    self.emit(TurnEvent::Compacted {
                        stage: CompactionStage::ShortenEarlierResults.number(),
                        summary: None,
                        covered_ids: Vec::new(),
                    });
                    continue;
                }
                // Each round summarises the oldest turns that fit in one summary request and
                // folds in the summary before it, so a long chat on a small window takes a
                // few rounds instead of one request that cannot fit.
                if summaries < MAX_SUMMARY_ROUNDS && self.summarise().await? {
                    summaries += 1;
                    continue;
                }
                if self.stub_next_turn_pair() {
                    self.emit(TurnEvent::Compacted {
                        stage: CompactionStage::ShortenTurnResults.number(),
                        summary: None,
                        covered_ids: Vec::new(),
                    });
                    continue;
                }
                if count > self.budget.budget {
                    return Err(failed("context_full", chat_too_long(self.input.caps.local)));
                }
            }
            let max_tokens = self.budget.max_tokens(count);
            request.max_tokens = Some(max_tokens);
            self.last_max_tokens = max_tokens;
            self.limit_thinking(&mut request, max_tokens, thinking_off);
            return Ok((request, baseline, count));
        }
    }

    /// Stage 1 can still run: earlier turns have tool results that are not stubbed yet.
    fn can_shorten_earlier(&self) -> bool {
        !self.stub_earlier && has_results(&self.earlier[self.earlier_skip..])
    }

    /// Gives thinking its own budget, so a reasoning model cannot spend the whole reply
    /// allowance on thought (ARCHITECTURE.md 8.2, "Reasoning"): half the output limit, or
    /// less when the user chose how long the model may think ([`TurnInput::thinking_limit`],
    /// [`crate::ThinkingLimit::budget`]). llama-server only; a budget set in the request
    /// template wins.
    fn limit_thinking(&self, request: &mut ChatRequest, max_tokens: u32, thinking_off: bool) {
        let thinking = self.input.caps.thinking && self.input.thinking && !thinking_off;
        if thinking
            && self.deps.client.config().kind == ProviderKind::LlamaServer
            && !request.extra.contains_key("reasoning_budget_tokens")
            && !request.extra.contains_key("thinking_budget_tokens")
        {
            request.set_extra(
                "reasoning_budget_tokens",
                Value::from(self.input.thinking_limit.budget(max_tokens)),
            );
        }
    }

    /// Stage 3: stubs the oldest call group of this turn that is not stubbed yet, never the
    /// latest one. Returns false when there is none.
    fn stub_next_turn_pair(&mut self) -> bool {
        let groups = call_groups(&self.turn, 0);
        let Some((_, older)) = groups.split_last() else {
            return false;
        };
        for group in older {
            if group.iter().all(|id| self.stubbed.contains(id)) {
                continue;
            }
            let worth_it = self
                .turn
                .iter()
                .flat_map(|m| m.tool_results())
                .any(|result| {
                    group.contains(&result.call_id)
                        && (result.text.chars().count() >= 240 || !result.images.is_empty())
                })
                || self.turn.iter().flat_map(|m| m.tool_calls()).any(|call| {
                    group.contains(&call.id)
                        && Value::Object(call.arguments.clone()).to_string().len() > 400
                });
            self.stubbed.extend(group.iter().cloned());
            if worth_it {
                return true;
            }
        }
        false
    }

    /// Stage 2: summarises the oldest earlier turns with the same model. Returns whether a
    /// summary was made. A summary that cannot be made is reported once
    /// ([`SUMMARY_FAILED_NOTE`]) and not tried again in this turn; the loop goes on with
    /// stage 3. A failed fold of the old summary does not stop it: this request is another
    /// one, and its instruction folds in the summary the turn goes on with.
    async fn summarise(&mut self) -> Result<bool, TurnStatus> {
        if self.summary_failed {
            return Ok(false);
        }
        let summary_cap = self.budget.summary_max_tokens();
        let (prefix, request) = match self.plan_summary().await? {
            SummaryPlan::Nothing => return Ok(false),
            SummaryPlan::DoesNotFit => {
                self.summary_failed = true;
                self.note_summary_failed();
                return Ok(false);
            }
            SummaryPlan::Round { prefix, request } => (prefix, request),
        };
        let Some(text) = self
            .write_summary(&request, summary_cap, SummaryKind::Earlier)
            .await?
        else {
            self.summary_failed = true;
            self.note_summary_failed();
            return Ok(false);
        };
        let mut covered: Vec<i64> = self
            .summary
            .as_ref()
            .map(|s| s.covered_ids.clone())
            .unwrap_or_default();
        covered.extend(
            self.earlier[self.earlier_skip..self.earlier_skip + prefix]
                .iter()
                .filter_map(|m| m.id),
        );
        self.earlier_skip += prefix;
        self.summary = Some(CompactionSummary {
            text: text.clone(),
            covered_ids: covered.clone(),
        });
        self.rebuild_system();
        self.emit(TurnEvent::Compacted {
            stage: CompactionStage::SummariseEarlier.number(),
            summary: Some(text),
            covered_ids: covered,
        });
        // The summary is part of the fixed overhead now.
        let fixed = self.fixed_overhead(true).await?;
        self.budget = ContextBudget::new(self.budget.n_ctx, fixed);
        self.emit(TurnEvent::Budget {
            budget: self.budget,
        });
        Ok(true)
    }

    /// What stage 2 would summarise next, and the request for it: the turn runs it, the
    /// preview reports it ([`super::NextCompaction::SummariseEarlier`]). The same counts as
    /// a turn makes (exact on the local server); nothing is sent to the model.
    async fn plan_summary(&self) -> Result<SummaryPlan, TurnStatus> {
        let cpt = self.chars_per_token();
        let mut earlier = self.earlier[self.earlier_skip..].to_vec();
        if earlier.is_empty() {
            return Ok(SummaryPlan::Nothing);
        }
        if self.stub_earlier {
            stub_results(&mut earlier, |_| true, cpt);
        }
        let calibrate = |message: &HistoryMessage| self.calibrated(message);
        let summary_cap = self.budget.summary_max_tokens();
        let wanted = self.summarisable(&earlier);
        if wanted == 0 {
            return Ok(SummaryPlan::Nothing);
        }
        // The summary request carries the fixed overhead and the messages it summarises, so it
        // must fit the budget itself. Summarise the longest run of whole turns that does; the
        // next round (see `prepare`) folds this summary into one covering the rest.
        let room = u64::from(
            self.budget
                .budget
                .saturating_sub(self.budget.fixed_overhead),
        );
        let mut cuts: Vec<usize> = turn_starts(&earlier)
            .into_iter()
            .filter(|cut| *cut > 0 && *cut < wanted)
            .chain(std::iter::once(wanted))
            .collect();
        let mut tokens_before = 0u64;
        let mut next = 0;
        cuts.retain(|cut| {
            tokens_before += earlier[next..*cut]
                .iter()
                .map(|m| u64::from(calibrate(m)))
                .sum::<u64>();
            next = *cut;
            tokens_before <= room
        });
        let instruction = summary_instruction(summary_cap * 2 / 3, self.summary.is_some());
        // The estimate picked the candidates; the count (exact on the local server) decides.
        for cut in cuts.into_iter().rev().take(MAX_SUMMARY_FIT_TRIES) {
            let request = self.summary_request(&earlier[..cut], &instruction, summary_cap);
            if self.count(&request).await?.0 <= self.budget.budget {
                return Ok(SummaryPlan::Round {
                    prefix: cut,
                    request,
                });
            }
        }
        Ok(SummaryPlan::DoesNotFit)
    }

    /// Streams a summary request without showing it and returns the summary; `None` when
    /// the server failed or the model wrote nothing. A summary longer than the cap (`cap`
    /// tokens, four characters each, whatever output limit the request carries) keeps its
    /// head and its tail ([`cut_summary`]), where the headings that start and end it are.
    /// A rewrite of the old summary that the output
    /// limit cut off, or whose stream ended early, is `None` too: it lost its last sections
    /// ("What is left", the exact paths), and stored in place of the old summary they would
    /// be gone for good. A summary of earlier messages cut off the same way is kept: the
    /// messages it replaces are left out either way, and without it the turn could not go on.
    async fn write_summary(
        &mut self,
        request: &ChatRequest,
        cap: u32,
        kind: SummaryKind,
    ) -> Result<Option<String>, TurnStatus> {
        self.emit(TurnEvent::AppNote {
            text: SUMMARISING_NOTE.to_owned(),
        });
        let reply = match self.stream(request, false).await {
            Attempt::Done(reply) => reply,
            Attempt::Cancelled { .. } => return Err(TurnStatus::Stopped),
            Attempt::Failed(_) => return Ok(None),
        };
        let cut_off = reply.unfinished || reply.finish == Some(FinishReason::Length);
        if cut_off && kind == SummaryKind::Fold {
            return Ok(None);
        }
        let text = strip_tool_markup(&reply.content);
        let text = text.trim();
        if text.is_empty() {
            return Ok(None);
        }
        let max_chars = usize::try_from(cap)
            .unwrap_or(usize::MAX)
            .saturating_mul(SUMMARY_CHARS_PER_TOKEN);
        Ok(Some(cut_summary(text, max_chars)))
    }

    /// Says, once per turn, that a summary could not be made.
    fn note_summary_failed(&mut self) {
        if !self.failure_noted {
            self.failure_noted = true;
            self.emit(TurnEvent::AppNote {
                text: SUMMARY_FAILED_NOTE.to_owned(),
            });
        }
    }

    /// The summary of earlier messages is longer than a summary written for this context
    /// may be: it was written when the model had a larger context.
    pub(super) fn summary_oversized(&self) -> bool {
        self.summary
            .as_ref()
            .is_some_and(|s| s.text.trim().chars().count() > self.budget.summary_max_chars())
    }

    /// Cuts an oversized summary to this context's cap (its head and tail), for this turn
    /// only: what the turn goes on with when the model cannot rewrite it, and the preview's
    /// stand-in for the rewrite.
    pub(super) fn cut_oversized_summary(&mut self) {
        let max_chars = self.budget.summary_max_chars();
        if let Some(summary) = self.summary.as_mut() {
            summary.text = cut_summary(&summary.text, max_chars);
        }
        self.rebuild_system();
    }

    /// Stage 2 for a summary that no longer fits a smaller context: the model rewrites it
    /// under this context's cap, covering the same messages ([`TurnEvent::Compacted`] carries
    /// the new text, so the app stores it in place of the old one). The request may write
    /// twice the cap ([`ContextBudget::fold_max_tokens`]); a rewrite that ends past the cap
    /// is cut to it, keeping its head and its tail. When that request cannot fit, the model
    /// writes nothing or its rewrite is cut off, the failure is reported and
    /// the summary is cut to the cap for this turn (not stored), so the turn still goes on,
    /// and summaries of earlier messages can still be made from it. Returns whether the
    /// summary changed.
    async fn fold_summary(&mut self) -> Result<bool, TurnStatus> {
        if !self.summary_oversized() {
            return Ok(false);
        }
        let cap = self.budget.summary_max_tokens();
        let mut text = None;
        if !self.fold_failed && !self.summary_failed {
            // Room to run past the cap, so a long rewrite still ends and is cut to the cap
            // (head and tail) instead of being cut off by the output limit.
            let mut request = self.summary_request(
                &[],
                &fold_instruction(cap * 2 / 3),
                self.budget.fold_max_tokens(),
            );
            let mut fits = self.count(&request).await?.0 <= self.budget.budget;
            if !fits && !request.tools.is_empty() {
                // The tool list is there only so the server can reuse its cached prompt.
                request.tools.clear();
                request.tool_choice = None;
                request.parallel_tool_calls = None;
                fits = self.count(&request).await?.0 <= self.budget.budget;
            }
            if fits {
                text = self.write_summary(&request, cap, SummaryKind::Fold).await?;
            }
        }
        let covered_ids = self
            .summary
            .as_ref()
            .map(|s| s.covered_ids.clone())
            .unwrap_or_default();
        match text {
            Some(text) => {
                self.summary = Some(CompactionSummary {
                    text: text.clone(),
                    covered_ids: covered_ids.clone(),
                });
                self.rebuild_system();
                self.emit(TurnEvent::Compacted {
                    stage: CompactionStage::SummariseEarlier.number(),
                    summary: Some(text),
                    covered_ids,
                });
            }
            None => {
                self.fold_failed = true;
                self.note_summary_failed();
                self.cut_oversized_summary();
            }
        }
        Ok(true)
    }

    /// A stored message's estimate as this turn counts: calibrated unless the server
    /// counts exactly.
    fn calibrated(&self, message: &HistoryMessage) -> u32 {
        if self.exact_counting {
            estimate_message(message)
        } else {
            self.calibrator.calibrate(estimate_message(message))
        }
    }

    /// Stage 2: how many of the oldest `earlier` messages a summary would replace, so that
    /// the rest, this turn and the summary fit under the trigger.
    fn summarisable(&self, earlier: &[HistoryMessage]) -> usize {
        if self.summarise_all {
            return earlier.len();
        }
        let turn_tokens: u32 = self.turn.iter().map(|m| self.calibrated(m)).sum();
        let keep = self
            .budget
            .trigger
            .saturating_sub(self.budget.fixed_overhead)
            .saturating_sub(turn_tokens)
            .saturating_sub(self.budget.summary_max_tokens());
        summarisable_prefix(earlier, keep, |m| self.calibrated(m))
    }

    /// The stage-2 summary request for `messages` (the oldest earlier messages): the same
    /// system message and tool list as the conversation (`tool_choice: none`, thinking off),
    /// the messages, then the fixed summary instruction in a user message.
    fn summary_request(
        &self,
        messages: &[HistoryMessage],
        instruction: &str,
        max_tokens: u32,
    ) -> ChatRequest {
        let to_summarise = normalize(messages.to_vec());
        let sanitizer = self.deps.sanitizer;
        let mut chat = project(&to_summarise, &self.system, &self.projection(), sanitizer);
        if chat.last().is_some_and(|m| m.role == Role::Tool) {
            chat.push(ChatMessage::assistant(STOPPED_TEXT));
        }
        match chat.last_mut() {
            Some(last) if last.role == Role::User => match &mut last.content {
                Some(MessageContent::Text(text)) => {
                    text.push_str("\n\n");
                    text.push_str(instruction);
                }
                // Keep the images of a user message; the instruction is one more part.
                Some(MessageContent::Parts(parts)) => parts.push(ContentPart::text(instruction)),
                None => last.content = Some(MessageContent::Text(instruction.to_owned())),
            },
            _ => chat.push(ChatMessage::user(instruction)),
        }
        let mut request = self.build_request(chat, ToolChoice::None, true);
        request.max_tokens = Some(max_tokens);
        request
    }

    fn on_overflow(&mut self, n_prompt_tokens: Option<u32>, n_ctx: Option<u32>, sent: u32) {
        if let Some(server_ctx) = n_ctx.filter(|n| *n > 0 && *n < self.budget.n_ctx) {
            self.budget = ContextBudget::new(server_ctx, self.budget.fixed_overhead);
            self.emit(TurnEvent::Budget {
                budget: self.budget,
            });
        }
        let factor = match n_prompt_tokens {
            Some(actual) if sent > 0 && actual > sent => f64::from(actual) / f64::from(sent),
            _ => 1.25,
        };
        self.overflow_scale = (self.overflow_scale * factor.max(1.1)).min(8.0);
    }

    // ----- model calls ---------------------------------------------------------------------

    /// One model call with its recovery: a retry with thinking disabled after an empty reply,
    /// a server parse error or a reply that only thought; a forced compaction and one retry
    /// after a context overflow; [0.0.7] one retry with a note after a reply that wrote a
    /// tool result itself.
    async fn request(&mut self, choice: ToolChoice, wrap_up: bool) -> Result<Reply, TurnStatus> {
        let mut thinking_off = false;
        let mut retried = false;
        let mut overflow_retried = false;
        let mut made_up_retried = false;
        let mut tools_retried = false;
        loop {
            let prepared = self.prepare(choice, thinking_off).await;
            // A retry note is for the request just built, never a later one.
            self.retry_note = None;
            let (request, baseline, sent) = prepared?;
            // The wrap-up reply is shown only once its tool-call markup is stripped.
            match self.stream(&request, !wrap_up).await {
                Attempt::Cancelled { content, reasoning } => {
                    // A wrap-up reply is never shown or stored with its tool-call markup.
                    let content = if wrap_up {
                        strip_tool_markup(&content)
                    } else {
                        content
                    };
                    if !content.trim().is_empty() {
                        let mut message = HistoryMessage::assistant(content);
                        message.reasoning = non_empty(reasoning);
                        self.append(message);
                    }
                    return Err(TurnStatus::Stopped);
                }
                Attempt::Failed(ProviderError::ContextOverflow {
                    n_prompt_tokens,
                    n_ctx,
                }) if !overflow_retried => {
                    overflow_retried = true;
                    self.on_overflow(n_prompt_tokens, n_ctx, sent);
                    self.emit(TurnEvent::AppNote {
                        text: "The model server said the chat was too long. Making room and \
                               trying once more."
                            .to_owned(),
                    });
                }
                // Too long again after making room: the turn's own words, not the server's.
                Attempt::Failed(ProviderError::ContextOverflow { .. }) => {
                    return Err(failed(
                        "context_overflow",
                        chat_too_long(self.input.caps.local),
                    ));
                }
                Attempt::Failed(ProviderError::ServerParseError(detail)) => {
                    if !wrap_up {
                        self.mistakes += 1;
                    }
                    if retried {
                        return Err(failed("no_answer", NO_ANSWER_MESSAGE));
                    }
                    retried = true;
                    thinking_off = true;
                    self.emit(TurnEvent::AttemptDiscarded {
                        reason: format!("the server could not parse the model output: {detail}"),
                    });
                }
                // [0.0.7 P5] What a reply the company's safety filter stopped wrote so far
                // must not be used (Anthropic: discard it): it is neither shown nor stored.
                Attempt::Failed(err @ ProviderError::Refused { .. }) => {
                    self.emit(TurnEvent::AttemptDiscarded {
                        reason: "the company's safety filter stopped the reply".to_owned(),
                    });
                    return Err(provider_failure(&err));
                }
                // 0.4.0 A6: a remote endpoint that turns the request down because of its
                // tools gets it once more with the built-in tools only.
                Attempt::Failed(err) => {
                    if !tools_retried
                        && !self.input.caps.local
                        && err.rejects_tools()
                        && self.has_external_tools_to_drop()
                    {
                        tools_retried = true;
                        self.external_tools_rejected = true;
                        self.drop_external_tools();
                        self.emit(TurnEvent::AppNote {
                            text: TOOLS_REJECTED_NOTE.to_owned(),
                        });
                        // The tool schemas are part of the fixed overhead.
                        self.measure().await?;
                        continue;
                    }
                    return Err(provider_failure(&err));
                }
                Attempt::Done(reply) => {
                    if let Some(usage) = reply.usage {
                        self.observe(baseline, usage);
                    }
                    let no_content = reply.content.trim().is_empty() && reply.calls.is_empty();
                    // [0.0.7] A reply that wrote a tool result itself instead of calling the
                    // tool has made the result up: it is discarded and the step asked once
                    // more, with a note. It counts as a mistake, so it cannot go on and on;
                    // a second one is kept, and the user is told the result is made up.
                    let made_up = !no_content
                        && !wrap_up
                        && self.tools_on
                        && reply.calls.is_empty()
                        && writes_tool_result(&reply.content, &self.returned_results());
                    if made_up && !made_up_retried && self.mistakes < MAX_MISTAKES {
                        made_up_retried = true;
                        self.mistakes += 1;
                        self.retry_note = Some(WROTE_A_RESULT_NOTE);
                        self.emit(TurnEvent::AttemptDiscarded {
                            reason: "the model wrote a tool result itself instead of calling a \
                                     tool"
                                .to_owned(),
                        });
                        continue;
                    }
                    if made_up {
                        self.emit(TurnEvent::AppNote {
                            text: MADE_UP_RESULT_NOTE.to_owned(),
                        });
                    }
                    if !no_content {
                        return Ok(reply);
                    }
                    if retried {
                        return Err(failed("no_answer", NO_ANSWER_MESSAGE));
                    }
                    retried = true;
                    thinking_off = true;
                    let reason = if reply.finish == Some(FinishReason::Length) {
                        "the reply hit the output limit while thinking"
                    } else {
                        "the model returned an empty reply"
                    };
                    self.emit(TurnEvent::AttemptDiscarded {
                        reason: reason.to_owned(),
                    });
                }
            }
        }
    }

    /// Learns the endpoint's characters per token from its reported prompt size.
    fn observe(&mut self, baseline: u32, usage: Usage) {
        if self.exact_counting || usage.prompt_tokens == 0 {
            return;
        }
        let truncated = TokenCalibrator::looks_truncated(baseline, usage.prompt_tokens);
        if truncated && !self.truncation_noted {
            self.truncation_noted = true;
            self.emit(TurnEvent::AppNote {
                text: format!(
                    "The server reported a prompt of {}, but the app sent about {}. It may be \
                     leaving out older messages because its model remembers less than the app \
                     expects.",
                    tokens_with_words(usage.prompt_tokens),
                    tokens_with_words(self.calibrator.calibrate(baseline))
                ),
            });
        }
        self.calibrator
            .observe(baseline, usage.prompt_tokens, truncated);
    }

    /// Streams one response. With `visible`, deltas go to the sink.
    async fn stream(&mut self, request: &ChatRequest, visible: bool) -> Attempt {
        let token = self.cancel.child_token();
        let opened = tokio::select! {
            biased;
            () = self.cancel.cancelled() => return Attempt::Cancelled { content: String::new(), reasoning: String::new() },
            opened = self.deps.client.stream_chat(request, token.clone()) => opened,
        };
        self.usage.requests += 1;
        let mut stream = match opened {
            Ok(stream) => stream,
            Err(ProviderError::Cancelled) => {
                return Attempt::Cancelled {
                    content: String::new(),
                    reasoning: String::new(),
                };
            }
            Err(err) => return Attempt::Failed(err),
        };
        let mut reply = Reply::default();
        let mut accumulator = ToolCallAccumulator::new();
        let mut timings: Option<Timings> = None;
        loop {
            let item = tokio::select! {
                biased;
                () = self.cancel.cancelled() => None,
                item = stream.next() => Some(item),
            };
            let Some(item) = item else {
                return Attempt::Cancelled {
                    content: reply.content,
                    reasoning: reply.reasoning,
                };
            };
            match item {
                None | Some(Ok(StreamEvent::Done)) => break,
                Some(Ok(StreamEvent::Content(text))) => {
                    if visible {
                        self.emit(TurnEvent::ContentDelta { text: text.clone() });
                    }
                    reply.content.push_str(&text);
                }
                Some(Ok(StreamEvent::Reasoning(text))) => {
                    if visible {
                        self.emit(TurnEvent::ReasoningDelta { text: text.clone() });
                    }
                    reply.reasoning.push_str(&text);
                }
                Some(Ok(StreamEvent::Unfinished)) => reply.unfinished = true,
                Some(Ok(StreamEvent::Usage(usage))) => reply.usage = Some(usage),
                Some(Ok(StreamEvent::Timings(t))) => timings = Some(t),
                Some(Ok(event)) => accumulator.push(&event),
                Some(Err(ProviderError::Cancelled)) => {
                    return Attempt::Cancelled {
                        content: reply.content,
                        reasoning: reply.reasoning,
                    };
                }
                Some(Err(err)) => return Attempt::Failed(err),
            }
        }
        drop(stream);
        reply.finish = accumulator.finish_reason().cloned();
        reply.calls = accumulator.finish();
        if let Some(usage) = reply.usage {
            self.usage.prompt_tokens += u64::from(usage.prompt_tokens);
            self.usage.completion_tokens += u64::from(usage.completion_tokens);
            self.usage.cached_tokens += u64::from(usage.cached_tokens.unwrap_or(0));
            self.usage.last_prompt_tokens = Some(usage.prompt_tokens);
        }
        if timings.is_some() {
            self.usage.last_timings = timings;
        }
        if let Some(usage) = reply.usage {
            self.emit(TurnEvent::Usage { usage, timings });
        }
        Attempt::Done(reply)
    }

    // ----- responses -----------------------------------------------------------------------

    async fn handle_reply(&mut self, reply: Reply) -> Next {
        let Reply {
            content,
            reasoning,
            calls,
            finish,
            usage,
            unfinished,
        } = reply;
        if unfinished && calls.is_empty() {
            self.emit(TurnEvent::AppNote {
                text: "The server closed the connection without saying the reply was finished, \
                       so it may be cut short."
                    .to_owned(),
            });
        }
        let reasoning = non_empty(reasoning);
        let output_tokens = usage
            .map(|u| u.completion_tokens)
            .filter(|n| *n > 0)
            .unwrap_or(self.last_max_tokens);
        if !calls.is_empty() {
            let mut seen_in_batch: HashSet<String> = HashSet::new();
            let pending: Vec<Pending> = calls
                .into_iter()
                .map(|call| self.check_native(call, &mut seen_in_batch))
                .collect();
            return self
                .run_calls(content, reasoning, pending, output_tokens)
                .await;
        }
        let at_limit = finish == Some(FinishReason::Length);
        if self.tools_on {
            // A call the output limit or a closed connection cut must not run with the part
            // of its arguments that arrived.
            let cut = if at_limit {
                cut_off_call(&content).map(|cut| (cut, Verdict::CutOff))
            } else if unfinished {
                unfinished_call(&content).map(|cut| {
                    let error = "The server closed the connection before this call was \
                                 finished, so it was not run. Make the call again."
                        .to_owned();
                    (cut, Verdict::Invalid(error))
                })
            } else {
                None
            };
            if let Some((cut, verdict)) = cut {
                // The whole calls written before it run first, as native ones do.
                let mut text = cut.text_before;
                let earlier = self.recover(&cut.calls_before).calls;
                if earlier.is_empty() && !cut.calls_before.is_empty() {
                    // Not calls to run (they quote text in the chat): they stay text.
                    text = format!("{text}\n{}", cut.calls_before).trim().to_owned();
                }
                let mut pending: Vec<Pending> = earlier
                    .into_iter()
                    .map(|recovered| self.check_recovered(recovered))
                    .collect();
                pending.push(Pending {
                    record: CallRecord {
                        id: new_call_id(),
                        name: cut.name.unwrap_or_else(|| UNKNOWN_TOOL_NAME.to_owned()),
                        arguments: Map::new(),
                        recovered: true,
                    },
                    verdict,
                });
                return self
                    .run_calls(text, reasoning, pending, output_tokens)
                    .await;
            }
            let recovery = self.recover(&content);
            if !recovery.calls.is_empty() {
                let pending: Vec<Pending> = recovery
                    .calls
                    .into_iter()
                    .map(|recovered| self.check_recovered(recovered))
                    .collect();
                return self
                    .run_calls(recovery.text, reasoning, pending, output_tokens)
                    .await;
            }
        }
        if at_limit {
            self.emit(TurnEvent::AppNote {
                text: super::REPLY_AT_LIMIT_NOTE.to_owned(),
            });
        }
        let mut message = HistoryMessage::assistant(content);
        message.reasoning = reasoning;
        self.append(message);
        Next::End(TurnStatus::Completed)
    }

    /// The fallback parser over the content (never the reasoning), with the untrusted texts
    /// still in context.
    fn recover(&self, content: &str) -> crate::parse::Recovery {
        let tools = self.deps.tools;
        let validate = move |name: &str, args: &Value| tools.validate(name, args);
        let mut context = RecoveryContext::new(&validate);
        for message in self.earlier[self.earlier_skip..]
            .iter()
            .chain(self.turn.iter())
        {
            for part in &message.parts {
                match part {
                    Part::Text(text) if message.role == Role::User => context.add_text(text),
                    Part::Attachment { text, .. } => context.add_text(text),
                    Part::ToolResult(result) => context.add_text(&result.text),
                    _ => {}
                }
            }
        }
        recover_tool_calls(content, &self.tools, &context)
    }

    fn tool(&self, name: &str) -> Option<&ToolInfo> {
        self.tools.iter().find(|tool| tool.name == name)
    }

    /// [0.0.7] The text of every tool result the app returned in this turn: a result block the
    /// model writes that only quotes one of them is not a made-up result.
    fn returned_results(&self) -> Vec<&str> {
        self.turn
            .iter()
            .flat_map(|message| message.tool_results().map(|result| result.text.as_str()))
            .collect()
    }

    /// Checks a native call: known tool, readable arguments, repair, validation.
    fn check_native(
        &self,
        call: AccumulatedToolCall,
        seen_in_batch: &mut HashSet<String>,
    ) -> Pending {
        let raw = match &call.status {
            ArgumentsStatus::Truncated => RawArgs::CutOff,
            ArgumentsStatus::Object | ArgumentsStatus::NotObject { .. } => {
                match serde_json::from_str::<Value>(&call.call.function.arguments) {
                    Ok(value) => RawArgs::Value(value),
                    Err(err) => RawArgs::Unreadable(format!(
                        "The arguments are not valid JSON ({err}). Send a JSON object that \
                         matches the tool's schema."
                    )),
                }
            }
        };
        // Ids must be unique within the chat and within the same reply batch.
        let id = resolve_call_id(
            call.call.id,
            self.earlier
                .iter()
                .chain(self.turn.iter())
                .flat_map(HistoryMessage::tool_calls)
                .map(|existing| existing.id.as_str()),
            seen_in_batch,
        );
        self.check(id, call.call.function.name, raw, false)
    }

    fn check_recovered(&self, recovered: Recovered) -> Pending {
        match recovered {
            Recovered::Valid { name, arguments } => self.check(
                new_call_id(),
                name,
                RawArgs::Value(Value::Object(arguments)),
                true,
            ),
            Recovered::Failed {
                name,
                arguments,
                error,
            } => {
                let mut pending = self.check(new_call_id(), name, RawArgs::Failed(error), true);
                pending.record.arguments = arguments;
                pending
            }
        }
    }

    fn check(&self, id: String, name: String, raw: RawArgs, recovered: bool) -> Pending {
        let stored_name = if name.trim().is_empty() {
            UNKNOWN_TOOL_NAME.to_owned()
        } else {
            name.clone()
        };
        let mut record = CallRecord {
            id,
            name: stored_name.clone(),
            arguments: Map::new(),
            recovered,
        };
        let verdict = match raw {
            RawArgs::CutOff => Verdict::CutOff,
            RawArgs::Failed(error) => Verdict::Invalid(error),
            RawArgs::Unreadable(error) => match self.tool(&name) {
                Some(_) => Verdict::Invalid(error),
                None => Verdict::Invalid(self.no_such_tool(&stored_name)),
            },
            RawArgs::Value(value) => match self.tool(&name) {
                None => {
                    record.arguments = value.as_object().cloned().unwrap_or_default();
                    Verdict::Invalid(self.no_such_tool(&stored_name))
                }
                Some(tool) => match repair_arguments(value, &tool.input_schema) {
                    Value::Object(arguments) => {
                        let value = Value::Object(arguments.clone());
                        record.arguments = arguments;
                        match self.deps.tools.validate(&name, &value) {
                            Ok(()) => Verdict::Ready,
                            Err(errors) => Verdict::Invalid(format!(
                                "Invalid arguments for {name}: {}. The tool was not run; fix the \
                                 arguments and call it again.",
                                errors.join("; ")
                            )),
                        }
                    }
                    other => Verdict::Invalid(format!(
                        "The arguments of {name} are a JSON {}, not an object. Send a JSON object \
                         that matches the tool's schema.",
                        json_kind(&other)
                    )),
                },
            },
        };
        Pending { record, verdict }
    }

    fn no_such_tool(&self, name: &str) -> String {
        // [0.0.7] A tool that is on in the chat but not in this turn's list: the tool list in
        // the system message names it, so the model is told how to run it, or that it cannot
        // this turn and why. A tool this host never runs is refused plainly.
        if let Some(refusal) = self.deps.tools.refusal(name) {
            return refusal;
        }
        let listed = self.tool_guide().is_some_and(|guide| guide.lists(name));
        if listed && name == RUN_SUBAGENT {
            return format!(
                "{name} is on in this chat, but it does not fit in this model's context this \
                 turn, and {CALL_TOOL} cannot run it, so it was not run. Do the task yourself \
                 with the tools in your list of callable tools, or answer with what you have."
            );
        }
        if listed && self.tool(CALL_TOOL).is_some() {
            return format!(
                "{name} is on in this chat but not in your list of callable tools this turn, so \
                 it was not run. Run it with {CALL_TOOL}, giving \"name\": \"{name}\" and its \
                 arguments in \"arguments\"."
            );
        }
        if listed {
            return format!(
                "{name} is on in this chat, but it does not fit in this model's context this \
                 turn, so it was not run. Use the tools in your list of callable tools, or \
                 answer with what you have."
            );
        }
        let names: Vec<&str> = self.tools.iter().map(|tool| tool.name.as_str()).collect();
        format!("No such tool: {name}; available: {}.", names.join(", "))
    }

    /// Runs the calls of one response in order.
    async fn run_calls(
        &mut self,
        text: String,
        reasoning: Option<String>,
        pending: Vec<Pending>,
        output_tokens: u32,
    ) -> Next {
        let records: Vec<CallRecord> = pending.iter().map(|p| p.record.clone()).collect();
        let mut message = HistoryMessage::assistant_calls(text, records);
        message.reasoning = reasoning;
        self.append(message);

        let at_cap = self.step >= self.input.step_cap.max(1);
        let mut next = if at_cap {
            Next::WrapUp(TurnStatus::StepCapReached)
        } else {
            Next::Continue
        };
        let mut skip_reason: Option<String> = at_cap.then(|| {
            format!(
                "Not run: this turn reached its limit of {} model calls.",
                self.input.step_cap
            )
        });
        if skip_reason.is_none() && self.mistakes >= MAX_MISTAKES {
            skip_reason = Some("Not run: the turn is ending after too many mistakes.".to_owned());
            next = Next::WrapUp(TurnStatus::MistakeBudget);
        }
        for Pending { record, verdict } in pending {
            self.emit(TurnEvent::ToolCallStarted {
                call: record.clone(),
            });
            let started = Instant::now();
            let processed = if let Some(reason) = &skip_reason {
                Processed::synthetic(
                    &record,
                    CallStatus::NotRun,
                    vec![reason.clone()],
                    Flow::Continue,
                )
            } else if self.cancel.is_cancelled() {
                Processed::synthetic(&record, CallStatus::Cancelled, Vec::new(), Flow::Stopped)
            } else {
                self.process(&record, verdict, output_tokens).await
            };
            let Processed {
                result,
                decision,
                action,
                full_text,
                ui,
                flow,
            } = processed;
            self.emit(TurnEvent::ToolCallFinished {
                result: result.clone(),
                decision,
                action,
                full_text,
                ui,
                duration_ms: u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX),
            });
            self.append(HistoryMessage::tool_result(result));
            match flow {
                Flow::Continue => {}
                Flow::StopRest(reason) => {
                    skip_reason = Some(reason);
                }
                Flow::Stopped => {
                    skip_reason = Some("Not run: the turn was stopped.".to_owned());
                    next = Next::End(TurnStatus::Stopped);
                }
                Flow::MistakeBudget => {
                    skip_reason = Some(
                        "Not run: the turn is ending after too many invalid calls.".to_owned(),
                    );
                    next = Next::WrapUp(TurnStatus::MistakeBudget);
                }
                Flow::LoopDetected => {
                    skip_reason = Some(
                        "Not run: the turn is ending because the same call was repeated."
                            .to_owned(),
                    );
                    next = Next::WrapUp(TurnStatus::LoopDetected);
                }
                Flow::OutputLimit(message) => {
                    skip_reason = Some("Not run: the turn ended at the output limit.".to_owned());
                    next = Next::End(failed("output_limit", message));
                }
            }
        }
        next
    }

    /// Counts a mistake against `tool`; true when the budget is spent.
    fn mistake(&mut self, tool: &str) -> bool {
        self.mistakes += 1;
        let by_tool = self.mistakes_by_tool.entry(tool.to_owned()).or_insert(0);
        *by_tool += 1;
        *by_tool >= MAX_INVALID_CALLS_PER_TOOL || self.mistakes >= MAX_MISTAKES
    }

    fn mistake_flow(
        &mut self,
        tool: &str,
        mut notes: Vec<String>,
        record: &CallRecord,
    ) -> Processed {
        let spent = self.mistake(tool);
        if spent {
            notes.push("Too many invalid calls in a row; the turn is ending.".to_owned());
        }
        Processed::synthetic(
            record,
            CallStatus::Error,
            notes,
            if spent {
                Flow::MistakeBudget
            } else {
                Flow::Continue
            },
        )
    }

    async fn process(
        &mut self,
        record: &CallRecord,
        verdict: Verdict,
        output_tokens: u32,
    ) -> Processed {
        let name = record.name.clone();
        match verdict {
            Verdict::Invalid(error) => return self.mistake_flow(&name, vec![error], record),
            Verdict::CutOff => {
                let count = self.cut_offs.entry(name.clone()).or_insert(0);
                *count += 1;
                if *count >= 2 {
                    let message = format!(
                        "The model's reply hit the output limit ({}) twice while writing a call \
                         to {name}, so the turn ended. Ask for smaller steps, or let the model \
                         remember more.",
                        tokens_with_words(output_tokens)
                    );
                    return Processed::synthetic(
                        record,
                        CallStatus::Error,
                        vec![format!(
                            "Your call was cut off again after {} tokens and was not run.",
                            group_digits(u64::from(output_tokens))
                        )],
                        Flow::OutputLimit(message),
                    );
                }
                let note = format!(
                    "Your call was cut off after {} tokens, so it was not run. Write the file in \
                     smaller pieces or use edit_file.",
                    group_digits(u64::from(output_tokens))
                );
                return self.mistake_flow(&name, vec![note], record);
            }
            Verdict::Ready => {}
        }
        let args = record.arguments.clone();
        let key = (name.clone(), Value::Object(args.clone()));

        // Loop detection, at the user's repeat limit (0.0.7), held to its range whatever was
        // stored. A call the user denied counts too, so a model that keeps making it cannot go on
        // to the step cap.
        let stop_at = repeat_limit(self.input.repeat_limit);
        if self.last_call.as_ref() == Some(&key) {
            self.repeats += 1;
        } else {
            self.last_call = Some(key.clone());
            self.repeats = 1;
        }
        if self.repeats >= stop_at {
            return Processed::synthetic(
                record,
                CallStatus::NotRun,
                vec![format!(
                    "Not run: this is the same call with the same arguments {} times in a row, so \
                     the turn is ending.",
                    self.repeats
                )],
                Flow::LoopDetected,
            );
        }
        let loop_note = repeat_warning_at(stop_at)
            .filter(|warn_at| self.repeats >= *warn_at)
            .map(|_| {
                format!(
                    "You have made this same call with the same arguments {} times in a row; \
                     {stop_at} times ends the turn. Do something different, or answer with what \
                     you have.",
                    self.repeats
                )
            });

        // A call identical to one the user denied earlier in the turn.
        if let Some((_, _, note)) = self
            .denied
            .iter()
            .find(|(n, a, _)| *n == key.0 && *a == key.1)
        {
            let mut text =
                "You made this exact call earlier in this turn and the user denied it.".to_owned();
            if let Some(note) = note {
                text.push_str(&format!(" Their note: {note}"));
            }
            let mut notes = vec![text];
            notes.extend(loop_note);
            let mut processed =
                Processed::synthetic(record, CallStatus::Refused, notes, Flow::Continue);
            processed.decision = CallDecision::Refused {
                reason: "denied earlier in this turn".to_owned(),
            };
            processed.flow = Flow::StopRest("Not run: the call before it was refused.".to_owned());
            return processed;
        }

        // Describe.
        let described = tokio::select! {
            biased;
            () = self.cancel.cancelled() => {
                return Processed::synthetic(record, CallStatus::Cancelled, Vec::new(), Flow::Stopped);
            }
            described = self.deps.tools.describe(&name, &args) => described,
        };
        let mut action = match described {
            mcp_host::Described::Action(action) => action,
            mcp_host::Described::Invalid(message) => {
                let mut notes = vec![message];
                notes.extend(loop_note);
                return Processed::synthetic(record, CallStatus::Error, notes, Flow::Continue);
            }
        };
        // [0.6.5 E3.8b] No describer may grant itself internet access; only the user's
        // AllowInternetOnce answer on a NeedsInternet card can set Risk::InternetAllowed.
        if action.risk == policy::Risk::InternetAllowed {
            action.risk = policy::Risk::NeedsInternet;
        }

        // Policy.
        let decision = self
            .deps
            .policy
            .decide(&name, &action, record.recovered, self.untrusted);
        let decision = match decision {
            policy::Decision::Refused { reason } => {
                let mut processed = Processed::synthetic(
                    record,
                    CallStatus::Refused,
                    vec![format!("The tool is not available: {reason}")],
                    Flow::Continue,
                );
                processed.decision = CallDecision::Refused { reason };
                processed.action = Some(action);
                return processed;
            }
            policy::Decision::Denied { reason } => {
                let mut processed = Processed::synthetic(
                    record,
                    CallStatus::Refused,
                    vec![format!("Blocked without asking: {reason}")],
                    Flow::Continue,
                );
                processed.decision = CallDecision::Refused { reason };
                processed.action = Some(action);
                return processed;
            }
            policy::Decision::AllowedByGrant => CallDecision::AllowedByGrant,
            policy::Decision::AllowedByMode => CallDecision::AllowedByMode,
            policy::Decision::AllowedByFullAccess => CallDecision::AllowedByFullAccess,
            policy::Decision::AllowedBySchedule => CallDecision::AllowedBySchedule,
            policy::Decision::Ask { card, reason } => {
                let request = ApprovalRequest {
                    call_id: record.id.clone(),
                    tool: name.clone(),
                    action: action.clone(),
                    card,
                    reason,
                };
                self.emit(TurnEvent::ApprovalPending {
                    request: request.clone(),
                });
                let approval = tokio::select! {
                    biased;
                    () = self.cancel.cancelled() => None,
                    approval = self.deps.approver.ask(request) => Some(approval),
                };
                let approval = match approval.unwrap_or(Approval::Cancelled) {
                    // A once-only card (always-ask risk, a recovered call) has no "for this
                    // chat" button: such an answer can only be a bug or a forged reply, and
                    // it must never be recorded as a grant.
                    Approval::AllowForChat if card == policy::CardKind::OnceOnly => {
                        Approval::AllowOnce
                    }
                    // [0.6.5 E3.8b] AllowInternetOnce is only valid on a NeedsInternet card.
                    Approval::AllowInternetOnce if reason != policy::AskReason::NeedsInternet => {
                        Approval::AllowOnce
                    }
                    other => other,
                };
                self.emit(TurnEvent::ApprovalResolved {
                    call_id: record.id.clone(),
                    approval: approval.clone(),
                });
                match approval {
                    Approval::AllowOnce => CallDecision::AllowedOnce,
                    Approval::AllowInternetOnce => {
                        action.risk = policy::Risk::InternetAllowed;
                        CallDecision::AllowedOnce
                    }
                    Approval::AllowForChat => CallDecision::AllowedForChat,
                    Approval::Deny { note } => {
                        let note = note.filter(|n| !n.trim().is_empty());
                        self.denied.push((key.0, key.1, note.clone()));
                        let mut processed = Processed::synthetic(
                            record,
                            CallStatus::Denied { note: note.clone() },
                            Vec::new(),
                            Flow::StopRest("Not run: the call before it was denied.".to_owned()),
                        );
                        processed.decision = CallDecision::Denied { note };
                        processed.action = Some(action);
                        return processed;
                    }
                    Approval::Cancelled => {
                        let flow = if self.cancel.is_cancelled() {
                            Flow::Stopped
                        } else {
                            Flow::StopRest("Not run: the call before it was cancelled.".to_owned())
                        };
                        let mut processed =
                            Processed::synthetic(record, CallStatus::Cancelled, Vec::new(), flow);
                        processed.action = Some(action);
                        return processed;
                    }
                }
            }
        };

        // Run.
        if self.cancel.is_cancelled() {
            let mut processed =
                Processed::synthetic(record, CallStatus::Cancelled, Vec::new(), Flow::Stopped);
            processed.action = Some(action);
            return processed;
        }
        let (output, cancelled) = {
            let token = self.cancel.child_token();
            let mut execution =
                std::pin::pin!(self.deps.tools.execute(&name, &args, &action, token));
            tokio::select! {
                biased;
                output = &mut execution => (Some(output), false),
                () = self.cancel.cancelled() => {
                    // The tool got the cancellation through its token; give it a moment to
                    // return what it has, then stop waiting.
                    (tokio::time::timeout(CANCEL_GRACE, &mut execution).await.ok(), true)
                }
            }
        };
        // A tool that honours its token returns as the turn is cancelled: still a cancellation.
        let cancelled = cancelled || self.cancel.is_cancelled();
        self.untrusted = true;
        let cpt = self.chars_per_token();
        let cap = self.budget.result_cap;
        let mut result = ResultRecord::synthetic(
            record,
            if cancelled {
                CallStatus::Cancelled
            } else {
                CallStatus::Ok
            },
            Vec::new(),
        );
        result.source = source_of(&action);
        let mut full_text = None;
        let mut ui = None;
        if let Some(output) = output {
            let shaped = shape_output(
                &output,
                cap,
                cpt,
                counts_pictures(&action, self.input.caps.vision),
            );
            result.text = shaped.text;
            result.images = shaped.images;
            full_text = shaped.full_text;
            ui = output.ui;
            if !cancelled {
                if output.is_error {
                    result.status = CallStatus::Error;
                } else {
                    // A successful call resets the mistake budget.
                    self.mistakes = 0;
                    self.mistakes_by_tool.clear();
                }
            }
        }
        result.notes.extend(loop_note);
        Processed {
            result,
            decision: if cancelled {
                CallDecision::Cancelled
            } else {
                decision
            },
            action: Some(action),
            full_text,
            ui,
            flow: if cancelled {
                Flow::Stopped
            } else {
                Flow::Continue
            },
        }
    }

    /// The wrap-up after an early stop: tools stay offered but `tool_choice` is `none`, and
    /// the model is asked to say what it did and what is left.
    async fn wrap_up(&mut self, status: TurnStatus) -> TurnStatus {
        if self.cancel.is_cancelled() {
            return TurnStatus::Stopped;
        }
        let why = match status {
            TurnStatus::StepCapReached => format!(
                "This turn reached its limit of {} model calls.",
                self.input.step_cap
            ),
            TurnStatus::MistakeBudget => {
                "This turn is ending because of too many invalid tool calls.".to_owned()
            }
            TurnStatus::LoopDetected => {
                "This turn is ending because the same tool call was repeated.".to_owned()
            }
            _ => "This turn is ending.".to_owned(),
        };
        self.wrap_note = Some(format!(
            "{why} Do not call any more tools. Tell the user what you did, what is left to do, \
             and anything they should check."
        ));
        let reply = self.request(ToolChoice::None, true).await;
        self.wrap_note = None;
        match reply {
            Ok(reply) => {
                let text = strip_tool_markup(&reply.content);
                if !reply.reasoning.trim().is_empty() {
                    self.emit(TurnEvent::ReasoningDelta {
                        text: reply.reasoning.clone(),
                    });
                }
                if !text.is_empty() {
                    self.emit(TurnEvent::ContentDelta { text: text.clone() });
                    if reply.finish == Some(FinishReason::Length) {
                        self.emit(TurnEvent::AppNote {
                            text: super::REPLY_AT_LIMIT_NOTE.to_owned(),
                        });
                    }
                }
                let mut message = HistoryMessage::assistant(if text.is_empty() {
                    STOPPED_TEXT.to_owned()
                } else {
                    text
                });
                message.reasoning = non_empty(reply.reasoning);
                self.append(message);
                status
            }
            Err(TurnStatus::Stopped) => TurnStatus::Stopped,
            // The wrap-up failing does not hide why the turn stopped.
            Err(_) => status,
        }
    }
}

fn failed(code: &str, message: impl Into<String>) -> TurnStatus {
    TurnStatus::Failed {
        code: code.to_owned(),
        message: message.into(),
    }
}

fn provider_failure(err: &ProviderError) -> TurnStatus {
    let code = match err {
        ProviderError::Http { .. } => "http",
        ProviderError::PlainHttp { code, .. } => code.as_deref().unwrap_or("http"),
        ProviderError::ContextOverflow { .. } => "context_overflow",
        ProviderError::Unauthorized => "unauthorized",
        ProviderError::ServerParseError(_) => "model_output_unparseable",
        ProviderError::Network(_) => "network",
        ProviderError::Decode(_) => "decode",
        ProviderError::Cancelled => "cancelled",
        ProviderError::InvalidRequest(_) => "invalid_request",
        ProviderError::Refused { .. } => "refused",
    };
    failed(code, err.user_message())
}

/// What the model gets of one tool output, held to the per-result cap.
#[derive(Debug, Default)]
struct Shaped {
    /// The text blocks joined, cut to what the cap leaves, with the note for pictures left
    /// out at its end.
    text: String,
    /// The tool's whole text, when the model sees a shortened one (the card shows it).
    full_text: Option<String>,
    /// The pictures that stay, as `(mime, base64)` pairs.
    images: Vec<(String, String)>,
}

/// Whether the call was to a tool of a connected MCP server (its action has an external scope,
/// also when the model reached it through `call_tool`), not to one of the app's own tools.
fn is_external(action: &policy::Action) -> bool {
    matches!(
        action.scope,
        policy::Scope::ExternalExact { .. } | policy::Scope::ExternalAny { .. }
    )
}

/// [0.5.0 E10.5] Whether the pictures of a tool's output count against the per-result cap:
/// when the call was to a connected server's tool (the app's own tools size their results
/// themselves), and the model is sent the pictures as pictures. A model without vision gets
/// a short line of text for each instead (`prompt::image_part`, about 70 tokens), which the cap
/// does not count; counting the pictures for it would cut its text and drop pictures for
/// nothing.
fn counts_pictures(action: &policy::Action, vision: bool) -> bool {
    vision && is_external(action)
}

/// Holds one tool output to the per-result cap of `cap` tokens.
///
/// [0.5.0 E10.5] With `count_pictures` ([`counts_pictures`]: a connected server's tool, which
/// cannot know the cap and may send any number of pictures, up to the 1 MiB it is allowed, and
/// a model that is sent them as pictures) each picture counts as
/// [`crate::context::IMAGE_TOKENS_ESTIMATE`] tokens of the cap. They are counted in order,
/// after the first tokens of the text ([`picture_room`]); the ones that do not fit are left
/// out, and one line at the end of the text says so. The text is cut to what the pictures and
/// the note leave. The note goes after the cut text, and after the card's whole copy of it.
/// The app's own tools size their text to the cap themselves and send their one or two
/// pictures whole, and a model that cannot see pictures is sent a line of text for each, so
/// for both the text is cut as it always was and every picture stays.
fn shape_output(
    output: &mcp_host::ToolOutput,
    cap: u32,
    chars_per_token: f64,
    count_pictures: bool,
) -> Shaped {
    let mut text = String::new();
    let mut images = Vec::new();
    for block in &output.content {
        match block {
            mcp_host::Content::Text { text: block } => {
                if !text.is_empty() {
                    text.push('\n');
                }
                text.push_str(block);
            }
            mcp_host::Content::Image { mime, data_base64 } => {
                images.push((mime.clone(), data_base64.clone()));
            }
        }
    }
    let mut text_tokens = cap;
    let mut note = None;
    if count_pictures {
        let text_tokens_in_all = tokens_for_chars(text.chars().count(), chars_per_token);
        let room = picture_room(cap, text_tokens_in_all, images.len());
        images.truncate(room.kept);
        text_tokens = room.text_tokens;
        if room.left_out > 0 {
            let line = pictures_left_out_note(room.left_out, cap);
            // The note takes its share of the cap too (and its line break), so that all of the
            // result, text, note and pictures, stays within it.
            let note_tokens = tokens_for_chars(line.chars().count() + 1, chars_per_token);
            text_tokens = text_tokens.saturating_sub(note_tokens);
            note = Some(line);
        }
    }
    // The per-result cap holds for every tool; one that shortened its own output keeps its
    // full copy for the card.
    let mut full_text = output.full_text.clone();
    if let Some(cut) = truncate_head_tail(&text, text_tokens, chars_per_token) {
        let original = std::mem::replace(&mut text, cut.text);
        full_text.get_or_insert(original);
    }
    // After the cut, so that the cut cannot take it. The card shows the whole copy when there
    // is one, so the note goes after that too.
    if let Some(note) = note {
        for shown in std::iter::once(&mut text).chain(full_text.as_mut()) {
            if !shown.is_empty() {
                shown.push('\n');
            }
            shown.push_str(&note);
        }
    }
    Shaped {
        text,
        full_text,
        images,
    }
}

/// Switches thinking off for one request, in the form the server understands
/// (ARCHITECTURE.md 8.3, step 3).
fn disable_thinking(request: &mut ChatRequest, kind: ProviderKind) {
    match kind {
        ProviderKind::LlamaServer => {
            request.set_chat_template_kwarg("enable_thinking", Value::Bool(false));
        }
        ProviderKind::Ollama => {
            request.set_extra("reasoning_effort", Value::String("none".to_owned()));
        }
        // [0.0.7 P5] Claude: `request.thinking` (set by `build_request`) becomes the Messages
        // API's `thinking` parameter. Elsewhere a plain retry.
        ProviderKind::Anthropic
        | ProviderKind::LmStudio
        | ProviderKind::Vllm
        | ProviderKind::Generic
        | ProviderKind::OpenAi
        | ProviderKind::OpenRouter
        | ProviderKind::Abliteration => {}
    }
}

fn scale(count: u32, factor: f64) -> u32 {
    if factor <= 1.0 {
        return count;
    }
    let scaled = (f64::from(count) * factor).ceil();
    if scaled >= f64::from(u32::MAX) {
        u32::MAX
    } else {
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let scaled = scaled as u32;
        scaled
    }
}

fn non_empty(text: String) -> Option<String> {
    (!text.trim().is_empty()).then_some(text)
}

fn new_call_id() -> String {
    format!("call_{}", uuid::Uuid::new_v4().simple())
}

fn has_results(messages: &[HistoryMessage]) -> bool {
    messages.iter().any(|m| m.tool_results().next().is_some())
}

fn resolve_call_id<'a>(
    candidate: String,
    existing: impl IntoIterator<Item = &'a str>,
    seen_in_batch: &mut HashSet<String>,
) -> String {
    let taken =
        seen_in_batch.contains(&candidate) || existing.into_iter().any(|id| id == candidate);
    let id = if taken || candidate.is_empty() {
        new_call_id()
    } else {
        candidate
    };
    seen_in_batch.insert(id.clone());
    id
}

/// The ids of the stored messages the turn's summary stands for.
fn covered_ids(input: &TurnInput) -> HashSet<i64> {
    input
        .summary
        .as_ref()
        .map(|summary| summary.covered_ids.iter().copied().collect())
        .unwrap_or_default()
}

/// Splits the chat as stored (before normalising) into the messages a summary stands for
/// and the rest. It stands for the messages whose ids it lists and for the results of every
/// call it covers: the app lists every stored message up to the summary's last one, results
/// included, but the loop's own summaries list none (a result has no id of its own once
/// normalised). A result left behind would sit at the front of the earlier messages, never
/// sent but counted by every later summary plan, and could stop all of them. Nothing from
/// the last user message on (this turn) is covered.
fn split_covered(
    history: Vec<HistoryMessage>,
    covered: &HashSet<i64>,
) -> (Vec<HistoryMessage>, Vec<HistoryMessage>) {
    if covered.is_empty() {
        return (Vec::new(), history);
    }
    let turn_start = history
        .iter()
        .rposition(|message| message.role == Role::User)
        .unwrap_or(history.len());
    let mut summarised = Vec::new();
    let mut kept = Vec::new();
    // The last user or assistant message was a covered assistant message with calls, so the
    // tool messages after it answer covered calls.
    let mut after_covered_calls = false;
    for (index, message) in history.into_iter().enumerate() {
        let listed = message.id.is_some_and(|id| covered.contains(&id));
        let is_covered = match message.role {
            Role::Tool => listed || after_covered_calls,
            Role::System => listed,
            Role::User | Role::Assistant => {
                after_covered_calls = listed && message.has_tool_calls();
                listed
            }
        };
        if is_covered && index < turn_start {
            summarised.push(message);
        } else {
            kept.push(message);
        }
    }
    (summarised, kept)
}

fn json_kind(value: &Value) -> &'static str {
    match value {
        Value::Null => "null",
        Value::Bool(_) => "boolean",
        Value::Number(_) => "number",
        Value::String(_) => "string",
        Value::Array(_) => "array",
        Value::Object(_) => "object",
    }
}

/// The path or URL a result came from, as the describer recorded it in the action's payload.
fn source_of(action: &policy::Action) -> Option<String> {
    ["source", "path", "url", "canonicalPath", "canonical_path"]
        .iter()
        .find_map(|key| action.payload.get(*key).and_then(Value::as_str))
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cloud::ParamFixes;
    use crate::context::IMAGE_TOKENS_ESTIMATE;

    fn words(text: &str) -> mcp_host::Content {
        mcp_host::Content::Text { text: text.into() }
    }

    fn picture(tag: &str) -> mcp_host::Content {
        mcp_host::Content::Image {
            mime: "image/png".into(),
            data_base64: format!("{tag}AAAA"),
        }
    }

    fn output(content: Vec<mcp_host::Content>) -> mcp_host::ToolOutput {
        mcp_host::ToolOutput {
            content,
            ..Default::default()
        }
    }

    fn kept(shaped: &Shaped) -> Vec<&str> {
        shaped
            .images
            .iter()
            .map(|(_, data)| data.as_str())
            .collect()
    }

    fn action(scope: policy::Scope) -> policy::Action {
        policy::Action {
            server: "server".into(),
            tool: "tool".into(),
            summary: String::new(),
            preview: String::new(),
            scope,
            risk: policy::Risk::Normal,
            read_only: false,
            outbound: false,
            keep_asking: None,
            network: false,
            hard_limit: None,
            payload: Value::Null,
        }
    }

    /// [0.5.0 E10.5] A picture in the result of a connected server counts as
    /// `IMAGE_TOKENS_ESTIMATE` tokens of the per-result cap. One that does not fit is left
    /// out, and a note stands in its place.
    #[test]
    fn an_mcp_picture_over_the_cap_is_left_out_with_a_note() {
        // An 8k window: the cap is 1,582 tokens, room for one picture.
        let cap = ContextBudget::new(8_192, 1_300).result_cap;
        let out = output(vec![words("Two charts."), picture("one"), picture("two")]);
        let shaped = shape_output(&out, cap, 3.0, true);
        assert_eq!(kept(&shaped), ["oneAAAA"]);
        assert_eq!(
            shaped.text,
            format!("Two charts.\n{}", pictures_left_out_note(1, cap))
        );
        assert!(
            shaped.text.contains("an image was left out"),
            "{}",
            shaped.text
        );
        // The text was not cut, so there is no other copy.
        assert_eq!(shaped.full_text, None);

        // With room for both and the line, nothing is left out and no note is written.
        let shaped = shape_output(&out, 2 * IMAGE_TOKENS_ESTIMATE + 4, 3.0, true);
        assert_eq!(kept(&shaped), ["oneAAAA", "twoAAAA"]);
        assert_eq!(shaped.text, "Two charts.");
        // The line counts too: without its four tokens the second picture does not fit, and
        // the line is not cut to make room for it.
        let shaped = shape_output(&out, 2 * IMAGE_TOKENS_ESTIMATE, 3.0, true);
        assert_eq!(kept(&shaped), ["oneAAAA"]);
        assert_eq!(
            shaped.text,
            format!(
                "Two charts.\n{}",
                pictures_left_out_note(1, 2 * IMAGE_TOKENS_ESTIMATE)
            )
        );

        // Three pictures in a 32k window's cap of 6,553 all fit.
        let cap = ContextBudget::new(32_768, 1_300).result_cap;
        let many = output(vec![picture("a"), picture("b"), picture("c")]);
        assert_eq!(shape_output(&many, cap, 3.0, true).images.len(), 3);
    }

    /// [0.5.0 E10.5] The pictures are counted first, so the text is cut to what they leave, and
    /// the note is written after the cut, so the cut cannot take it. The card still gets the
    /// whole text.
    #[test]
    fn the_text_is_cut_to_what_the_pictures_leave() {
        let cap = 1_582;
        let long: String = (0..400)
            .map(|i| format!("line {i} of a long text\n"))
            .collect();
        let out = output(vec![words(&long), picture("a"), picture("b")]);
        let shaped = shape_output(&out, cap, 3.0, true);
        let note = pictures_left_out_note(1, cap);
        assert_eq!(kept(&shaped), ["aAAAA"]);
        assert!(shaped.text.ends_with(&note), "{}", shaped.text);
        assert!(shaped.text.contains("characters (about"), "{}", shaped.text);
        // 558 tokens are left for the text, at 3 characters a token, and the note is extra.
        let text_only = shaped.text.trim_end_matches(note.as_str()).trim_end();
        assert!(
            text_only.chars().count() <= 558 * 3,
            "{}",
            text_only.chars().count()
        );
        // All of what the model gets, the text, the note and the kept picture, is within the cap.
        let estimate = tokens_for_chars(shaped.text.chars().count(), 3.0)
            + IMAGE_TOKENS_ESTIMATE * u32::try_from(shaped.images.len()).unwrap();
        assert!(estimate <= cap, "{estimate} tokens of {cap}");
        // What the model gets is cut harder than the cap alone would cut it.
        let without_picture = shape_output(&output(vec![words(&long)]), cap, 3.0, true);
        assert!(text_only.chars().count() < without_picture.text.chars().count());
        // The card gets the tool's whole text, and the same note after it: it shows that copy
        // when there is one, and the note must not be missing from it.
        assert_eq!(shaped.full_text, Some(format!("{long}\n{note}")));
        assert_eq!(without_picture.full_text.as_deref(), Some(long.as_str()));
    }

    /// [0.5.0 E10.5] What the model is sent, the text, the note and the kept pictures, stays
    /// within the cap for the window sizes people use, whatever the tool sent.
    #[test]
    fn a_result_with_pictures_stays_within_the_cap() {
        for window in [4_096, 8_192, 16_384, 32_768, 65_536, 131_072] {
            let cap = ContextBudget::new(window, 1_300).result_cap;
            for pictures in [0, 1, 2, 3, 7, 12, 100] {
                for text_chars in [0, 11, 400, 4_000, 60_000] {
                    let mut content = Vec::new();
                    if text_chars > 0 {
                        content.push(words(&"w".repeat(text_chars)));
                    }
                    content.extend((0..pictures).map(|i| picture(&i.to_string())));
                    let shaped = shape_output(&output(content), cap, 3.0, true);
                    let kept = u32::try_from(shaped.images.len()).unwrap();
                    let estimate = tokens_for_chars(shaped.text.chars().count(), 3.0)
                        + IMAGE_TOKENS_ESTIMATE * kept;
                    let at =
                        format!("window {window}, {pictures} pictures, {text_chars} characters");
                    assert!(estimate <= cap, "{at}: {estimate} tokens of {cap}");
                    // The pictures that stay are the first ones the tool sent.
                    for (n, (_, data)) in shaped.images.iter().enumerate() {
                        assert_eq!(data, &format!("{n}AAAA"), "{at}");
                    }
                    // A note exactly when some were left out.
                    let left_out = pictures - shaped.images.len();
                    assert_eq!(shaped.text.contains("left out"), left_out > 0, "{at}");
                }
            }
        }
    }

    /// [0.5.0 E10.5] A cap under one picture keeps none, and a result of pictures only is just
    /// the note.
    #[test]
    fn a_result_of_pictures_alone_can_be_only_the_note() {
        let out = output(vec![picture("a"), picture("b")]);
        let shaped = shape_output(&out, 900, 3.0, true);
        assert!(shaped.images.is_empty());
        assert_eq!(shaped.text, pictures_left_out_note(2, 900));
        assert!(shaped.text.starts_with("[2 images were left out"));
    }

    /// [0.5.0 E10.5] The app's own tools size their text to the cap themselves and send their
    /// pictures whole (one screenshot, two for a captured site): they are not counted.
    #[test]
    fn the_apps_own_tools_keep_their_pictures_and_their_text() {
        let long = "y".repeat(10_000);
        let out = output(vec![words(&long), picture("a"), picture("b"), picture("c")]);
        let shaped = shape_output(&out, 1_582, 3.0, false);
        assert_eq!(kept(&shaped), ["aAAAA", "bAAAA", "cAAAA"]);
        let before = truncate_head_tail(&long, 1_582, 3.0).unwrap();
        assert_eq!(shaped.text, before.text);
        assert!(!shaped.text.contains("left out"));
        assert_eq!(shaped.full_text.as_deref(), Some(long.as_str()));
    }

    /// [0.5.0 E10.5] Pictures count against the cap for a connected server's tool, and only
    /// when the model is sent them as pictures. A model without vision gets a short line of
    /// text for each instead (`prompt::image_part`), which the cap does not count: counting
    /// the pictures would cut its text and drop pictures for nothing.
    #[test]
    fn pictures_count_only_for_a_connected_tool_and_a_model_that_sees_them() {
        let connected = action(policy::Scope::ExternalAny {
            server: "s".into(),
            tool: "s__t".into(),
        });
        let own = action(policy::Scope::Screenshots);
        assert!(counts_pictures(&connected, true));
        assert!(!counts_pictures(&connected, false));
        // The app's own tools size their results themselves, whatever the model.
        assert!(!counts_pictures(&own, true));
        assert!(!counts_pictures(&own, false));
    }

    /// [0.5.0 E10.5] Only a connected server's tools are external; the app's own tools
    /// (screenshots, files, its data, skills, sites) are not.
    #[test]
    fn only_a_connected_servers_tools_are_external() {
        assert!(is_external(&action(policy::Scope::ExternalExact {
            server: "s".into(),
            tool: "s__t".into(),
            args: "{}".into(),
        })));
        assert!(is_external(&action(policy::Scope::ExternalAny {
            server: "s".into(),
            tool: "s__t".into(),
        })));
        for own in [
            policy::Scope::Screenshots,
            policy::Scope::AppData,
            policy::Scope::Skill,
            policy::Scope::FileRead {
                folder: "/p".into(),
            },
            policy::Scope::Site {
                origin: "https://example.com".into(),
            },
        ] {
            assert!(!is_external(&action(own)));
        }
    }

    /// [0.5.0 E10.5] The ids the loop makes for a call the model wrote as text, and for a
    /// server's missing or repeated ids: `call_` and 32 hexadecimal digits, 37 characters. The
    /// catalog's Mistral template has no rule for an id (see
    /// `parse::tests::mistral_tool_call_ids_match_the_template`), so any shape works there. A
    /// template that wants exactly 9 letters and digits, like Mistral Nemo 2407's, would refuse
    /// these; CHANGELOG.md says so under Known limits, and says it again if this shape changes.
    #[test]
    fn the_ids_the_loop_makes_are_call_and_32_hex_digits() {
        let (first, second) = (new_call_id(), new_call_id());
        assert_ne!(first, second);
        for id in [&first, &second] {
            assert_eq!(id.len(), 37, "{id}");
            let digits = id.strip_prefix("call_").expect("starts with call_");
            assert!(
                digits.chars().all(|c| matches!(c, '0'..='9' | 'a'..='f')),
                "{id}"
            );
        }
    }

    /// [0.5.0 E10.5] Ollama is told to think off with `reasoning_effort: "none"`. Ollama's
    /// documentation of its OpenAI-compatible API (docs.ollama.com/api/openai-compatibility,
    /// read in 2026-12) says `/v1/chat/completions` takes `reasoning_effort` and
    /// `reasoning.effort`; that for a model whose thinking is only on or off, `"none"` asks for
    /// off; that gpt-oss cannot turn thinking off, so `"none"` gives it `"low"`; and that a
    /// name a model does not list falls back to the model's default. It does not list `think`
    /// for this endpoint (that is the field of Ollama's own `/api/chat`), and
    /// `chat_template_kwargs` is llama-server's. Not tried on a running Ollama.
    #[test]
    fn ollama_thinking_off_is_reasoning_effort_none() {
        let sent = |kind: ProviderKind| {
            let mut request = ChatRequest::new("qwen3:8b", vec![ChatMessage::user("hi")]);
            disable_thinking(&mut request, kind);
            let mut body = request.to_body(true);
            if let Value::Object(map) = &mut body {
                crate::cloud::shape_chat_body(kind, map, &ParamFixes::default(), None);
            }
            body
        };
        let body = sent(ProviderKind::Ollama);
        assert_eq!(body["reasoning_effort"], Value::String("none".into()));
        for other in [
            "think",
            "enable_thinking",
            "chat_template_kwargs",
            "reasoning",
        ] {
            assert!(body.get(other).is_none(), "{other} in {body}");
        }
        // llama-server keeps its own way, and is not sent Ollama's.
        let body = sent(ProviderKind::LlamaServer);
        assert_eq!(
            body["chat_template_kwargs"]["enable_thinking"],
            Value::Bool(false)
        );
        assert!(body.get("reasoning_effort").is_none());
    }

    #[test]
    fn duplicate_call_ids_in_same_batch_are_deduplicated() {
        let mut seen = HashSet::new();
        let first = resolve_call_id("call_1".into(), ["old_1"], &mut seen);
        let second = resolve_call_id("call_1".into(), ["old_1"], &mut seen);
        let third = resolve_call_id("old_1".into(), ["old_1"], &mut seen);
        let empty = resolve_call_id(String::new(), [], &mut seen);
        assert_eq!(first, "call_1");
        assert_ne!(second, "call_1");
        assert_ne!(third, "old_1");
        assert!(!empty.is_empty());
        assert_eq!(seen.len(), 4);
    }
}
