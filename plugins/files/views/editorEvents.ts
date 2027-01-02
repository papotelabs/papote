// What the file pane does on each event of its `ui-code-editor` (filePane.ts). An editor a redraw
// removed may still send events: each one that acts on the pane's state first checks that its node
// is the editor the pane holds (`host.live`).

import { command, toast, type ElementNode, type EventHandlers } from "@papote/plugin/view";
import type { AutoSave } from "./autoSave.ts";
import { nameOf } from "./address.ts";
import type { DiskSync } from "./diskSync.ts";
import type { EditorExtensions } from "./editorExtensions.ts";
import type { PaneHooks } from "./filePane.ts";
import type { Strings } from "./strings.ts";
import type { SaveRun } from "./paneSave.ts";
import { sentTitle } from "./sent.ts";
import type { Restorer } from "./viewState.ts";

/** What the editor's events need from the pane. */
export interface EditorHost {
  readonly hooks: PaneHooks;
  readonly sync: DiskSync;
  readonly extensions: EditorExtensions;
  readonly restorer: Restorer;
  readonly autoSave: AutoSave;
  strings(): Strings;
  /** Whether `node` is the editor the pane holds now. */
  live(node: ElementNode<"ui-code-editor">): boolean;
  /** The file shown. */
  current(): string | null;
  /** The save running (paneSave.ts). */
  readonly saves: SaveRun;
  /** Sets the unsaved mark of `path`; answers whether it changed. */
  setDirty(path: string, dirty: boolean): boolean;
  /** `path` opened `locked` (read-only); `why` says the reason, when there is one to tell the person. */
  lock(path: string, locked: boolean, why?: string): void;
  /** The editor refused `path`: it is binary or too large; the pane says so. */
  refuse(path: string, kind: "binary" | "too-large"): void;
  /**
   * The editor of `path`, a file `file.info` found gone from disk, loaded its kept buffer
   * (`failed` absent) or could not load it (the pane then says the file could not be opened).
   * Answers whether `path` was such a file.
   */
  missing?(path: string, failed?: string): boolean;
}

/**
 * Whether the file opened read-only because a line of it is too long for the editor to hold whole
 * (`editor.open`'s `readOnlyReason`, which the editor's `ready` passes on). Read from the event as
 * it came: an older shell does not send the field.
 */
function hasLongLine(ready: object): boolean {
  return (ready as { readOnlyReason?: unknown }).readOnlyReason === "long-line";
}

/** The handlers of the editor node `self()` showing `path`. */
export function editorEvents(host: EditorHost, path: string, self: () => ElementNode<"ui-code-editor">): EventHandlers<"ui-code-editor"> {
  const live = () => host.live(self());
  /** What this editor last said of its buffer (`dirty`): whether it differs from the disk. */
  let unsaved = false;
  return {
    save: () => host.saves.start(self(), path),
    navigate: ({ path: to, line }) => host.hooks.navigate(to, line),
    references: (found) => host.hooks.references(found),
    edits: (found) => host.hooks.edits(found),
    ready: (e) => {
      const { encoding, lines, mode, version } = e;
      if (live()) host.missing?.(path);
      if (live()) host.sync.ready(path, version);
      host.restorer.ready(path, lines, host.hooks.views.get(path), (step) => {
        if (live()) command(self(), step.name, step.args);
      });
      // Why it cannot be edited: the window mode's (its size over the setting) is the pane's words.
      let why: string | undefined;
      if (encoding !== "utf-8") why = host.strings().t("notUtf8", { encoding });
      else if (hasLongLine(e)) why = host.strings().t("longLine");
      host.lock(path, why !== undefined || mode === "window", why);
    },
    scroll: ({ first, top }) => host.hooks.views.scrolled(path, first, top),
    selection: ({ anchor, head }) => {
      host.hooks.views.selected(path, anchor, head);
      if (live()) host.hooks.cursor(path, head.line, head.col);
    },
    history: ({ direction }) => {
      if (live()) host.hooks.history(direction);
    },
    dirty: ({ dirty }) => {
      // Unsaved edits this view did not know of (the Files tab left before their delayed save ran,
      // then opened again) are saved after the delay, as edits just made. A mark already set stays
      // as it is: a save that was refused is not tried again until the next change.
      unsaved = dirty;
      if (host.setDirty(path, dirty) && dirty && live()) host.autoSave.changed(path);
    },
    change: () => {
      if (live()) host.autoSave.changed(path);
    },
    saved: ({ version }) => {
      // The editor says `dirty: false` before `saved` when the buffer is the text saved. Edits made
      // while the save ran leave it unsaved with no word (it was unsaved already; their `change`
      // may come later still): the mark stays, or the document would be closed with them, and
      // their own delayed save waits again, which the editor's going carries out (paneSave.ts).
      // Whether this ends the save running is paneSave.ts's (`saved`): not when another was asked
      // while it ran, which the editor runs next.
      if (!unsaved) host.setDirty(path, false);
      else if (live()) host.autoSave.changed(path);
      if (live()) host.sync.saved(path, version);
      if (!host.saves.auto) toast(host.strings().t("saved", { name: nameOf(path) }), { id: "files-saved", timeoutMs: 2000 });
      if (host.current() === path) host.saves.saved(unsaved);
    },
    conflict: ({ theirs }) => {
      if (!live()) return;
      host.sync.conflict(path, theirs);
      host.saves.done(false);
    },
    merged: (e) => {
      if (live()) host.sync.merged(path, e);
    },
    resolved: (e) => {
      if (live()) host.sync.resolved(path, e);
    },
    proposal: (e) => host.sync.proposal(e),
    error: ({ code, message }) => {
      if (host.current() !== path) return;
      if (live() && host.missing?.(path, message)) return;
      if (code === "binary" || code === "too-large") return host.refuse(path, code);
      // The save found the file deleted or moved: the strip says so and offers to write it back.
      if (code === "gone" && live()) host.sync.gone(path, true);
      if (host.saves.path !== path) return host.extensions.problem(path, nameOf(path), code, message);
      host.saves.done(false);
      toast(host.strings().t("saveFailed", { name: nameOf(path), reason: message }), { id: "files-save-failed", tone: "danger" });
    },
  };
}

/**
 * The handlers of the editor node `self()` showing the text sent of `key` (sent.ts): read-only and
 * no file, so nothing of the disk, the proposals or the extensions. Its place is kept as a file's;
 * `save` is heard so that Ctrl S does nothing (unheard, the widget would save); a failure to load
 * it is said in a toast.
 */
export function sentEvents(host: EditorHost, key: string, self: () => ElementNode<"ui-code-editor">): EventHandlers<"ui-code-editor"> {
  const live = () => host.live(self());
  return {
    save: () => undefined,
    ready: ({ lines }) => {
      host.restorer.ready(key, lines, host.hooks.views.get(key), (step) => {
        if (live()) command(self(), step.name, step.args);
      });
    },
    scroll: ({ first, top }) => host.hooks.views.scrolled(key, first, top),
    selection: ({ anchor, head }) => host.hooks.views.selected(key, anchor, head),
    history: ({ direction }) => {
      if (live()) host.hooks.history(direction);
    },
    error: ({ message }) => {
      const s = host.strings();
      if (host.current() === key) toast(s.t("openFailed", { path: sentTitle(key, s, true), reason: message }), { id: "files-sent", tone: "warning" });
    },
  };
}
