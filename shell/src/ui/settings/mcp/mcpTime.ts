// When a link was last checked, as the MCP servers page says it: the time of day today ("10:42"),
// else the day ("2 Dec"), in the browser's locale by `Intl`.

/** `at` as a time today, or as a day before. */
export function formatTime(at: number, now: number = Date.now()): string {
  const day = new Date(at);
  const today = new Date(now);
  const sameDay = day.getFullYear() === today.getFullYear() && day.getMonth() === today.getMonth() && day.getDate() === today.getDate();
  return sameDay ? day.toLocaleTimeString(undefined, { hour: "2-digit", minute: "2-digit" }) : day.toLocaleDateString(undefined, { day: "numeric", month: "short" });
}
