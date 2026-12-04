//! The preview harness's mock (`e2e/preview/mock/ipc.ts`) says the backend's own words for each
//! Voice error it answers with (Task WW1), so a picture taken in the harness shows the sentence a
//! person reads, not one the backend never sends. The contract test checks the codes; this checks
//! the words.

use models::hf::HfError;

use crate::error::AppError;
use crate::hub::hf_error;
use crate::voice::errors;

const MOCK: &str = include_str!("../../../e2e/preview/mock/ipc.ts");

/// The errors the mock answers Voice's commands with, as the backend makes them.
fn answered_by_the_mock() -> Vec<AppError> {
    vec![
        errors::no_model(),
        errors::cancelled(errors::why::BY_REQUEST),
        errors::engine_stopped_speaking(""),
        errors::for_read_aloud(errors::engine_stopped_speaking("")),
        errors::name_taken(),
        errors::clip_missing(),
        errors::reference_not_removed(""),
        crate::studio::errors::voice_model(),
        hf_error(HfError::NeedsToken),
        hf_error(HfError::NeedsTerms),
        hf_error(HfError::RateLimited(60)),
        hf_error(HfError::Network(String::new())),
    ]
}

#[test]
fn the_mock_says_the_backends_words_for_each_voice_error() {
    for e in answered_by_the_mock() {
        for words in [&e.message, &e.next_step] {
            // As a TypeScript string: the words in double quotes.
            let quoted = format!("{words:?}");
            assert!(
                MOCK.contains(&quoted),
                "e2e/preview/mock/ipc.ts never says {quoted} ({})",
                e.code
            );
        }
    }
}
