// The app's colours and font, as the shell sends them with each draw: the Diagrams plugin's checked
// reading (each value refused if it could carry markup or a `url(`), plus the tones a `ui` mockup's
// components are drawn in, which the shell does not send.

import { themeOf as diagramTheme, type Theme as DiagramTheme } from "../../diagrams/frame/theme.ts";

export interface Theme extends DiagramTheme {
  success: string;
  warning: string;
  danger: string;
  /** Text on the accent's fill (a primary button). */
  onAccent: string;
}

export function themeOf(value: Record<string, unknown> | undefined): Theme {
  const base = diagramTheme(value);
  return base.dark
    ? { ...base, success: "#7cc79a", warning: "#e0b45c", danger: "#ef8a80", onAccent: "#1f1d1a" }
    : { ...base, success: "#2f7d4f", warning: "#9a6408", danger: "#b3261e", onAccent: "#ffffff" };
}
