import { useEffect, useId, useState } from "react";
import { CircleCheck, Download, Languages, Mic, Trash2 } from "lucide-react";
import { confirmBox } from "../../lib/confirm";
import { dictateDownload, dictateRemove } from "../../lib/dictate/api";
import type { DictateOffer } from "../../lib/dictate/types";
import { formatBytes } from "../../lib/format";
import type { DownloadGroup, ErrorInfo } from "../../lib/types";
import { DICTATE } from "../../lib/words";
import { toErrorInfo } from "../../store/app";
import { useDictate } from "../../store/dictate";
import { useDownloads } from "../../store/downloads";
import { ErrorBanner } from "../ErrorBanner";
import { DownloadState, isRunning } from "../studio/DownloadState";
import { Section } from "../studio/GetModels";
import { LicenceBadge } from "../studio/ModelCard";
import { MODEL_CARD, PRIMARY_BUTTON, SECONDARY_BUTTON } from "../studio/styles";
import { FOCUS_RING } from "../ui/styles";

// [0.4.0 B2] Voice → Get models: the speech model that lets the person speak instead of typing,
// as one card drawn as a suggested voice model's is (SuggestedModels.tsx): its name and where it
// comes from, what it is for, its languages, its licence and size, and Download. While it
// downloads the card shows the download (studio/DownloadState.tsx); once it is on this computer,
// "Installed" and Remove, which asks first. Nothing shows when the catalog offers no speech model.

const ACTION = `${PRIMARY_BUTTON} inline-flex items-center gap-1.5 disabled:opacity-60 ${FOCUS_RING}`;

/** The download the card shows: the offer's own while it runs, or one of its repository's that
 *  finished in this session. */
export function dictateDownloadOf(
  groups: readonly DownloadGroup[],
  offer: DictateOffer,
  group: string | null,
): DownloadGroup | null {
  const mine = groups.filter((g) => g.id === group || g.repo === offer.repo);
  return mine.find(isRunning) ?? null;
}

/** Get models' section "Speak instead of typing" with the card, or nothing while no speech
 *  model is offered. */
export function DictateSection() {
  const status = useDictate((s) => s.status);
  useEffect(() => {
    void useDictate.getState().refresh();
  }, []);
  if (!status?.offer) return null;
  return (
    <Section title={DICTATE.card.title} icon={Mic} note={DICTATE.card.intro}>
      <div className="grid grid-cols-[repeat(auto-fill,minmax(min(100%,20rem),1fr))] gap-3">
        <OfferCard offer={status.offer} installed={status.installed !== null} group={status.downloadGroup} />
      </div>
    </Section>
  );
}

function OfferCard(props: { offer: DictateOffer; installed: boolean; group: string | null }) {
  const { offer, installed } = props;
  const nameId = useId();
  const download = useDownloads((s) => dictateDownloadOf(s.groups, offer, props.group));
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<ErrorInfo | null>(null);

  function start() {
    setBusy(true);
    setError(null);
    dictateDownload(offer.catalogId)
      .then(() => useDictate.getState().refresh())
      .catch((e: unknown) => setError(toErrorInfo(e)))
      .finally(() => setBusy(false));
  }

  async function remove() {
    if (!(await confirmBox(DICTATE.card.removeQuestion))) return;
    setBusy(true);
    setError(null);
    try {
      await dictateRemove();
    } catch (e) {
      setError(toErrorInfo(e));
    } finally {
      await useDictate.getState().refresh();
      setBusy(false);
    }
  }

  return (
    <article aria-label={offer.name} data-dictate-card={offer.catalogId} className={MODEL_CARD}>
      <div className="min-w-0">
        <h3 id={nameId} className="text-[0.9375rem] leading-snug font-semibold">
          {offer.name}
        </h3>
        <p className="text-meta break-words">{DICTATE.card.from(offer.repo)}</p>
      </div>
      <p className="text-sm text-fg-muted">{offer.why}</p>
      <div className="flex min-w-0 flex-wrap items-center gap-1.5">
        <span className="inline-flex max-w-full items-center gap-1 rounded-full bg-bg-muted px-2 py-0.5 text-xs text-fg-muted">
          <Languages size={12} aria-hidden className="shrink-0" />
          <span className="truncate">{offer.languagesNote}</span>
        </span>
        <LicenceBadge licence={offer.licence} />
      </div>
      {error && <ErrorBanner error={error} onDismiss={() => setError(null)} />}
      <div className="mt-auto flex min-h-8 flex-wrap items-center justify-between gap-2 pt-1">
        {download ? (
          <DownloadState group={download} name={offer.name} />
        ) : (
          <>
            <span className="inline-flex items-center gap-3">
              <span className="text-sm text-fg-muted tabular-nums">{formatBytes(offer.sizeBytes)}</span>
              {installed && (
                <span className="inline-flex items-center gap-1.5 text-sm font-medium text-success">
                  <CircleCheck size={15} aria-hidden />
                  {DICTATE.card.installed}
                </span>
              )}
            </span>
            {installed ? (
              <button
                type="button"
                aria-describedby={nameId}
                disabled={busy}
                className={`${SECONDARY_BUTTON} inline-flex items-center gap-1.5 disabled:opacity-60`}
                onClick={() => void remove()}
              >
                <Trash2 size={14} aria-hidden />
                {DICTATE.card.remove}
              </button>
            ) : (
              <button type="button" aria-describedby={nameId} disabled={busy} className={ACTION} onClick={start}>
                <Download size={14} aria-hidden />
                {DICTATE.card.download}
              </button>
            )}
          </>
        )}
      </div>
    </article>
  );
}
