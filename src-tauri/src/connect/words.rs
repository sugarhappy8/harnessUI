//! Backend-emitted Connect sentences (CN1.7b, CN1.8a, CN1.8c, CN1.13).
//!
//! Kept in lockstep with `export const CONNECT` in `src/lib/words.ts` by unit test
//! [`tests::backend_connect_sentences_match_words_ts`].

/// Shown when the host's per-computer rate or concurrency limit returns HTTP 429 (`computer_busy`).
pub fn err_busy(name: &str) -> String {
    format!("{name} is busy with other requests right now. Try again in a moment.")
}

/// Shown when a remote load request arrives while the host is writing a reply or running a check.
pub fn err_busy_here(name: &str) -> String {
    format!("{name} is writing a reply. Try again when it's done.")
}

/// Tunnel 424: `computer_unreachable`.
pub fn err_unreachable(name: &str) -> String {
    format!("{name} can't be reached right now.")
}

/// Tunnel 424: `computer_not_sharing`.
pub fn err_not_sharing(name: &str) -> String {
    format!("{name} has sharing switched off. Switch it on there in Settings → My computers.")
}

/// Tunnel 424: `computer_not_allowed`.
pub fn err_not_allowed(name: &str) -> String {
    format!(
        "{name} isn't allowing this computer to use its models. Allow it there in Settings → My computers."
    )
}

/// Tunnel 424: `computer_removed`.
pub fn err_removed(name: &str) -> String {
    format!("{name} removed this computer. Pair again if you want to use it.")
}

/// Tunnel 424: `computer_newer`.
pub fn err_newer(name: &str) -> String {
    format!("{name} has a newer harnessUI. Update this computer to keep using it.")
}

/// Tunnel 424: `computer_older`.
pub fn err_older(name: &str) -> String {
    format!("{name} has an older harnessUI. Update harnessUI there to keep using it.")
}

/// Cut-off reply sentence when the host switched model during the open stream.
pub fn model_changed(name: &str) -> String {
    format!("{name} switched to another model mid-reply.")
}

/// Cut-off reply sentence when the host pressed *Stop* or switched sharing off mid-reply.
pub fn stopped_there(name: &str) -> String {
    format!("{name} stopped sharing mid-reply.")
}

/// Advice under `computer_unreachable` in the chat (names the real button: Regenerate).
pub const UNREACHABLE_NEXT: &str =
    "Wake it or open harnessUI there, then choose Regenerate. Or pick a model on this computer.";

/// Shown when a paired computer's tunnel key is missing from the OS keychain.
pub const TUNNEL_KEY_MISSING: &str = "This computer's key is missing from the keychain. Remove it in Settings → My computers, then pair again.";

/// Shown on the host when a paired computer asks it to load a model (OD-11d).
pub fn loaded_notice(guest: &str, model: &str) -> String {
    format!("{guest} loaded {model} on this computer.")
}

/// Shown on the host when sharing switches off after the idle auto-stop time.
pub const AUTO_STOPPED_NOTICE: &str =
    "Sharing switched off automatically after no paired computer used it.";

/// Model option label for a loaded model on a paired computer.
pub fn model_on_computer(model: &str, computer: &str) -> String {
    format!("{model} — on {computer}")
}

/// Short disabled reasons in the ModelPicker menu.
pub const UNREACHABLE_SHORT: &str = "Can't be reached";
pub const NOT_SHARING_SHORT: &str = "Sharing is off";
pub const NOT_ALLOWED_SHORT: &str = "Not allowed";
pub const REMOVED_SHORT: &str = "Removed on the other computer";
pub const NEWER_SHORT: &str = "Has a newer harnessUI";
pub const OLDER_SHORT: &str = "Has an older harnessUI";
pub const NO_MODEL_SHORT: &str = "No model loaded";
pub const CONNECTING_SHORT: &str = "Connecting…";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backend_connect_sentences_match_words_ts() {
        let src = include_str!("../../../src/lib/words/connect.ts");
        let start = src
            .find("export const CONNECT = {")
            .expect("CONNECT block in src/lib/words/connect.ts");
        let block = &src[start..];

        // Exact constant strings must appear verbatim in words.ts.
        for literal in [
            UNREACHABLE_NEXT,
            TUNNEL_KEY_MISSING,
            AUTO_STOPPED_NOTICE,
            UNREACHABLE_SHORT,
            NOT_SHARING_SHORT,
            NOT_ALLOWED_SHORT,
            REMOVED_SHORT,
            NEWER_SHORT,
            OLDER_SHORT,
            NO_MODEL_SHORT,
            CONNECTING_SHORT,
        ] {
            let quoted = format!("\"{literal}\"");
            assert!(
                block.contains(&quoted),
                "missing literal in src/lib/words.ts CONNECT: {quoted}"
            );
        }

        // Template-formatted functions must match their template strings in words.ts.
        for (rendered, ts_template) in [
            (
                err_busy("${name}"),
                "`${name} is busy with other requests right now. Try again in a moment.`",
            ),
            (
                err_busy_here("${name}"),
                "`${name} is writing a reply. Try again when it's done.`",
            ),
            (
                err_unreachable("${name}"),
                "`${name} can't be reached right now.`",
            ),
            (
                err_not_sharing("${name}"),
                "`${name} has sharing switched off. Switch it on there in Settings → My computers.`",
            ),
            (
                err_not_allowed("${name}"),
                "`${name} isn't allowing this computer to use its models. Allow it there in Settings → My computers.`",
            ),
            (
                err_removed("${name}"),
                "`${name} removed this computer. Pair again if you want to use it.`",
            ),
            (
                err_newer("${name}"),
                "`${name} has a newer harnessUI. Update this computer to keep using it.`",
            ),
            (
                err_older("${name}"),
                "`${name} has an older harnessUI. Update harnessUI there to keep using it.`",
            ),
            (
                model_changed("${name}"),
                "`${name} switched to another model mid-reply.`",
            ),
            (
                stopped_there("${name}"),
                "`${name} stopped sharing mid-reply.`",
            ),
            (
                loaded_notice("${guest}", "${model}"),
                "`${guest} loaded ${model} on this computer.`",
            ),
            (
                model_on_computer("${model}", "${computer}"),
                "`${model} — on ${computer}`",
            ),
        ] {
            let expected = format!("`{rendered}`");
            assert_eq!(expected, ts_template);
            assert!(
                block.contains(ts_template),
                "missing template in src/lib/words.ts CONNECT: {ts_template}"
            );
        }
    }
}
