// The code editor's extension points (wiki: Code editor widget, "Extension points"; stage E4):
// what the widget asks the placing plugin's backend (`<source>.extend`, `<source>.live`), what
// that backend answers after calling its slot's contributors through `slot.call`, the items each
// slot's contributors give, and the manifest entry of a contribution to another plugin's slot.
// The widget never calls a contributor; the placing plugin (Files) owns the slots and relays.

import type { Tone, When } from "./contract.js";
import type { LineCol, TextChange } from "./editor.js";

/**
 * An entry of `contribute` for a `data` slot another plugin offers (`files.editor.diagnostics`,
 * `files.save.transform`): the core reads it when the owner calls the slot, leniently, so an
 * entry it cannot use is one of the answer's `errors` rather than a refused manifest.
 */
export interface SlotContribution {
  /** The handler on this plugin's backend; it gets `{ workspace, slot, args }`. */
  handler: string;
  /** Its name for the person, and in a `one` slot's choice. */
  id?: string;
  /** Higher first; 0 when left out. */
  priority?: number;
  /** Plugin ids this goes before, in a `chain`. */
  before?: string[];
  /** Plugin ids this goes after, in a `chain`. */
  after?: string[];
  /** Plugin ids that cannot fill the slot beside this one. */
  conflicts?: string[];
  /** On a slot with `by` (`language`): the values this serves; left out, every value. */
  for?: string[];
  /** Called with the editor's unsaved text too (decision 30); the add card says so. */
  live?: boolean;
  /** `setting` and `workspaceHas` are judged by the core; `file` and `context` are not served here. */
  when?: When;
}

/** The editor's slots, by the name after the owner's prefix (`files.editor.` + name). */
export const EDITOR_SLOT_NAMES = ["gutter", "diagnostics", "lens", "hover", "definition", "typeDefinition", "implementation", "references", "changes"] as const;
export type EditorSlotName = (typeof EDITOR_SLOT_NAMES)[number];

/** Slots asked on open, after a save, on `extend.refresh`, and live while typing. */
export const EDITOR_PUSHED_SLOTS = ["gutter", "diagnostics", "lens", "changes"] as const satisfies readonly EditorSlotName[];
/**
 * Slots asked at a place: on hover (300 ms), on Ctrl+click or F12 (definition), Ctrl+F12
 * (implementation), Shift+F12 (references), or the right-click menu (all of them, type definition too).
 */
export const EDITOR_PLACED_SLOTS = ["hover", "definition", "typeDefinition", "implementation", "references"] as const satisfies readonly EditorSlotName[];

/** One line of a {@link ActionCard}: a button that follows a `link` or asks the view to run a `handler`. */
export interface ActionCardEntry {
  label: string;
  icon?: string;
  link?: string;
  handler?: string;
  args?: Record<string, unknown>;
}

/**
 * A popover the shell draws from data: a `title`, a `text` under it (plain, never markup) and
 * entries that follow a link or send the editor's `action` event. At most 8 entries are drawn.
 */
export interface ActionCard {
  title: string;
  text?: string;
  items?: ActionCardEntry[];
}

/**
 * What a click on a gutter marker or a lens item does: a `link` (an in-app route or an `https:`
 * address) is followed by the shell. On a gutter marker, `card` opens a popover of data
 * ({@link ActionCard}) under it, and `handler` (a handler of the contributor) is sent to the view
 * as the editor's `action` event, since the core cannot call one contribution; a lens item runs
 * only a `link` for now. `popover` (a view of the contributor in a `ui-slot`) is drawn but not
 * run yet: `ui-slot` hosts only `shell.viewer`. Several markers on one line are drawn side by
 * side (three at most), each with its own action.
 */
export type EditorAction = { link: string } | { handler: string; args?: Record<string, unknown> } | { popover: string } | { card: ActionCard };

/** `files.editor.gutter`: a marker on `line` (1-based). `icon`: one of the shell's icon names. */
export interface GutterItem {
  line: number;
  icon: string;
  tone?: Tone;
  /** Its tooltip and accessible name. */
  title: string;
  action?: EditorAction;
}

export type DiagnosticSeverity = "error" | "warning" | "info" | "hint";

/** `files.editor.diagnostics`: underlined from `from` to `to`, a mark in the gutter, the message in the hover. */
export interface DiagnosticItem {
  from: LineCol;
  to: LineCol;
  severity: DiagnosticSeverity;
  message: string;
  /** Who says so (`rustc`, `eslint`); the plugin's name when left out. */
  source?: string;
  code?: string;
}

/** `files.editor.lens`: a line of actions above `line` ("▶ Run test"). */
export interface LensItem {
  line: number;
  items: { title: string; icon?: string; action?: EditorAction }[];
}

/**
 * `files.editor.changes`: a change bar in the gutter, against the file's saved version (git's HEAD).
 * `from` and `to` are 1-based inclusive line numbers of the current buffer. For `removed`,
 * `from === to` is the line after which lines were removed (0: before the first line), and
 * `count` how many lines were removed.
 */
export interface ChangeItem {
  kind: "added" | "modified" | "removed";
  from: number;
  to: number;
  count?: number;
  /** Its tooltip. */
  title?: string;
}

/** `files.editor.hover`: Markdown drawn without HTML; `range` the words it is about. */
export interface HoverItem {
  markdown: string;
  range?: { from: LineCol; to: LineCol };
}

/** `files.editor.definition`: where the symbol is defined. One: the event `navigate`; several: a list. */
export interface DefinitionItem {
  path: string;
  line: number;
  col?: number;
  title?: string;
}

/** `files.editor.type-definition` and `files.editor.implementation` give the same items as `definition`. */
export type TypeDefinitionItem = DefinitionItem;
export type ImplementationItem = DefinitionItem;

/** `files.editor.references`: a use of the symbol, the declaration included; `text` is the line's source (200 characters at most). */
export interface ReferenceItem {
  path: string;
  line: number;
  col?: number;
  text?: string;
}

/** Each slot's item, by name. */
export interface EditorSlotItems {
  gutter: GutterItem;
  diagnostics: DiagnosticItem;
  lens: LensItem;
  hover: HoverItem;
  definition: DefinitionItem;
  typeDefinition: TypeDefinitionItem;
  implementation: ImplementationItem;
  references: ReferenceItem;
  changes: ChangeItem;
}

/**
 * What a contributor's handler answers for an editor slot: its items, and the `rev` of the
 * buffer they were computed for (a live answer must carry the `rev` it was sent; the widget
 * drops one that is not the buffer's now).
 */
export interface EditorSlotAnswer<T = unknown> {
  items: T[];
  rev?: number;
}

/**
 * The `args` the owner passes a contributor (*proposed*): `path`, `language`, and
 * - saved text (`.extend`): `version`, and `rev` and `position` for the placed slots;
 * - live text (`.live`): `base`, `rev`, and `changes` since the rev `since` the contributor was
 *   last sent, or the whole `text` (the first time, after a reload, after a `resync`).
 */
export interface EditorSlotArgs {
  path: string;
  language?: string;
  version?: string;
  base?: string;
  rev?: number;
  position?: LineCol;
  since?: number;
  changes?: TextChange[];
  text?: string;
}

/**
 * `<source>.extend` (*proposed* shape): one slot's contributors about the **saved** text at
 * `version` (`slot` the full id). `position` for hover and definition, in the buffer at `rev`;
 * `dirty` says the buffer differs from `version`, so the backend may ask only the live
 * contributors, which know the text at `rev`.
 */
export interface EditorExtendParams {
  path: string;
  version: string;
  rev: number;
  slot: string;
  dirty: boolean;
  position?: LineCol;
}

/**
 * `<source>.live` (*proposed* shape): the unsaved text, for the live contributors of `slots`
 * (the pushed slots the node asked for). `changes` turn the text at rev `since` (the last rev
 * sent) into the text at `rev`; without `since`, `text` is the whole text. Not sent for a
 * read-only document, in window mode, or over `liveMaxKB`.
 */
export interface EditorLiveParams {
  path: string;
  base: string;
  rev: number;
  slots: string[];
  since?: number;
  changes?: TextChange[];
  text?: string;
}

/** One contribution's answer, as the backend relays it: `slot` the full id, `rev` as the contributor said. */
export interface EditorSlotResult {
  slot: string;
  plugin: string;
  /** The contribution's handler: two contributions of one plugin are kept apart. */
  contribution?: string;
  priority: number;
  rev?: number;
  items: unknown[];
}

/**
 * The answer of `.extend` and `.live`: each contribution's items, in priority order.
 * `resync: true` (`.live` only): the backend lost the text (a restart); the widget sends it whole.
 */
export interface EditorExtendResult {
  results: EditorSlotResult[];
  resync?: boolean;
}
