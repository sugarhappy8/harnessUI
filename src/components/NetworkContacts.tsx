import { useCallback, useEffect, useState } from "react";
import { RefreshCw } from "lucide-react";
import * as ipc from "../lib/ipc";
import type { ErrorInfo, NetworkContactDto } from "../lib/types";
import { NETWORK_CONTACTS } from "../lib/words";
import { toErrorInfo } from "../store/app";
import { ErrorBanner } from "./ErrorBanner";

function formatAddress(c: NetworkContactDto): string {
  const standardPort = (c.scheme === "https" && c.port === 443) || (c.scheme === "http" && c.port === 80);
  return standardPort ? `${c.scheme}://${c.host}` : `${c.scheme}://${c.host}:${c.port}`;
}

function reasonLabel(reason: string): string {
  return NETWORK_CONTACTS.reason[reason] ?? reason;
}

/**
 * Settings → What this app contacted (0.6.0 E6.4): lists every contact with another computer
 * recorded in memory by `crates/net` since the app started, newest first.
 */
export function NetworkContacts() {
  const [rows, setRows] = useState<NetworkContactDto[] | null>(null);
  const [error, setError] = useState<ErrorInfo | null>(null);
  const [busy, setBusy] = useState(true);

  const refresh = useCallback(async () => {
    setBusy(true);
    try {
      const list = await ipc.listNetworkContacts();
      setRows(list);
      setError(null);
    } catch (e) {
      setError(toErrorInfo(e));
    } finally {
      setBusy(false);
    }
  }, []);

  useEffect(() => {
    let cancelled = false;
    ipc
      .listNetworkContacts()
      .then((list) => {
        if (cancelled) return;
        setRows(list);
        setError(null);
      })
      .catch((e) => {
        if (cancelled) return;
        setError(toErrorInfo(e));
      })
      .finally(() => {
        if (!cancelled) setBusy(false);
      });
    return () => {
      cancelled = true;
    };
  }, []);

  return (
    <div className="space-y-4 text-sm">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <h2 className="text-lg font-medium">{NETWORK_CONTACTS.title}</h2>
        <button
          type="button"
          disabled={busy}
          onClick={() => void refresh()}
          className="flex items-center gap-1.5 rounded-md border border-border px-2.5 py-1 text-xs hover:bg-bg-muted disabled:opacity-50"
        >
          <RefreshCw size={13} aria-hidden className={busy ? "animate-spin" : undefined} />
          {NETWORK_CONTACTS.refresh}
        </button>
      </div>
      <p className="text-fg-muted">{NETWORK_CONTACTS.intro}</p>
      {error && <ErrorBanner error={error} onDismiss={() => setError(null)} />}
      {rows !== null && rows.length === 0 && (
        <p className="rounded-lg border border-border bg-bg-muted/50 px-3 py-4 text-fg-muted">
          {NETWORK_CONTACTS.empty}
        </p>
      )}
      {rows !== null && rows.length > 0 && (
        <div className="overflow-x-auto rounded-lg border border-border">
          <table className="w-full table-fixed border-collapse text-left text-xs">
            <thead>
              <tr className="border-b border-border bg-bg-muted/50 text-fg-muted">
                <th scope="col" className="w-28 px-3 py-2 font-medium">
                  {NETWORK_CONTACTS.columns.when}
                </th>
                <th scope="col" className="w-52 px-3 py-2 font-medium">
                  {NETWORK_CONTACTS.columns.why}
                </th>
                <th scope="col" className="px-3 py-2 font-medium">
                  {NETWORK_CONTACTS.columns.address}
                </th>
              </tr>
            </thead>
            <tbody>
              {rows.map((row, idx) => {
                const fullTime = new Date(row.atMs).toLocaleString();
                const addr = formatAddress(row);
                return (
                  <tr key={`${row.atMs}-${row.reason}-${row.host}-${row.port}-${idx}`} className="border-b border-border last:border-b-0">
                    <td className="px-3 py-2 whitespace-nowrap text-fg-muted" title={fullTime}>
                      {NETWORK_CONTACTS.relative(row.atMs)}
                    </td>
                    <td className="px-3 py-2">{reasonLabel(row.reason)}</td>
                    <td className="px-3 py-2 font-mono">
                      <div className="flex min-w-0 items-center gap-1.5">
                        <span className="min-w-0 truncate" title={addr}>
                          {addr}
                        </span>
                        {row.count > 1 && (
                          <span className="shrink-0 text-fg-muted tabular-nums">×{row.count}</span>
                        )}
                      </div>
                    </td>
                  </tr>
                );
              })}
            </tbody>
          </table>
        </div>
      )}
      <p className="text-xs text-fg-muted">{NETWORK_CONTACTS.outside}</p>
    </div>
  );
}
