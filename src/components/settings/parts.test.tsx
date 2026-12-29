import { cleanup, render, screen } from "@testing-library/react";
import { Info } from "lucide-react";
import { afterEach, describe, expect, it } from "vitest";
import { PageNotice, StatusPill } from "./parts";
import { Fold } from "./SettingsPage";

afterEach(cleanup);

describe("the parts of a settings page", () => {
  it("a status pill says its state in words and carries the mark a test looks for", () => {
    render(
      <StatusPill tone="success" mark={{ "data-state-pill": "ok" }}>
        Running
      </StatusPill>,
    );
    expect(screen.getByText("Running").getAttribute("data-state-pill")).toBe("ok");
  });

  it("a page notice keeps its role, name and buttons", () => {
    render(
      <PageNotice icon={Info} role="region" label="Remove it?" title="Remove it?" actions={<button>Remove</button>}>
        <p>It can be paired again.</p>
      </PageNotice>,
    );
    const notice = screen.getByRole("region", { name: "Remove it?" });
    expect(notice.textContent).toContain("It can be paired again.");
    expect(notice.contains(screen.getByRole("button", { name: "Remove" }))).toBe(true);
  });

  it("a fold is closed until it is opened", () => {
    render(<Fold label="More options">inside</Fold>);
    expect(screen.getByText("More options").closest("details")?.open).toBe(false);
  });
});
