import { describe, expect, it } from "vitest";
import { matchVoiceControlCommand } from "./voiceCommands";

describe("matchVoiceControlCommand", () => {
  it("matches exact stop commands across active phases only", () => {
    expect(matchVoiceControlCommand("Stop!", "acting")).toBe("stop");
    expect(matchVoiceControlCommand("  hands off. ", "thinking")).toBe("stop");
    expect(matchVoiceControlCommand("cancel", "guiding")).toBe("stop");
    expect(matchVoiceControlCommand("abort", "paused")).toBe("stop");
    expect(matchVoiceControlCommand("stop now", "confirming")).toBe("stop");
    expect(matchVoiceControlCommand("stop", "idle")).toBeNull();
    expect(matchVoiceControlCommand("stop", "done")).toBeNull();
  });

  it("matches phase-specific pause, resume, next, and skip commands", () => {
    expect(matchVoiceControlCommand("pause", "acting")).toBe("pause");
    expect(matchVoiceControlCommand("hold on", "thinking")).toBe("pause");
    expect(matchVoiceControlCommand("pause", "paused")).toBeNull();

    expect(matchVoiceControlCommand("resume", "paused")).toBe("resume");
    expect(matchVoiceControlCommand("go on", "paused")).toBe("resume");
    expect(matchVoiceControlCommand("resume", "acting")).toBeNull();

    expect(matchVoiceControlCommand("next step", "guiding")).toBe("next");
    expect(matchVoiceControlCommand("done!", "guiding")).toBe("next");
    expect(matchVoiceControlCommand("next", "acting")).toBeNull();

    expect(matchVoiceControlCommand("skip", "confirming")).toBe("skip");
    // Safety invariant: never auto-allow confirmations by voice.
    expect(matchVoiceControlCommand("allow", "confirming")).toBeNull();
    expect(matchVoiceControlCommand("allow once", "confirming")).toBeNull();
  });

  it("ignores longer natural-language steering instructions", () => {
    expect(matchVoiceControlCommand("stop clicking there and open settings", "acting")).toBeNull();
    expect(matchVoiceControlCommand("wait until the page loads then click save", "thinking")).toBeNull();
  });
});
