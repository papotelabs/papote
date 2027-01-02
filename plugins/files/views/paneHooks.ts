// What the file pane (filePane.ts) asks of the tab and of the address.

import type { KeptMap } from "@papote/plugin/view";
import type { Lines } from "./address.ts";
import type { ModeHints } from "./markdown.ts";
import type { Mode } from "./mode.ts";
import type { Strings } from "./strings.ts";
import type { ViewMemory } from "./viewState.ts";

/** What the pane needs from the tab. */
export interface PaneHooks {
  /** A file's marks changed: its unsaved edits, or its being read-only. */
  marksChanged(): void;
  /** The address named a folder: the tree reveals it. */
  folder(path: string): void;
  /** A link followed in a rendered document, to a workspace path (`anchor`: its decoded fragment). */
  link(path: string, anchor?: string): void;
  /** Go to definition in the editor: open `path` at `line`. */
  navigate(path: string, line?: number): void;
  /** Find references in the editor answered (even with none): the Search side shows `found`. */
  references(found: unknown): void;
  /** A rename or code action has edits to other files (the editor's `edits` event): editsApply.ts. */
  edits(found: unknown): void;
  /** The cursor of the file shown is at `line` (1-based) and `col` (0-based): Back and Forward keep it. */
  cursor(path: string, line: number, col: number): void;
  /** Alt Left or Alt Right in the editor, or the mouse's back or forward button over it. */
  history(direction: "back" | "forward"): void;
  /** The tab of `path` closes (its edits were dropped: nothing is asked). Absent: it stays open. */
  close?(path: string): void;
  /** `path` could not be opened, being no longer on disk: the Search side drops its results. */
  gone?(path: string): void;
  strings(): Strings;
  /** Where each open file's editor was, to bring a clean one back there (viewState.ts). */
  views: ViewMemory;
  /** The kept map of each Markdown or SVG file's mode (views/kept.ts); none: kept while the view runs. */
  modes?: KeptMap<Mode>;
}

/** What the address asks of the file shown. */
export interface Hints extends ModeHints {
  line?: Lines;
  find?: string;
}
