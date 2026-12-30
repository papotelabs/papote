// Small pure helpers the views share: ordering, costs, times, state labels.

import type { Block } from "@bindings/Block";
import type { Conversation } from "@bindings/Conversation";
import type { ConversationState } from "@bindings/ConversationState";
import { formats, type Formats } from "@papote/plugin";
import { compareText } from "./compare";
import { currentLocale } from "./locale";
import { tt } from "./turnStrings";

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

const made = new Map<string, Formats>();

/** The plugin toolkit's formatters for `locale` (by default the one the views are told): the shell and the plugins write times alike. */
function formatsOf(locale?: string): Formats {
  const loc = locale ?? currentLocale();
  const known = made.get(loc);
  if (known) return known;
  const f = formats(loc);
  made.set(loc, f);
  return f;
}

/** A time of day in the locale's short form: `9:46 PM`, `21:46`. */
export function formatTime(ms: number, locale?: string): string {
  return formatsOf(locale).time(ms);
}

/** A whole hour of the day as `formatTime` writes a time: `10:00 PM`, `22:00`. */
export function formatHour(hour: number, locale?: string): string {
  return formatTime(new Date(2000, 0, 1, hour).getTime(), locale);
}

const withSeconds = new Map<string, Intl.DateTimeFormat>();

/**
 * A time of day with seconds, the locale's medium form (the Activity pane, the log's time column):
 * `9:46:08 PM`, `21:46:08`. One formatter per locale, kept: a log writes one per drawn line.
 */
export function formatTimeSeconds(ms: number, locale?: string): string {
  const loc = locale ?? currentLocale();
  let f = withSeconds.get(loc);
  if (!f) {
    f = new Intl.DateTimeFormat(loc, { timeStyle: "medium" });
    withSeconds.set(loc, f);
  }
  return f.format(ms);
}

/**
 * How long ago, as the conversation list and the bell say it: `now`, `33 min. ago`, `2 hr. ago`
 * under a day; older, the day (`26 Dec`), or with `underDay` (a list under day headings) the time.
 */
export function formatWhen(ms: number, now: number = Date.now(), locale?: string, underDay = false): string {
  if (now - ms < 86_400_000) return formatsOf(locale).ago(ms, now);
  return underDay ? formatTime(ms, locale) : new Date(ms).toLocaleDateString(locale, { day: "numeric", month: "short" });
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
  interrupted: { mark: "↯", text: "Interrupted" },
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

/** The core's own tools' owner, in tool names (`papote.ask`). */
const CORE_TOOLS = "papote";

/**
 * A tool as the person reads it: its owner's name, then the tool in words (`typescript.definition`
 * → "TypeScript · definition"). The owner is "Papote" for the core's tools, else its display name as
 * `nameOf` gives it (the workspace's plugin, a linked MCP server); unknown, its id with the first
 * letter up (`demo.roll_dice` → "Demo · roll dice"). A name with no owner part stays as it is; the
 * raw id goes in a tooltip beside it.
 */
export function toolWords(name: string, nameOf: (owner: string) => string | undefined = () => undefined): string {
  const dotted = toolName(name);
  const dot = dotted.indexOf(".");
  if (dot <= 0 || dot === dotted.length - 1) return dotted;
  const owner = dotted.slice(0, dot);
  const tool = dotted.slice(dot + 1).replaceAll(/[-_.]+/g, " ").trim();
  return tt("tool.words", { plugin: ownerWords(owner, nameOf), tool });
}

function ownerWords(owner: string, nameOf: (owner: string) => string | undefined): string {
  if (owner === CORE_TOOLS) return tt("tool.core");
  const named = nameOf(owner)?.trim();
  if (named) return named;
  const words = owner.replaceAll(/[-_]+/g, " ");
  return `${words.charAt(0).toUpperCase()}${words.slice(1)}`;
}
