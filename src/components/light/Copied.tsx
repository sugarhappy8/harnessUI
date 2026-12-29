import { useCallback, useEffect, useRef, useState } from "react";
import { Copy } from "lucide-react";
import { DoneMark } from "./Marks";

/** How long a Copy button says that it has copied. The same everywhere. */
export const COPIED_MS = 1500;

/** What was copied a moment ago (by its key), or null; `flash(key)` says it now, `flash(null)` takes
 *  it back. A second press starts the time again, and nothing is left running when the button goes. */
export function useCopied<Key extends string | number = string>(): [Key | null, (key: Key | null) => void] {
  const [copied, setCopied] = useState<Key | null>(null);
  const timer = useRef<number | undefined>(undefined);
  const flash = useCallback((key: Key | null) => {
    window.clearTimeout(timer.current);
    setCopied(key);
    if (key !== null) timer.current = window.setTimeout(() => setCopied(null), COPIED_MS);
  }, []);
  useEffect(() => () => window.clearTimeout(timer.current), []);
  return [copied, flash];
}

/** The picture on a Copy button: two sheets, and for a moment after a press a tick that draws
 *  itself in their place. The button's words or name say the same. */
export function CopyMark(props: { copied: boolean; size?: number; className?: string }) {
  const size = props.size ?? 14;
  return props.copied ? (
    <DoneMark key="copied" size={size} draw className={props.className} />
  ) : (
    <Copy key="copy" size={size} aria-hidden className={`shrink-0 ${props.className ?? ""}`} />
  );
}
