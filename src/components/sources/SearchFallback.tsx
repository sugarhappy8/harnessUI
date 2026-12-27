import { useEffect, useState, type ReactNode } from "react";
import type { ToolCallView } from "../ToolCallCard";
import { CARD_BUTTON } from "../studio/styles";
import { SEARCH_FALLBACK, SEARCH_SERVICE_NAME } from "../../lib/words";
import { getSearchSettings, setSearchSettings } from "./api";
import type { SearchProvider, SearchSettings } from "./types";

/**
 * [0.4.0 A6] The first line of a search the service turned away, which the app writes
 * (src-tauri/src/search_cmd.rs, `ProviderError::explain` in crates/search): "The search could
 * not be run. DuckDuckGo refused the search: ..." or "... is limiting searches right now.".
 * Only that line is read; everything after it may be text from the web.
 */
const REFUSAL_LINE =
  /^The search could not be run\. (DuckDuckGo|Brave Search|Tavily|SearXNG) (?:refused the search|is limiting searches right now)\b/;

const PROVIDER_OF_NAME: Record<string, SearchProvider> = {
  [SEARCH_SERVICE_NAME.duckduckgo]: "duckduckgo",
  [SEARCH_SERVICE_NAME.brave]: "brave",
  [SEARCH_SERVICE_NAME.tavily]: "tavily",
  [SEARCH_SERVICE_NAME.searxng]: "searxng",
};

/** The service that turned a failed search away (it refused it or is limiting searches), or null. */
export function refusedService(call: ToolCallView): SearchProvider | null {
  if (call.status !== "error") return null;
  const line = call.text.split("\n", 1)[0] ?? "";
  const match = REFUSAL_LINE.exec(line);
  return match ? (PROVIDER_OF_NAME[match[1]!] ?? null) : null;
}

/** The services other than `refused` that are ready to use. */
function readyServices(settings: SearchSettings, refused: SearchProvider): SearchProvider[] {
  const ready: SearchProvider[] = ["duckduckgo"];
  if (settings.braveKeySet) ready.push("brave");
  if (settings.tavilyKeySet) ready.push("tavily");
  if (settings.searxngUrl !== "") ready.push("searxng");
  return ready.filter((p) => p !== refused);
}

type Load = { state: "loading" } | { state: "ready"; settings: SearchSettings } | { state: "failed" };

/**
 * Under the card of a search a service turned away: one button per other ready service. A click
 * saves that service, as Settings → Search does; it never switches by itself and does not run
 * the search again.
 */
function SearchFallback(props: { refused: SearchProvider }) {
  const [load, setLoad] = useState<Load>({ state: "loading" });
  const [done, setDone] = useState<SearchProvider | null>(null);
  const [failed, setFailed] = useState(false);
  const [saving, setSaving] = useState(false);
  useEffect(() => {
    let live = true;
    const read = () =>
      void getSearchSettings().then(
        (settings) => live && setLoad({ state: "ready", settings }),
        () => live && setLoad((shown) => (shown.state === "ready" ? shown : { state: "failed" })),
      );
    read();
    // Settings opens over the chat: a key added there makes another service ready.
    window.addEventListener("app:settings-closed", read);
    return () => {
      live = false;
      window.removeEventListener("app:settings-closed", read);
    };
  }, []);
  if (load.state !== "ready") return null;
  const settings = load.settings;
  if (done !== null) {
    return (
      <p role="status" className="text-xs text-fg-muted">
        {SEARCH_FALLBACK.done(SEARCH_SERVICE_NAME[done])}
      </p>
    );
  }
  const choose = (provider: SearchProvider) => {
    setSaving(true);
    setFailed(false);
    // The other settings as they are now, not as they were when this card was drawn.
    getSearchSettings()
      .then((now) =>
        setSearchSettings({
          provider,
          searxngUrl: now.searxngUrl,
          pages: now.pages,
          versionMatching: now.versionMatching,
        }),
      )
      .then(
        () => setDone(provider),
        () => {
          setSaving(false);
          setFailed(true);
        },
      );
  };
  const ready = readyServices(settings, props.refused);
  return (
    <div className="space-y-1.5 text-xs">
      {ready.length > 0 ? (
        <>
          <p className="text-fg-muted">{SEARCH_FALLBACK.lead}</p>
          <div className="flex flex-wrap gap-2">
            {ready.map((provider) => (
              <button key={provider} type="button" className={CARD_BUTTON} disabled={saving} onClick={() => choose(provider)}>
                {SEARCH_FALLBACK.button(SEARCH_SERVICE_NAME[provider])}
              </button>
            ))}
          </div>
        </>
      ) : (
        <>
          <p className="text-fg-muted">{SEARCH_FALLBACK.none}</p>
          <button
            type="button"
            className={CARD_BUTTON}
            onClick={() => window.dispatchEvent(new CustomEvent("app:open-settings", { detail: "search" }))}
          >
            {SEARCH_FALLBACK.openSettings}
          </button>
        </>
      )}
      {failed && (
        <p role="alert" className="text-danger">
          {SEARCH_FALLBACK.failed}
        </p>
      )}
    </div>
  );
}

/** What a search card adds when its service turned the search away. */
export function searchFallbackExtra(call: ToolCallView): ReactNode {
  const refused = refusedService(call);
  return refused === null ? null : <SearchFallback refused={refused} />;
}
