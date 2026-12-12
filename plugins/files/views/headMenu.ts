// The box around the open file's header as the `shell.menu` place `files.editor` (plugin.json's
// `offer`; `ui-page-header` takes no `menu` itself): a right-click on it, or the wand the shell
// draws at its end, opens the place's prepared conversations ("Explain this file") with the facts
// `path` and `link` of the file shown. With no file shown, the box names no place, so no wand is
// drawn over an empty pane.

import { setProp, type ElementNode, type MutationRecord } from "@papote/plugin/view";
import { fileUri } from "./util.ts";

/** The place of the open file as a whole. */
export const FILE_PLACE = "files.editor";

/** The facts of `files.editor` for a workspace path. */
export const fileMenuContext = (path: string) => ({ path, link: fileUri(path) });

/** Keeps the header box's place and facts on the file shown, sending only a change. */
export class HeadMenu {
  private path: string | null = null;
  readonly row: ElementNode<"ui-stack">;

  constructor(row: ElementNode<"ui-stack">) {
    this.row = row;
  }

  /** The records that put the row on `path` (none when already there). */
  update(path: string | null): MutationRecord[] {
    if (path === this.path) return [];
    this.path = path;
    if (path === null) return [setProp(this.row, "menu", null), setProp(this.row, "menuContext", null)];
    return [setProp(this.row, "menu", FILE_PLACE), setProp(this.row, "menuContext", fileMenuContext(path))];
  }
}
