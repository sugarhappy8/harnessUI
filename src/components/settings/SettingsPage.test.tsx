import { afterEach, describe, expect, it } from "vitest";
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { SETTINGS_PLAIN_WORDS } from "../../lib/words";
import { SETTINGS_SECTIONS } from "./sections";
import { SettingsPage } from "./SettingsPage";

describe("SettingsPage (0.6.5 B16.2)", () => {
  afterEach(cleanup);

  it("puts the title and one sentence above the controls", () => {
    render(
      <SettingsPage section="general">
        <button type="button">First control</button>
      </SettingsPage>,
    );
    const heading = screen.getByRole("heading", { level: 2, name: "General" });
    const lead = screen.getByText(SETTINGS_PLAIN_WORDS.leads.general);
    const control = screen.getByRole("button", { name: "First control" });
    expect(heading.compareDocumentPosition(lead) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    expect(lead.compareDocumentPosition(control) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  });

  it("keeps Advanced closed at first", () => {
    render(
      <SettingsPage section="endpoints" advanced={<p>Rarely changed option</p>}>
        <p>Main control</p>
      </SettingsPage>,
    );
    const fold = document.querySelector<HTMLDetailsElement>("[data-advanced]")!;
    expect(fold).not.toBeNull();
    expect(fold.open).toBe(false);
    fireEvent.click(screen.getByText("Advanced"));
    expect(fold.open).toBe(true);
  });

  it("keeps every lead to one sentence of at most 90 characters", () => {
    for (const s of SETTINGS_SECTIONS) {
      const lead = SETTINGS_PLAIN_WORDS.leads[s.value];
      expect(lead, `lead for ${s.value}`).toBeTruthy();
      expect(lead.length, `${s.value}: ${lead}`).toBeLessThanOrEqual(90);
      expect(lead.endsWith("."), `${s.value} ends with period`).toBe(true);
      // One sentence only (no second sentence after a period + space).
      expect(lead.includes(". "), `${s.value} is one sentence`).toBe(false);
    }
  });
});
