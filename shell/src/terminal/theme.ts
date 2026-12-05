// The terminal's colours (wiki: Terminal widget, "Look"): xterm's theme built from the `--term-*`
// tokens of base.css, each defaulting to the log's (`--log-*`), so the two widgets share one
// palette per theme. Read from the widget's computed style, and read again when the theme
// switches; no colour is written here.

import type { ITheme } from "@xterm/xterm";
import { createEffect, on, onCleanup } from "solid-js";
import type { FindColours } from "./find";

/** xterm's names of the sixteen ANSI colours, in order 0 to 15. */
const ANSI = [
  "black", "red", "green", "yellow", "blue", "magenta", "cyan", "white",
  "brightBlack", "brightRed", "brightGreen", "brightYellow", "brightBlue", "brightMagenta", "brightCyan", "brightWhite",
] as const satisfies readonly (keyof ITheme)[];

/** The tokens the theme reads, without their `--`. */
export const TERM_TOKENS = ["term-bg", "term-fg", "term-cursor", "term-selection", "term-ruler-border", ...ANSI.map((_, i) => `term-ansi-${i}`)] as const;

/** WCAG AA for text, asked of xterm for every cell it draws. */
export const TERM_MIN_CONTRAST = 4.5;

/**
 * xterm's theme from `read` (a token's value; `""` when absent). An absent token is left out, so
 * xterm keeps its own for that colour rather than drawing an empty one.
 */
export function terminalTheme(read: (token: string) => string): ITheme {
  const theme: ITheme = {};
  const put = (key: keyof Omit<ITheme, "extendedAnsi">, token: string) => {
    const v = read(token).trim();
    if (v !== "") theme[key] = v;
  };
  put("background", "term-bg");
  put("foreground", "term-fg");
  put("cursor", "term-cursor");
  put("cursorAccent", "term-bg");
  put("selectionBackground", "term-selection");
  put("selectionInactiveBackground", "term-selection");
  put("overviewRulerBorder", "term-ruler-border");
  ANSI.forEach((key, i) => { put(key, `term-ansi-${i}`); });
  return theme;
}

/** A reader of tokens off `el`'s computed style. */
export function tokensOf(el: Element): (token: string) => string {
  const style = getComputedStyle(el);
  return (token) => style.getPropertyValue(`--${token}`);
}

/** Find's colours (find.ts), off the `--term-find*` tokens, `#RRGGBB` in both themes; the current match's ruler mark is the cursor's. */
export function findColours(read: (token: string) => string): FindColours {
  const current = read("term-find-cur").trim();
  return { match: read("term-find").trim(), current, ruler: current, currentRuler: read("term-cursor").trim() };
}

/**
 * Calls `redraw` after each switch of `mode`, once the page draws the new theme. The theme's
 * signal moves before `<html data-theme>` does (state/theme.ts's setThemeChoice), and Solid runs
 * effects within the write, so tokens read in the effect itself are still the old palette's: the
 * read waits for a microtask, after the switch has set the attribute. Switches within one task
 * read once. Call within the widget's owner; its cleanup ends the following.
 */
export function onThemeSwitch(mode: () => unknown, redraw: () => void): void {
  let pending = false;
  let live = true;
  onCleanup(() => { live = false; });
  createEffect(on(mode, () => {
    if (pending) return;
    pending = true;
    queueMicrotask(() => {
      pending = false;
      if (live) redraw();
    });
  }, { defer: true }));
}
