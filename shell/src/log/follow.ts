// Pure rules of the log's tail (wiki: Log widget, "Following the tail"), kept apart so tests reach them.

/** What the scroller measures. */
export interface ScrollMetrics {
  top: number;
  client: number;
  scrollHeight: number;
}

/**
 * Whether the newest line is in view, within one row: also true for a log that does not scroll
 * at all (or holds no line), where "scrolled back" has no meaning.
 */
export function atEnd(m: ScrollMetrics, rowHeight: number): boolean {
  return m.scrollHeight <= m.client || m.top + m.client >= m.scrollHeight - rowHeight;
}

/** The time column's formatter: 24-hour `HH:mm:ss` whatever the locale's habit (digits stay the locale's). */
export function clockFormat(locale: string): Intl.DateTimeFormat {
  return new Intl.DateTimeFormat(locale, { hour: "2-digit", minute: "2-digit", second: "2-digit", hourCycle: "h23" });
}
