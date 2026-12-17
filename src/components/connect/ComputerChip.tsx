import { Monitor } from "lucide-react";
import type { ChatComputerMark, ConnectRoute } from "../../lib/types";
import { CONNECT } from "../../lib/words";
import { FOCUS_RING } from "../ui/styles";
import { Tip } from "../ui/Tip";

function routePhrase(route: ConnectRoute): string {
  switch (route) {
    case "lan":
      return CONNECT.routeLan;
    case "direct":
      return CONNECT.routeDirect;
    case "relay":
      return CONNECT.routeRelay;
  }
}

/**
 * Chat header chip shown when a chat uses a paired computer's model (CN1.12).
 * Displays a monitor icon and the computer's name (icon alone in narrow headers).
 */
export function ComputerChip(props: { computer: ChatComputerMark | null | undefined; compact?: boolean }) {
  const { computer, compact } = props;
  if (!computer) return null;
  const tooltip = CONNECT.chipTooltip(computer.name, routePhrase(computer.route));
  return (
    <Tip content={tooltip}>
      <span
        data-computer-chip
        tabIndex={0}
        aria-label={tooltip}
        className={`inline-flex h-7 shrink-0 items-center gap-1 rounded-full border border-border bg-bg-muted/70 px-2 text-xs font-medium text-fg-muted ${FOCUS_RING}`}
      >
        <Monitor size={13} className="shrink-0 text-accent" aria-hidden />
        {!compact && <span className="max-w-[9rem] truncate @max-[28rem]:hidden">{computer.name}</span>}
      </span>
    </Tip>
  );
}
