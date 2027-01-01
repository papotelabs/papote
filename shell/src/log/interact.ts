// What a person's act on a log's text does (wiki: Log widget, "Links" and "Selection and copy"):
// a link found from its element and activated (a URL opened, log/open.ts, and reported, a path
// reported for the view to resolve), and the text a copy of one line takes. No Solid state.

import type { LogLinkEvent } from "@papote/plugin";
import type { LogBuffer } from "./buffer";
import { isAbsolutePath, resolveLogPath, type LinkSpan } from "./links";
import { lineLinks, segmentsOf } from "./LogRows";
import { openLogUrl } from "./open";
import { t } from "./strings";

/** The `link` event of `link`, on line `at` whose shown text is `text`; `cwd` resolves a relative path. */
export function linkEvent(link: LinkSpan, text: string, at: number, cwd: string): LogLinkEvent {
  const words = text.slice(link.from, link.to);
  if (link.kind === "url") return { kind: "url", href: link.href, text: words, at };
  const event: LogLinkEvent = { kind: "path", path: link.path, text: words, at };
  if (!isAbsolutePath(link.path)) {
    const resolved = resolveLogPath(link.path, cwd);
    if (resolved !== undefined) event.resolved = resolved;
  }
  if (link.line !== undefined) event.line = link.line;
  if (link.col !== undefined) event.col = link.col;
  return event;
}

/** The shown text of line `n` as drawn (escapes read or not). */
export function drawnText(buffer: LogBuffer, n: number, ansi: boolean): string {
  const line = buffer.line(n);
  if (!line) return "";
  return line.divider ? line.text : segmentsOf(line, ansi).map((s) => s.text).join("");
}

/** The link an element of a row stands for (`data-log-link` in a `data-line` row), and its line. */
export function linkOfElement(buffer: LogBuffer, el: Element, ansi: boolean): { n: number; link: LinkSpan } | null {
  const a = el.closest<HTMLElement>("[data-log-link]");
  const row = a?.closest<HTMLElement>("[data-line]");
  const n = Number(row?.dataset.line);
  const i = Number(a?.dataset.logLink);
  const line = buffer.line(n);
  if (!line || !Number.isInteger(i)) return null;
  const link = lineLinks(line, ansi)[i];
  return link ? { n, link } : null;
}

export interface LinkRoute {
  buffer: LogBuffer;
  ansi: boolean;
  cwd: string;
  emit: (name: string, payload: unknown) => void;
  say: (text: string) => void;
}

/** Activates `link` of line `n`: a URL opens (the Browser tab when the workspace has it, else the system browser); both are reported to the view. */
export function activateLink(route: LinkRoute, n: number, link: LinkSpan): void {
  const event = linkEvent(link, drawnText(route.buffer, n, route.ansi), n, route.cwd);
  if (link.kind === "url") {
    void openLogUrl(link.href).then((how) => { if (how === "failed" || how === "refused") route.say(t("say.linkFailed")); });
  }
  route.emit("link", event);
}

/** What Copy link takes: the address, or the path as written. */
export function linkText(link: LinkSpan): string {
  return link.kind === "url" ? link.href : link.path;
}
