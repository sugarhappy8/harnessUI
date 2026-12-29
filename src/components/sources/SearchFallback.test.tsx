import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import type { ToolCallView } from "../ToolCallCard";
import type { SearchSettings } from "./types";

const api = vi.hoisted(() => ({
  getSearchSettings: vi.fn<() => Promise<SearchSettings>>(),
  setSearchSettings: vi.fn<(s: unknown) => Promise<SearchSettings>>(),
}));
vi.mock("./api", () => api);

const { refusedService, searchFallbackExtra } = await import("./SearchFallback");

const REFUSED =
  "The search could not be run. DuckDuckGo refused the search: it turns automated searches away for a while. Try again later, or choose another search service in Settings → Search.";

function call(over: Partial<ToolCallView> = {}): ToolCallView {
  return {
    callId: "c1",
    name: "web_search",
    arguments: { query: "tokio" },
    recovered: false,
    status: "error",
    text: REFUSED,
    ...over,
  };
}

function settings(over: Partial<SearchSettings> = {}): SearchSettings {
  return {
    provider: "duckduckgo",
    searxngUrl: "",
    pages: 3,
    versionMatching: true,
    braveKeySet: false,
    tavilyKeySet: false,
    ...over,
  };
}

function show(c: ToolCallView) {
  return render(<>{searchFallbackExtra(c)}</>);
}

describe("the other search services offered under a refused search", () => {
  beforeEach(() => {
    api.getSearchSettings.mockReset();
    api.setSearchSettings.mockReset();
    api.getSearchSettings.mockResolvedValue(settings({ braveKeySet: true }));
    api.setSearchSettings.mockResolvedValue(settings({ provider: "brave", braveKeySet: true }));
  });
  afterEach(cleanup);

  it("refusedService reads only the app's refusal line", () => {
    expect(refusedService(call())).toBe("duckduckgo");
    expect(
      refusedService(call({ text: "The search could not be run. Brave Search is limiting searches right now. Wait." })),
    ).toBe("brave");
    expect(refusedService(call({ text: "The search could not be run. SearXNG refused the search: x" }))).toBe("searxng");
    expect(refusedService(call({ text: "No results for: x" }))).toBeNull();
    expect(
      refusedService(call({ text: `Sources [1] for: x\n${REFUSED}` })),
      "the phrase on a later line is web text",
    ).toBeNull();
    expect(refusedService(call({ status: "ok" }))).toBeNull();
    expect(
      refusedService(call({ text: "The search could not be run. Tavily did not accept the API key." })),
    ).toBeNull();
  });

  it("offers every other ready service as a button", async () => {
    show(call());
    expect(await screen.findByRole("button", { name: "Use Brave Search" })).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Use Tavily" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Use SearXNG" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Use DuckDuckGo" })).toBeNull();
  });

  it("offers DuckDuckGo when another service turned the search away", async () => {
    api.getSearchSettings.mockResolvedValue(settings({ provider: "brave", braveKeySet: true }));
    show(call({ text: "The search could not be run. Brave Search is limiting searches right now." }));
    expect(await screen.findByRole("button", { name: "Use DuckDuckGo" })).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Use Brave Search" })).toBeNull();
  });

  it("offers SearXNG only with an address", async () => {
    api.getSearchSettings.mockResolvedValue(settings({ searxngUrl: "https://searx.example" }));
    show(call());
    expect(await screen.findByRole("button", { name: "Use SearXNG" })).toBeTruthy();
    cleanup();
    api.getSearchSettings.mockResolvedValue(settings({ tavilyKeySet: true }));
    show(call());
    expect(await screen.findByRole("button", { name: "Use Tavily" })).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Use SearXNG" })).toBeNull();
  });

  it("saves that service on a click and keeps the other settings", async () => {
    api.getSearchSettings.mockResolvedValue(
      settings({ braveKeySet: true, searxngUrl: "https://searx.example", pages: 5, versionMatching: false }),
    );
    show(call());
    fireEvent.click(await screen.findByRole("button", { name: "Use Brave Search" }));
    await waitFor(() =>
      expect(api.setSearchSettings).toHaveBeenCalledWith({
        provider: "brave",
        searxngUrl: "https://searx.example",
        pages: 5,
        versionMatching: false,
      }),
    );
    expect((await screen.findByRole("status")).textContent).toBe(
      "Searches now go to Brave Search. Ask again to search with it.",
    );
    expect(screen.queryByRole("button", { name: "Use Brave Search" })).toBeNull();
  });

  it("saves nothing until a click", async () => {
    show(call());
    await screen.findByRole("button", { name: "Use Brave Search" });
    expect(api.getSearchSettings).toHaveBeenCalled();
    expect(api.setSearchSettings).not.toHaveBeenCalled();
  });

  it("says so and opens Settings on Search when no other service is ready", async () => {
    api.getSearchSettings.mockResolvedValue(settings());
    const opened: unknown[] = [];
    const listen = (e: Event) => opened.push((e as CustomEvent<unknown>).detail);
    window.addEventListener("app:open-settings", listen);
    try {
      show(call());
      expect(await screen.findByText(/No other search service is set up/)).toBeTruthy();
      fireEvent.click(screen.getByRole("button", { name: "Open search settings" }));
      expect(opened).toEqual(["search"]);
    } finally {
      window.removeEventListener("app:open-settings", listen);
    }
  });

  it("says when the service could not be changed", async () => {
    api.setSearchSettings.mockRejectedValue(new Error("no"));
    show(call());
    fireEvent.click(await screen.findByRole("button", { name: "Use Brave Search" }));
    expect((await screen.findByRole("alert")).textContent).toContain("could not be changed");
    expect(screen.getByRole("button", { name: "Use Brave Search" })).toBeTruthy();
  });

  it("offers a service made ready in Settings once Settings closes", async () => {
    api.getSearchSettings.mockResolvedValue(settings());
    show(call());
    expect(await screen.findByText(/No other search service is set up/)).toBeTruthy();
    api.getSearchSettings.mockResolvedValue(settings({ braveKeySet: true }));
    fireEvent(window, new Event("app:settings-closed"));
    expect(await screen.findByRole("button", { name: "Use Brave Search" })).toBeTruthy();
  });

  it("changes only the service, also after the others changed in Settings", async () => {
    show(call());
    const button = await screen.findByRole("button", { name: "Use Brave Search" });
    api.getSearchSettings.mockResolvedValue(settings({ braveKeySet: true, pages: 6, searxngUrl: "https://s.example" }));
    fireEvent.click(button);
    await waitFor(() =>
      expect(api.setSearchSettings).toHaveBeenCalledWith({
        provider: "brave",
        searxngUrl: "https://s.example",
        pages: 6,
        versionMatching: true,
      }),
    );
  });

  it("shows nothing for a search that did not fail this way", () => {
    const { container } = show(call({ status: "ok", text: "Sources [1] for: x" }));
    expect(container.textContent).toBe("");
    expect(api.getSearchSettings).not.toHaveBeenCalled();
  });
});
