import { describe, expect, it } from "vitest";
import { composerActions, filterActions } from "../composerActions";
import { REVERSE_WORKFLOWS } from "./reverseWorkflows";

describe("Reverse engineering (rea) composer workflows (0.6.7)", () => {
  it("hides reverse workflows when Reverse engineering tools are off", () => {
    const rows = composerActions({ skills: [], skillsOn: false, reverseOn: false });
    expect(rows.some((r) => r.action.kind === "reverseWorkflow")).toBe(false);
  });

  it("exposes all four structured rea workflows when Reverse engineering tools are on", () => {
    const rows = composerActions({ skills: [], skillsOn: false, reverseOn: true });
    const reRows = rows.filter((r) => r.action.kind === "reverseWorkflow");
    expect(reRows.map((r) => r.label)).toEqual(REVERSE_WORKFLOWS.map((w) => w.label));
    expect(reRows.every((r) => r.group === "Reverse engineering (rea)")).toBe(true);

    // Searchable via "/" query terms such as "triage", "electron", "hardening", "rea".
    expect(filterActions(rows, "triage").some((r) => r.id === "reverse:triage")).toBe(true);
    expect(filterActions(rows, "electron").some((r) => r.id === "reverse:desktop-app")).toBe(true);
    expect(filterActions(rows, "hardening").some((r) => r.id === "reverse:security-audit")).toBe(true);
    expect(filterActions(rows, "trace").some((r) => r.id === "reverse:trace-feature")).toBe(true);
  });
});
