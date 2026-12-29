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
