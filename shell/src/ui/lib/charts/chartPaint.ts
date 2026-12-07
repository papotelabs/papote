// The colours of a chart, as the page's theme gives them (wiki: UI lib gaps › Charts). A series'
// colour is a palette index (the categorical palette of the plugin contract, by theme mode) or a
// tone (a token of the page), so a chart follows light and dark with the rest of the shell and no
// view sends a colour of its own.

import { chartColor, type ChartColor, type Tone } from "@papote/plugin";

/** A tone as a chart colour: the page's own tokens, which change with the theme. */
export const TONE_PAINT: Record<Tone, string> = {
  neutral: "var(--muted)",
  primary: "var(--core)",
  success: "var(--run)",
  warning: "var(--review)",
  danger: "var(--need)",
};

/** The paint of `color` in `mode`: a palette colour, or a token. */
export function paintOf(color: ChartColor, mode: "light" | "dark"): string {
  return typeof color === "number" ? chartColor(mode, color) : TONE_PAINT[color];
}
