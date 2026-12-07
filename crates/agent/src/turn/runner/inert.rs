//! The policy, approver and sink of a run that decides, asks and records nothing: the preview
//! and the whole-chat summary ([`super::carry_over`]).

use super::*;

pub(super) struct Inert;

impl super::super::PolicyGate for Inert {
    fn decide(&self, _: &str, _: &policy::Action, _: bool, _: bool) -> policy::Decision {
        policy::Decision::Refused {
            reason: "a preview runs nothing".into(),
        }
    }
}

#[async_trait::async_trait]
impl super::super::Approver for Inert {
    async fn ask(&self, _: ApprovalRequest) -> Approval {
        Approval::Cancelled
    }
}

impl super::super::TurnSink for Inert {
    fn event(&self, _: TurnEvent) {}
}
