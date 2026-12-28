// Markdown in the Files tab: a `.md` file is shown as Text (the editor) or Rendered
// (`ui-markdown`), with a switch in the file pane's head. What decides the mode, the session's
// memory of it per file, and where a followed link leads.
//
// Rendered draws the file as saved, not the editor's buffer: `ui-code-editor` keeps its text in
// the shell and sends none of it to the view (packages/plugin/src/editor.ts, "none carries the
// document's text"), so the pane (filePane.ts) asks the backend for it and says when unsaved
// edits are not shown. Pure: no call, no node.

import { moved, within } from "./address.ts";
import type { Mode } from "./mode.ts";

/** The extensions shown Rendered or as Text, compared without case. */
export const MARKDOWN_EXTENSIONS: readonly string[] = ["md", "markdown"];

/** A Markdown file's mode until the person picks one. */
export const DEFAULT_MODE: Mode = "rendered";

/** Whether `path` is a Markdown file, by its extension. */
export function isMarkdown(path: string): boolean {
  const name = path.slice(path.lastIndexOf("/") + 1);
  const dot = name.lastIndexOf(".");
  return dot > 0 && MARKDOWN_EXTENSIONS.includes(name.slice(dot + 1).toLowerCase());
}

/** What the address asks of a file's mode: `view` itself, or lines and find, which need the text. */
export interface ModeHints {
  view?: Mode;
  line?: unknown;
  find?: string;
}

/** An SVG file's mode until the person picks one: its code (Preview is the other side). */
export const SVG_DEFAULT_MODE: Mode = "text";

/**
 * The mode a file opens in when neither the address nor the person chose one: Text for an SVG or a
 * text sent (`plain`), and for a Markdown file with nothing in it yet (`empty`: a new file, which
 * Rendered would show blank); Rendered for any other Markdown file.
 */
export const fallbackMode = (plain: boolean, empty: boolean): Mode => (plain || empty ? SVG_DEFAULT_MODE : DEFAULT_MODE);

/** The mode `path` opens in: the address's `view`, Text for lines or find, else the one remembered, else `fallback`. */
export function modeFor(hints: ModeHints, remembered: Mode | undefined, fallback: Mode = DEFAULT_MODE): Mode {
  if (hints.view) return hints.view;
  if (hints.line !== undefined || hints.find !== undefined) return "text";
  return remembered ?? fallback;
}

/** The mode of each Markdown file the person opened this session. */
export class ModeMemory {
  private readonly modes = new Map<string, Mode>();

  get(path: string): Mode | undefined {
    return this.modes.get(path);
  }

  set(path: string, mode: Mode): void {
    this.modes.set(path, mode);
  }

  /** A file or folder was renamed or moved: its files keep their modes under the new paths. */
  moved(from: string, to: string): void {
    for (const [path, mode] of [...this.modes]) {
      if (!within(path, from)) continue;
      this.modes.delete(path);
      this.modes.set(moved(path, from, to), mode);
    }
  }
}

/** What following a `ui-markdown` link does: nothing, or open a workspace path (a file or folder). */
export type LinkTarget = { kind: "none" } | { kind: "path"; path: string; anchor?: string };

/** Reads a `link` event's payload: a link without a workspace `path` leads nowhere. */
export function linkTarget(payload: unknown): LinkTarget {
  const p = typeof payload === "object" && payload !== null ? (payload as Record<string, unknown>) : {};
  if (typeof p.path !== "string") return { kind: "none" };
  const target: LinkTarget = { kind: "path", path: p.path };
  if (typeof p.anchor === "string" && p.anchor !== "") target.anchor = p.anchor;
  return target;
}
