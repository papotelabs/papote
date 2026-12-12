// The app's colours and font as the shell sends them with each draw (`theme`), each value checked:
// a missing one, or one that could carry markup or a `url(`, takes the default.

import type { SaltTheme } from "./saltSvg.ts";

export interface Theme extends SaltTheme {
  dark: boolean;
}

const LIGHT: Theme = {
  dark: false, font: "system-ui, sans-serif", surface: "#ffffff", surface2: "#f2efe9", text: "#1f1d1a",
  muted: "#6b665e", border: "#c9c2b6", accent: "#3d32a8", accentSoft: "#efeaf4",
};
const DARK: Theme = {
  dark: true, font: "system-ui, sans-serif", surface: "#211f1c", surface2: "#2a2824", text: "#ece8e1",
  muted: "#a39d93", border: "#4f4b44", accent: "#e4dbf0", accentSoft: "#332c40",
};

export function themeOf(value: Record<string, unknown> | undefined): Theme {
  const dark = value?.dark === true;
  const base = dark ? DARK : LIGHT;
  const pick = (key: keyof SaltTheme): string => {
    const v = value?.[key];
    return typeof v === "string" && v.length <= 200 && !/[<>"]|url\(/i.test(v) ? v : base[key];
  };
  return {
    dark,
    font: pick("font"), surface: pick("surface"), surface2: pick("surface2"), text: pick("text"),
    muted: pick("muted"), border: pick("border"), accent: pick("accent"), accentSoft: pick("accentSoft"),
  };
}
