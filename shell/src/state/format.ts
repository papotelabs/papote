// Small pure helpers the views share: ordering, costs, times, state labels.

import type { Block } from "@bindings/Block";
import type { Conversation } from "@bindings/Conversation";
import type { ConversationState } from "@bindings/ConversationState";
import { compareText } from "./compare";

/** The time-sortable part of a prefixed id (`m_01J…` → `01J…`). Ids of any kind compare by it. */
export function ulidOf(id: string): string {
  const i = id.indexOf("_");
  return i < 0 ? id : id.slice(i + 1);
}

export type TimelineItem = `m:${string}` | `k:${string}`;

/** Messages and cards in one order, by the time their ids carry. */
export function timeline(messageIds: readonly string[], cardIds: readonly string[]): TimelineItem[] {
  const items: { key: TimelineItem; ulid: string }[] = [
    ...messageIds.map((id) => ({ key: `m:${id}` as const, ulid: ulidOf(id) })),
    ...cardIds.map((id) => ({ key: `k:${id}` as const, ulid: ulidOf(id) })),
  ];
  items.sort((a, b) => compareText(a.ulid, b.ulid));
  return items.map((i) => i.key);
}

/** Millionths of a US dollar, for the person: `$0.21`, `$0.004`, `$0.00`. */
export function formatCost(micros: number): string {
  const dollars = micros / 1_000_000;
  if (dollars > 0 && dollars < 0.01) return `$${dollars.toFixed(3)}`;
  return `$${dollars.toFixed(2)}`;
}

/** A count of tokens, short: 950, 12.3k, 184k, 1.2M. */
export function formatTokens(n: number): string {
  if (n < 1000) return String(n);
  if (n < 10_000) return `${(n / 1000).toFixed(1).replace(/\.0$/, "")}k`;
  if (n < 1_000_000) return `${Math.round(n / 1000)}k`;
  return `${(n / 1_000_000).toFixed(1).replace(/\.0$/, "")}M`;
}

/** A time spent as a counting clock, minutes and seconds: `0:07`, `0:23`, `1:05`, `12:00`. */
export function formatClock(ms: number): string {
  const seconds = Math.max(0, Math.floor(ms / 1000));
  return `${String(Math.floor(seconds / 60))}:${String(seconds % 60).padStart(2, "0")}`;
}

/** `now`, `5 min`, `2 h`, then a date: as the conversation list shows times. */
export function formatWhen(ms: number, now: number = Date.now()): string {
  const s = Math.max(0, Math.round((now - ms) / 1000));
  if (s < 60) return "now";
  if (s < 3600) return `${Math.floor(s / 60)} min`;
  if (s < 86400) return `${Math.floor(s / 3600)} h`;
  return new Date(ms).toLocaleDateString(undefined, { day: "numeric", month: "short" });
}

/** A day as the store and install pages show it ("9 Nov 2026"), in `locale` (the active one by default). */
export function formatDay(ms: number, locale?: string): string {
  return new Date(ms).toLocaleDateString(locale, { dateStyle: "medium" });
}

/** The mark and words of a conversation's state, readable without colour. */
export const STATE_LABEL: Record<ConversationState, { mark: string; text: string }> = {
  "your-turn": { mark: "↩", text: "Your turn" },
  working: { mark: "◐", text: "Working" },
  "needs-you": { mark: "⏸", text: "Needs you" },
  done: { mark: "✓", text: "Done" },
  ended: { mark: "–", text: "Ended" },
};

/**
 * A working conversation that waits for a free process place (the workspace's limit on processes
 * at once is reached): its own mark, which stands still, and its words in place of Working's.
 */
export const PLACE_LABEL = { mark: "◌", text: "Waiting for a place" } as const;

/** Whether a conversation waits for a free process place: working, with nothing running for it. */
export function waitsForPlace(c: Pick<Conversation, "state" | "waitingForPlaceSince">): boolean {
  return c.state === "working" && c.waitingForPlaceSince !== undefined;
}

/** The text blocks of a message, joined: for a list's last-line preview. */
export function plainText(blocks: readonly Block[]): string {
  return blocks
    .map((b) => (b.type === "text" ? b.text : ""))
    .filter((t) => t !== "")
    .join("\n");
}

/** A dotted tool name as the person reads it (`papote__ask` on the wire → `papote.ask`). */
export function toolName(name: string): string {
  return name.replace("__", ".");
}
