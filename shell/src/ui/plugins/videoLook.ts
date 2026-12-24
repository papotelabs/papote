// `ui-video`'s look as Tailwind class lists, and the words it writes, by key (as imageLook.ts).

import { fill } from "../../state/catalog";

/** The widget's box: as wide as its content, never wider than its parent. */
export const VIDEO_BOX = "ui-video flex min-w-0 max-w-full flex-col items-start";

/** The quiet line while the clip comes, and the line in its place when it cannot be shown. */
export const VIDEO_NOTE = "p-2 text-sm text-muted [overflow-wrap:anywhere]";

const EN = {
  "loading": "Loading the video…",
  "failed": "{label} could not be shown. {message}",
} as const;

/** The text of `key`, its `{name}` placeholders filled from `values`. */
export function vt(key: keyof typeof EN, values: Record<string, string | number> = {}): string {
  return fill(EN[key], values);
}
