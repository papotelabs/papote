// What a Settings address's fragment points at (wiki: URL format): `/settings/…#<anchor>` brings
// that part of the page into view and rings it, opening Advanced when it is inside. A view links
// to it as `papote:settings/plugins/<id>#setting-<key>`. Pure.
//
// - `setting-<key>`: one setting's row on a plugin's settings page;
// - `plugin-grants`: "What it may touch" on that page; `grant-program-<name>`: one program in it;
// - `program-<name>`: a program's row in "Programs in <workspace>" on a store page
//   (`/settings/marketplace/<id>`), and `detect-programs` its Detect again.
// Any other fragment rings the element of that id, or marked `data-anchor` with it.

/** The anchor of a setting's row on a plugin's settings page. */
export function settingAnchor(key: string): string {
  return `setting-${key}`;
}

/** The anchor of a granted program in "What it may touch". */
export function grantProgramAnchor(name: string): string {
  return `grant-program-${name}`;
}

/** The anchor of a program's row in a store page's "Programs in <workspace>". */
export function programAnchor(name: string): string {
  return `program-${name}`;
}

/** The anchor of Detect again on a store page. */
export const DETECT_ANCHOR = "detect-programs";

/** The Settings page's root, under which an anchor is looked for. */
export const SETTINGS_ROOT = "settings";

/** The selector of what `fragment` (decoded, no `#`) points at; null for none. */
export function anchorSelector(fragment: string, escape: (s: string) => string = CSS.escape): string | null {
  if (fragment === "") return null;
  const v = escape(fragment);
  return `[data-anchor="${v}"], [id="${v}"]`;
}
