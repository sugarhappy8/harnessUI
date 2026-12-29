import { useRef, useState } from "react";
import { Check, Download } from "lucide-react";
import * as ipc from "../../lib/ipc";
import type { CatalogListEntry, ErrorInfo } from "../../lib/types";
import { goodAtSentence } from "../../lib/abilities";
import { formatBytes } from "../../lib/format";
import { BROWSE, licencePlain } from "../../lib/words";
import { toErrorInfo } from "../../store/app";
import { ErrorBanner } from "../ErrorBanner";
import { FitBadge } from "../FitBadge";
import { MODEL_CARD, PRIMARY_BUTTON, SECONDARY_BUTTON } from "../studio/styles";
import { Badge } from "./Badge";
import { Outside } from "./Compare";

/** One model of the app's own list, as Browse leads with it: what it is, what it is good at, how
 *  big it is and its licence in plain words, with Download (the same pinned, checksummed path as
 *  the first run) and Details (its repository's page). */
export function RecommendedCard(props: {
  entry: CatalogListEntry;
  onOpen: (repo: string) => void;
  onStarted: () => void;
}) {
  const { entry } = props;
  const c = entry.catalog;
  const [starting, setStarting] = useState(false);
  const startingRef = useRef(false);
  const [error, setError] = useState<ErrorInfo | null>(null);
  const sentence = goodAtSentence(c.goodAt);
  const abilities = c.capabilities.filter((k) => BROWSE.capabilities[k] !== undefined);

  async function download() {
    if (startingRef.current) return;
    startingRef.current = true;
    setStarting(true);
    setError(null);
    try {
      await ipc.startCatalogDownload(c.id);
      props.onStarted();
    } catch (err) {
      setError(toErrorInfo(err));
    } finally {
      startingRef.current = false;
      setStarting(false);
    }
  }

  return (
    <li
      data-recommended={c.id}
      className={`${MODEL_CARD} enter justify-between text-sm transition-[border-color,box-shadow,transform] duration-200 hover:-translate-y-0.5 hover:border-border-strong hover:shadow-float`}
    >
      <div className="space-y-1.5">
        <div className="flex flex-wrap items-center gap-2">
          <p className="font-semibold text-fg">
            <Outside text={c.name} cap={80} />
          </p>
          {entry.topPick && (
            <span className="inline-flex items-center rounded-full border border-accent/30 bg-accent/10 px-2 py-0.5 text-xs font-medium text-accent">
              {BROWSE.topPick}
            </span>
          )}
        </div>
        {c.publisher && (
          <p className="text-xs text-fg-muted">
            <Outside text={c.publisher} cap={80} />
          </p>
        )}
        {c.summary && (
          <p className="line-clamp-2 text-xs text-fg-muted">
            <Outside text={c.summary} cap={300} />
          </p>
        )}
        {sentence && <p className="text-xs text-fg-muted">{sentence}</p>}
        <p className="text-xs text-fg-muted">
          {formatBytes(entry.sizeBytes)} · {licencePlain(entry.licenceId)}
        </p>
        {abilities.length > 0 && (
          <p className="flex flex-wrap gap-1">
            {abilities.map((k) => (
              <Badge key={k}>{BROWSE.capabilities[k]}</Badge>
            ))}
          </p>
        )}
        {entry.fit ? (
          <FitBadge fit={entry.fit} />
        ) : (
          <p className="text-xs text-fg-muted">{BROWSE.fitsEstimate}</p>
        )}
      </div>
      <div className="flex flex-wrap items-center justify-end gap-2 pt-1">
        <button type="button" onClick={() => props.onOpen(entry.repo)} className={`${SECONDARY_BUTTON} py-1 text-xs`}>
          {BROWSE.details}
        </button>
        {entry.installedPath !== null ? (
          <span className="inline-flex items-center gap-1 text-xs font-medium text-success">
            <Check size={12} aria-hidden /> {BROWSE.installed}
          </span>
        ) : (
          <button
            type="button"
            disabled={starting}
            onClick={() => void download()}
            className={`${entry.topPick ? PRIMARY_BUTTON : `${SECONDARY_BUTTON} py-1 font-medium`} inline-flex items-center gap-1 text-xs disabled:opacity-40`}
          >
            <Download size={12} aria-hidden /> {BROWSE.download}
          </button>
        )}
      </div>
      {error && <ErrorBanner error={error} onDismiss={() => setError(null)} />}
    </li>
  );
}
