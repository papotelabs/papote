// The diff view's contract (wiki: Code editor widget, "The diff view"): `ui-diff`, drawn by the
// shell on `@codemirror/merge`. Two sides, each a live document of the editor's store (by the
// `doc` a `ui-code-editor` of the same view opened) or a text the shell reads itself through the
// plugin's own `<source>.open` and `.read` with `args` (Git: `{ path, ref }`). The diff is
// computed in the shell; no text crosses the worker. Side `b`, when it shows the working-tree file,
// has the editor's IDE layer (hover, go to definition, references, diagnostics: see
// {@link DiffSide}'s `extensions`), drawn by the same code surface as `ui-code-editor`.

/* eslint-disable @typescript-eslint/no-generated-empty-object-type -- `Record<never, never>`: a
   command without arguments takes none, which is what `{}` means here. */

import type { CodeEditorCommands, CodeEditorEvents } from "./editor.js";
import type { LogCommands } from "./log.js";
import type { TerminalCommands } from "./terminal.js";
import type { SlotCommands } from "./slot.js";

/** One side of a diff: a live buffer, or a read-only text read through the plugin's handlers. */
export type DiffSide =
  | {
      /** The column's or the legend's heading ("Yours", "On disk", "HEAD"). */
      label: string;
      /** The `doc` of a document a `ui-code-editor` of this view opened; it must be in the store. */
      doc: string;
    }
  | {
      label: string;
      /**
       * A handler prefix of this plugin: the shell calls `<source>.open` with `args`, then
       * `<source>.read` with `args` and `version`, `from`, `to`, as the editor does. Read-only.
       */
      source: string;
      /** Passed to `.open` and `.read` (Files: `{ path }`; Git: `{ path, ref }`). */
      args?: Record<string, unknown>;
      /**
       * The IDE layer of a side that shows the working-tree file: the slots to ask, by full id
       * (`files.editor.hover`, `.definition`, `.type-definition`, `.implementation`, `.references`,
       * `.diagnostics`, `.gutter`, `.lens`; `.changes` adds nothing the diff does not show). Only side
       * `b` takes it, and only with `file`; a side showing another revision (a commit's blob) leaves
       * both out and gets its language only. The shell asks **Files'** backend (`editor.version`,
       * `editor.extend`), whichever plugin placed the diff, since only Files relays the
       * contributors of its slots; the answers are about the file as saved, so the side should
       * hold that text (the working copy as read). The same hover, Ctrl+click / F12 (definition),
       * Ctrl+F12 (implementation), Shift+F12 (references) and right-click items as the editor's;
       * found places come as the events `navigate` and `references`.
       */
      extensions?: string[];
      /** The working-tree file this side shows, as Files names it (`src/main.rs`); needed with `extensions`. */
      file?: string;
    };

/** `split`: side by side (wide); `inline`: one column, the removed lines above the added ones. */
export type DiffLayout = "split" | "inline";

/**
 * `view`: read-only; a side that is a `doc` follows the buffer as it changes. `resolve`: side `b`
 * must be a `doc`, editable (what is typed goes to the buffer, one undo history), and the change at
 * hand gets **Use a** and **Use b** (named by the sides' labels): Use a puts a's lines in b (the
 * buffer), Use b keeps b's (a's copy in the diff takes them); either way the hunk is settled and
 * goes. Side a is then a copy taken when the diff is drawn.
 */
export type DiffMode = "view" | "resolve";

/**
 * How `ui-diff` treats whitespace when it compares the lines, as git's options do (`git diff -b`,
 * `-w`, `--ignore-cr-at-eol`); the text shown is always the sides' own. `all`: every difference
 * counts; `ignore-cr-at-eol`: a carriage return before a line break does not; `ignore-change`: a
 * run of whitespace equals any other run, and whitespace at the end of a line is ignored;
 * `ignore-all`: whitespace is ignored wherever it stands.
 */
export type DiffWhitespace = "all" | "ignore-change" | "ignore-all" | "ignore-cr-at-eol";

/** The values of {@link DiffWhitespace}, in the order above. */
export const DIFF_WHITESPACE = ["all", "ignore-change", "ignore-all", "ignore-cr-at-eol"] as const satisfies readonly DiffWhitespace[];

/** The props of `ui-diff`. */
export interface DiffProps {
  /** Names the language (by its extension) and the region; passed to nothing. */
  path: string;
  /** As the editor's `language`. */
  language?: string;
  /**
   * Left out: `split` while the diff's own box is at least the `regular` width (48rem), `inline`
   * under it, following the box as it is resized.
   */
  layout?: DiffLayout;
  a: DiffSide;
  b: DiffSide;
  /** `view` when left out. */
  mode?: DiffMode;
  /**
   * `all` when left out. Lines that differ only in what the option ignores are not changes: no
   * hunk, no count. In `resolve` mode a hunk's Use a / Use b still copies the lines whole.
   */
  whitespace?: DiffWhitespace;
  /**
   * `true` when left out: a line longer than its column wraps, in both layouts, and in `split` the
   * two sides stay level (the line after a wrapped one starts at the same height on both).
   * `false`: lines are not wrapped and each side scrolls sideways.
   */
  wrap?: boolean;
  /**
   * `true` when left out: the component draws its own rows above the text, the sides' labels
   * (`split`) or legend (`inline`) and the bar "Change 2 of 3" with Previous and Next. `false`
   * hides both rows, for a view that draws them itself from the event `current` and the commands
   * `next-hunk` and `previous-hunk`; F7 and Shift F7 still move. Ignored in `resolve` mode, whose
   * bar holds **Use a** and **Use b**.
   */
  controls?: boolean;
  /**
   * `false` when left out: a bordered box 70 % of the window high (growing into a page that
   * fills). `true`: no border, and the diff takes the height its parent gives it, which must be a
   * column with a bounded height (a `ui-stack` of a page that fills, a splitter's pane). Either
   * way the text scrolls inside the diff, which draws only the lines in view.
   */
  fill?: boolean;
}

/** The events of `ui-diff`. */
export interface DiffEvents {
  /** The hunks shown, after the first diff and whenever their number changes. */
  hunks: { count: number };
  /**
   * Where the person is among the changes: `index` from 0 in b's order (-1: on none yet) and their
   * `count`. Sent after the first diff and whenever either changes (Previous, Next, a click on the
   * change map, the cursor moved into another change, a hunk settled), whatever `controls` is.
   */
  current: { index: number; count: number };
  /** A hunk settled by the person in `resolve` mode: `index` from 0, in b's order. */
  hunk: { index: number; action: "use-a" | "use-b" };
  /**
   * A side could not be shown: `too-large` (the pair over 2 MB), `binary`, `no-doc` (no such
   * document in the store), `bad-side`, `bad-answer`, or a handler's own code.
   */
  error: { code: string; message: string };
  /**
   * The IDE layer of side `b` found a place (Ctrl+click, F12, Ctrl+F12, the menu's type definition,
   * or one chosen in a list), as the editor's `navigate`: the view opens `path` there (Git: Files'
   * tab at that line).
   */
  navigate: CodeEditorEvents["navigate"];
  /** Shift+F12 or the menu's Find references answered, even with none; as the editor's `references`. */
  references: CodeEditorEvents["references"];
  /** A gutter marker whose action is a contributor's `handler` was pressed; as the editor's `action`. */
  action: CodeEditorEvents["action"];
  /** A rename or code action on side `b` has edits to other files; as the editor's `edits`. */
  edits: CodeEditorEvents["edits"];
}

/** The commands a view sends `ui-diff` (`view.command`). */
export interface DiffCommands {
  /** Moves the cursor to the next hunk and shows it (wraps to the first). */
  "next-hunk": Record<never, never>;
  "previous-hunk": Record<never, never>;
  /** `resolve` mode only: every hunk takes side `a`'s lines (in the buffer), or keeps `b`'s. */
  "use-all": { side: "a" | "b" };
}

export type DiffCommand = keyof DiffCommands;

/** The command names `ui-diff` takes; any other is refused with `bad-command`. */
export const DIFF_COMMANDS = ["next-hunk", "previous-hunk", "use-all"] as const satisfies readonly DiffCommand[];

/** The commands of the components that take them (`view.command`), by tag: the rich widgets, and `ui-slot`'s answer to its hosted view. */
export interface WidgetCommands {
  "ui-code-editor": CodeEditorCommands;
  "ui-diff": DiffCommands;
  "ui-log": LogCommands;
  "ui-terminal": TerminalCommands;
  "ui-slot": SlotCommands;
}

/** A tag whose node takes commands. */
export type CommandTag = keyof WidgetCommands;
