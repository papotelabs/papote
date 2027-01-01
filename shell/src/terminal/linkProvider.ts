// The terminal's links in xterm (wiki: Terminal widget, "Links"): the shell's own link provider,
// not xterm's web-links add-on, over the rows xterm draws (links.ts), and the handler of a
// program's OSC 8 links, held to the same rule. A hovered link is underlined and its target is the
// node's tooltip; Ctrl or Cmd click activates it: a URL is opened (the Browser tab when the
// workspace has it; with Shift too, the system browser), and both kinds are sent as the `link`
// event. A plain click is left to xterm, which selects.

import type { TerminalLinkEvent } from "@papote/plugin";
import type { IBufferRange, ILink, ILinkHandler, ILinkProvider } from "@xterm/xterm";
import { logUrlOf } from "../log/links";
import type { OpenResult } from "../state/external";
import { isLinkClick, linkTooltip, linksAtRow, terminalLinkEvent, type LinkBuffer } from "./links";
import { t } from "./strings";

/** What the links reach: the widget's props, its events, its polite region and its tooltip. */
export interface LinkRoute {
  /** The `links` prop: off, no link is found nor activated. */
  enabled(): boolean;
  /** The `cwd` prop: what a relative path resolves against; absent, no `resolved`. */
  cwd(): string | undefined;
  emit(name: string, payload: unknown): void;
  say(text: string): void;
  /** The node's tooltip: a link's target, or null when the pointer leaves it. */
  tooltip(text: string | null): void;
  /** The link under the pointer, or null when it leaves (the right-click menu's link items). */
  hovered?(link: TerminalLinkEvent | null): void;
  /** Opens a URL (log/open.ts): the Browser tab when the workspace has it; `system`, the system browser. */
  open(href: string, options?: { system?: boolean }): Promise<OpenResult>;
  mac: boolean;
  locale(): string | undefined;
}

/** Underlined when hovered; the arrow stays, since a plain click selects. */
const DECORATIONS = { pointerCursor: false, underline: true } as const;

/**
 * Sends `event`, and opens it first when it is a URL; a URL that does not open is said. `system`:
 * the system browser, past the Browser tab (Shift held with the link's Ctrl or Cmd click).
 */
export function activateLink(route: LinkRoute, event: TerminalLinkEvent, system = false): void {
  if (event.kind === "url") {
    void (system ? route.open(event.href, { system: true }) : route.open(event.href)).then((how) => { if (how === "failed" || how === "refused") route.say(t("term.link.failed")); });
  }
  route.emit("link", event);
}

/** The link provider of a terminal whose buffer is `buffer()` (the active one: normal or alternate). */
export function terminalLinkProvider(buffer: () => LinkBuffer, route: LinkRoute): ILinkProvider {
  return {
    provideLinks(row, callback) {
      if (!route.enabled()) { callback(undefined); return; }
      const links = linksAtRow(buffer(), row).map(({ span, start, end }): ILink => {
        const range: IBufferRange = { start, end };
        return {
          range,
          text: span.kind === "url" ? span.href : span.path,
          decorations: { ...DECORATIONS },
          activate(e) {
            if (route.enabled() && isLinkClick(e)) activateLink(route, terminalLinkEvent(span, start.y, route.cwd()), e.shiftKey);
          },
          hover() {
            const event = terminalLinkEvent(span, start.y, route.cwd());
            route.tooltip(linkTooltip(event, route.mac, route.locale()));
            route.hovered?.(event);
          },
          leave() { route.tooltip(null); route.hovered?.(null); },
        };
      });
      callback(links.length > 0 ? links : undefined);
    },
  };
}

/**
 * The handler of OSC 8 links: `https:`, or `http:` on a loopback host, as in the text; any other
 * address is neither shown as a target nor opened. Set always, so xterm's own (a `confirm` and a
 * new window) never runs.
 */
export function oscLinkHandler(route: LinkRoute): ILinkHandler {
  return {
    activate(e, uri, range) {
      const href = logUrlOf(uri);
      if (href !== null && route.enabled() && isLinkClick(e)) activateLink(route, { kind: "url", href, at: range.start.y }, e.shiftKey);
    },
    hover(_e, uri, range) {
      const href = logUrlOf(uri);
      if (href === null || !route.enabled()) return;
      const event: TerminalLinkEvent = { kind: "url", href, at: range.start.y };
      route.tooltip(linkTooltip(event, route.mac, route.locale()));
      route.hovered?.(event);
    },
    leave() { route.tooltip(null); route.hovered?.(null); },
    allowNonHttpProtocols: false,
  };
}
