// [0.5.0 B1.3] Studio's top bar under 48rem moves Starred and Grid into its menu.
import { Tabs } from "radix-ui";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { stubMeasure, type MeasureStub } from "../../lib/testing/measure";

vi.mock("./api", () => ({
  studioSetPrefs: vi.fn(async () => undefined),
  studioRuns: vi.fn(async () => ({ runs: [], next: null })),
}));

const { TopBar } = await import("./TopBar");
const { useStudio } = await import("../../store/studio");
const { UiProviders } = await import("../ui/UiProviders");

const INITIAL = useStudio.getState();

describe("StudioTopBar narrow menu (0.5.0 B1.3)", () => {
  let measure: MeasureStub;

  beforeEach(() => {
    vi.clearAllMocks();
    measure = stubMeasure(600);
    useStudio.setState({
      ...INITIAL,
      view: "studio",
      tab: "image",
      localView: false,
      grid: false,
      filter: { text: "", starred: false },
      usage: { spentTodayUsd: 0.42, pendingUsd: 0, limitUsd: 10, folder: "/studio", bytes: 0, pictures: 0, videos: 0 },
    });
  });

  afterEach(() => {
    cleanup();
    measure.restore();
    useStudio.setState(INITIAL);
  });

  const renderBar = () =>
    render(
      <UiProviders>
        <Tabs.Root value="image">
          <TopBar onError={vi.fn()} />
        </Tabs.Root>
      </UiProviders>,
    );

  async function openMenu() {
    const trigger = screen.getByRole("button", { name: "Studio menu" });
    await act(async () => {
      fireEvent.pointerDown(trigger, { button: 0, ctrlKey: false });
    });
    return screen.getByRole("menu");
  }

  it("B1: in a narrow bar, Starred and Grid are checkbox items in the Studio menu", async () => {
    renderBar();
    // Buttons are not drawn on the narrow bar.
    expect(screen.queryByRole("button", { name: "Starred" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Grid" })).toBeNull();

    let menu = await openMenu();
    const starred = within(menu).getByRole("menuitemcheckbox", { name: "Starred" });
    const grid = within(menu).getByRole("menuitemcheckbox", { name: "Grid" });
    expect(starred.getAttribute("aria-checked")).toBe("false");
    expect(grid.getAttribute("aria-checked")).toBe("false");

    await act(async () => {
      fireEvent.click(starred);
    });
    expect(useStudio.getState().filter.starred).toBe(true);

    menu = await openMenu();
    await act(async () => {
      fireEvent.click(within(menu).getByRole("menuitemcheckbox", { name: "Grid" }));
    });
    expect(useStudio.getState().grid).toBe(true);
  });

  it("B1: in Get models, the narrow bar's menu has no Starred or Grid", async () => {
    useStudio.setState({ localView: true });
    renderBar();
    const menu = await openMenu();
    expect(within(menu).queryByRole("menuitemcheckbox", { name: "Starred" })).toBeNull();
    expect(within(menu).queryByRole("menuitemcheckbox", { name: "Grid" })).toBeNull();
  });
});
