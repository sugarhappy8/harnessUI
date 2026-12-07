//! A summary of a whole chat, for a new chat to start from ([`super::super::summarise_chat`]).
//!
//! It is the loop's own stage 2 ([`Turn::summarise`]): the same request, fit checks, folding of
//! an earlier summary and cut to the cap, run until every earlier message is covered. What
//! differs is only what is summarised: the loop keeps recent turns verbatim, this summarises
//! all of them. No tool runs and nothing is asked or recorded.

use super::inert::Inert;
use super::*;

/// See [`super::super::summarise_chat`].
pub(in crate::turn) async fn summarise_chat(
    client: &crate::client::OpenAiClient,
    tools: &dyn super::super::ToolHost,
    sanitizer: &crate::prompt::Sanitizer,
    mut input: TurnInput,
    cancel: CancellationToken,
) -> Result<String, TurnStatus> {
    // The summary request needs the system prompt and the old summary, not the pinned
    // instructions or tools: those are what can make a chat not fit, and they are not
    // written into a summary.
    input.caps.tools = false;
    input.pinned = Vec::new();
    input.skills_index = None;
    input.loaded_skills = Vec::new();
    input.tool_guide = None;
    input.preamble = None;
    // The turn's own message, so that every stored message is "earlier".
    input.history.push(HistoryMessage::user("-"));
    let deps = TurnDeps {
        client,
        tools,
        policy: &Inert,
        approver: &Inert,
        sink: &Inert,
        sanitizer,
    };
    let mut turn = Turn::new(deps, input, cancel);
    turn.summarise_all = true;
    turn.summarise_everything().await
}

impl Turn<'_> {
    async fn summarise_everything(&mut self) -> Result<String, TurnStatus> {
        if self.earlier.is_empty() {
            return Err(failed(
                "summary_failed",
                "There is nothing in this chat to summarise.",
            ));
        }
        self.measure().await?;
        for _ in 0..MAX_SUMMARY_ROUNDS {
            if self.cancel.is_cancelled() {
                return Err(TurnStatus::Stopped);
            }
            if !self.summarise().await? {
                break;
            }
            if self.earlier_skip >= self.earlier.len() {
                break;
            }
        }
        match &self.summary {
            Some(summary) if self.earlier_skip >= self.earlier.len() => Ok(summary.text.clone()),
            _ => Err(failed(
                "summary_failed",
                "The summary could not be written.",
            )),
        }
    }
}
