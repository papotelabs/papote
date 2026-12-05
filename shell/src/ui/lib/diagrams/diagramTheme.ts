// The app's colours and font as a drawing needs them, read from the theme's tokens as drawn now.
// The shell's Mermaid uses it, and a plugin's render frame is sent it with each draw (`theme`), so
// a drawing matches the page and is drawn again when the theme changes.

export interface DiagramTheme {
  [name: string]: string | boolean;
  dark: boolean;
  font: string;
  surface: string;
  surface2: string;
  text: string;
  muted: string;
  border: string;
  accent: string;
  accentSoft: string;
}

/** A token of the theme (`--surface`) as drawn now; `fallback` when unset. */
function token(style: CSSStyleDeclaration, name: string, fallback: string): string {
  const value = style.getPropertyValue(name).trim();
  return value === "" ? fallback : value;
}

export function diagramTheme(): DiagramTheme {
  const root = getComputedStyle(document.documentElement);
  const dark = root.colorScheme === "dark";
  return {
    dark,
    font: getComputedStyle(document.body).fontFamily || "system-ui, sans-serif",
    surface: token(root, "--surface", dark ? "#211f1c" : "#ffffff"),
    surface2: token(root, "--surface-2", dark ? "#2a2824" : "#f2efe9"),
    text: token(root, "--text", dark ? "#ece8e1" : "#1f1d1a"),
    muted: token(root, "--muted", dark ? "#a39d93" : "#6b665e"),
    border: token(root, "--border-strong", dark ? "#4f4b44" : "#c9c2b6"),
    accent: token(root, "--accent-text", dark ? "#e4dbf0" : "#3d32a8"),
    accentSoft: token(root, "--accent-soft", dark ? "#332c40" : "#efeaf4"),
  };
}
