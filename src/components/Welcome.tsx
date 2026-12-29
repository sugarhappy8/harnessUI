// [0.7.0 B10] Compatibility wrappers delegating to the unified EmptyState + Starters components.
import { EmptyFoot, EmptyState } from "./EmptyState";
import { Starters } from "./Starters";

/** The first thing on screen when no chat is open. */
export function Welcome() {
  return (
    <div className="flex min-h-full flex-col justify-center">
      <EmptyState />
      <Starters />
      <EmptyFoot />
    </div>
  );
}

/** An open chat with nothing in it yet. */
export function EmptyChat() {
  return (
    <div className="flex min-h-full flex-col justify-center">
      <EmptyState />
      <Starters />
      <EmptyFoot />
    </div>
  );
}
