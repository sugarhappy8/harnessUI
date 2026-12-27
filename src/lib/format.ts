import { CHAT_GROUP_WORDS } from "./words/chat";

/** Decimal gigabytes / megabytes, the units Hugging Face shows file sizes in. */
export function formatBytes(bytes: number | null | undefined): string {
  if (bytes == null || !Number.isFinite(bytes)) return "—";
  if (bytes >= 1e9) return `${(bytes / 1e9).toFixed(1)} GB`;
  if (bytes >= 1e6) return `${(bytes / 1e6).toFixed(0)} MB`;
  if (bytes >= 1e3) return `${(bytes / 1e3).toFixed(0)} KB`;
  return `${bytes} B`;
}

export function formatCount(n: number): string {
  if (n >= 1e6) return `${(n / 1e6).toFixed(1)}M`;
  if (n >= 1e3) return `${(n / 1e3).toFixed(1)}k`;
  return String(n);
}

export function formatParams(n: number | null): string | null {
  if (!n) return null;
  if (n >= 1e9) return `${(n / 1e9).toFixed(n >= 1e10 ? 0 : 1)}B params`;
  return `${(n / 1e6).toFixed(0)}M params`;
}

/** "3 min left" style estimate. */
export function formatEta(remainingBytes: number, bytesPerSecond: number | null): string | null {
  if (!bytesPerSecond || bytesPerSecond <= 0 || remainingBytes <= 0) return null;
  const s = remainingBytes / bytesPerSecond;
  if (s < 60) return `${Math.ceil(s)} s left`;
  if (s < 3600) return `${Math.ceil(s / 60)} min left`;
  return `${(s / 3600).toFixed(1)} h left`;
}

const MONTHS = [
  "January",
  "February",
  "March",
  "April",
  "May",
  "June",
  "July",
  "August",
  "September",
  "October",
  "November",
  "December",
] as const;

/** The heading a chat goes under in the list, from when it was last used. */
export function dayGroup(updatedAt: number, now: number = Date.now()): string {
  const startOfToday = new Date(now);
  startOfToday.setHours(0, 0, 0, 0);
  // By the calendar: a day the clocks change on is 23 or 25 hours long.
  const daysAgo = (days: number) => new Date(startOfToday).setDate(startOfToday.getDate() - days);
  if (updatedAt >= startOfToday.getTime()) return "Today";
  if (updatedAt >= daysAgo(1)) return "Yesterday";
  if (updatedAt >= daysAgo(6)) return "This week";
  const when = new Date(updatedAt);
  if (when.getFullYear() === startOfToday.getFullYear() && when.getMonth() === startOfToday.getMonth()) {
    return CHAT_GROUP_WORDS.earlierThisMonth;
  }
  const month = MONTHS[when.getMonth()] ?? "January";
  return when.getFullYear() === startOfToday.getFullYear()
    ? CHAT_GROUP_WORDS.month(month)
    : CHAT_GROUP_WORDS.month(month, when.getFullYear());
}

/** [0.6.5 B13.4] The sidebar group heading for a chat: "Pinned" when pinned, else `dayGroup`. */
export function chatGroup(chat: { updatedAt: number; pinnedAt?: number | null }, now: number = Date.now()): string {
  if (chat.pinnedAt != null) return CHAT_GROUP_WORDS.pinned;
  return dayGroup(chat.updatedAt, now);
}
