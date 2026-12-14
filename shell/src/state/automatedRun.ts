// A hidden automated run, opened in the panel (wiki: Automated notes, "Conversation links"): the
// words of its banner. Such a conversation carries `automation` in its header, is in no list and
// is read only: the panel draws its turn with no composer and no menu. Pure.

import type { Conversation } from "@bindings/Conversation";
import { cvt, titleOrUntitled } from "./conversationStrings";

/** What the core puts between the note's title and the run's time in a run's title (`run_title`). */
const TITLE_SEPARATOR = " · ";

/**
 * The note's title, from the title the core gave its run's conversation,
 * `<note title> · <day and time>`: what stands before the last separator; a title without one, whole.
 */
export function runNoteTitle(title: string): string {
  const cut = title.lastIndexOf(TITLE_SEPARATOR);
  return titleOrUntitled(cut < 0 ? title : title.slice(0, cut));
}

/** When a run started, as its banner says it ("13 Dec 07:30"), in `locale` (the active one by default). */
export function runDate(ms: number, locale?: string): string {
  const at = new Date(ms);
  const day = at.toLocaleDateString(locale, { day: "numeric", month: "short" });
  const time = at.toLocaleTimeString(locale, { hour: "2-digit", minute: "2-digit" });
  return `${day} ${time}`;
}

/** "Automated run of the note Markets on Dashboard, 13 Dec 07:30"; `plugin` is the plugin's display name. */
export function runBanner(conversation: Pick<Conversation, "title" | "createdAt">, plugin: string, locale?: string): string {
  return cvt("run.banner", { note: runNoteTitle(conversation.title), plugin, date: runDate(conversation.createdAt, locale) });
}
