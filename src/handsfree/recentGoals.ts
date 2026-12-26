export const HANDSFREE_RECENT_GOALS_KEY = "harnessui.handsfree.recentGoals";
const MAX_RECENT_GOALS = 4;

export function loadRecentGoals(): string[] {
  try {
    if (typeof localStorage === "undefined") return [];
    const raw = localStorage.getItem(HANDSFREE_RECENT_GOALS_KEY);
    if (!raw) return [];
    const parsed: unknown = JSON.parse(raw);
    if (!Array.isArray(parsed)) return [];
    return parsed
      .filter((item): item is string => typeof item === "string")
      .map((item) => item.trim())
      .filter((item) => item.length > 0)
      .slice(0, MAX_RECENT_GOALS);
  } catch {
    return [];
  }
}

export function pushRecentGoal(goal: string): string[] {
  const trimmed = goal.trim();
  if (!trimmed) return loadRecentGoals();
  const prev = loadRecentGoals();
  const lower = trimmed.toLowerCase();
  const next = [trimmed, ...prev.filter((g) => g.toLowerCase() !== lower)].slice(
    0,
    MAX_RECENT_GOALS,
  );
  try {
    if (typeof localStorage !== "undefined") {
      localStorage.setItem(HANDSFREE_RECENT_GOALS_KEY, JSON.stringify(next));
    }
  } catch {
    // Ignore storage errors in restricted contexts / jsdom.
  }
  return next;
}

export function clearRecentGoals(): void {
  try {
    if (typeof localStorage !== "undefined") {
      localStorage.removeItem(HANDSFREE_RECENT_GOALS_KEY);
    }
  } catch {
    // Ignore storage errors in restricted contexts / jsdom.
  }
}
