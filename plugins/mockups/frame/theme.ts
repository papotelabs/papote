// The app's colours and font, as the shell sends them with each draw (`theme`), each value checked:
// a missing one, or one that could carry markup or a `url(`, takes the default. The HTML kind's
// picture (picture.ts) is drawn in them, plus the tones its stand-ins use, which the shell does not
// send. (The `ui` kind needs none: the shell draws its tree itself, with its own colours.)

/** The colours and font a drawing uses. */
export interface Theme {
  dark: boolean;
  font: string;
  surface: string;
  surface2: string;
  text: string;
  muted: string;
  border: string;
  accent: string;
  accentSoft: string;
  success: string;
  warning: string;
  danger: string;
  /** Text on the accent's fill (a primary button). */
  onAccent: string;
}

type Base = Omit<Theme, "success" | "warning" | "danger" | "onAccent">;

const LIGHT: Base = {
  dark: false, font: "system-ui, sans-serif", surface: "#ffffff", surface2: "#f2efe9", text: "#1f1d1a",
  muted: "#6b665e", border: "#c9c2b6", accent: "#3d32a8", accentSoft: "#efeaf4",
};
const DARK: Base = {
  dark: true, font: "system-ui, sans-serif", surface: "#211f1c", surface2: "#2a2824", text: "#ece8e1",
  muted: "#a39d93", border: "#4f4b44", accent: "#e4dbf0", accentSoft: "#332c40",
};

export function themeOf(value: Record<string, unknown> | undefined): Theme {
  const dark = value?.dark === true;
  const base = dark ? DARK : LIGHT;
  const pick = (key: Exclude<keyof Base, "dark">): string => {
    const v = value?.[key];
    return typeof v === "string" && v.length <= 200 && !/[<>"]|url\(/i.test(v) ? v : base[key];
  };
  const checked: Base = {
    dark,
    font: pick("font"), surface: pick("surface"), surface2: pick("surface2"), text: pick("text"),
    muted: pick("muted"), border: pick("border"), accent: pick("accent"), accentSoft: pick("accentSoft"),
  };
  return dark
    ? { ...checked, success: "#7cc79a", warning: "#e0b45c", danger: "#ef8a80", onAccent: "#1f1d1a" }
    : { ...checked, success: "#2f7d4f", warning: "#9a6408", danger: "#b3261e", onAccent: "#ffffff" };
}
