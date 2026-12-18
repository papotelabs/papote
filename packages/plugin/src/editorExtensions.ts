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
export const EDITOR_SLOT_NAMES = ["gutter", "diagnostics", "lens", "hover", "definition", "typeDefinition", "implementation", "references", "changes", "completion", "signature", "rename", "actions", "symbols", "highlights", "format", "inlayHints", "folding"] as const;
export type EditorSlotName = (typeof EDITOR_SLOT_NAMES)[number];

/** Slots asked on open, after a save, on `extend.refresh`, and live while typing. */
export const EDITOR_PUSHED_SLOTS = ["gutter", "diagnostics", "lens", "changes", "symbols", "inlayHints", "folding"] as const satisfies readonly EditorSlotName[];
/**
 * Slots asked at a place: on hover (300 ms), on Ctrl+click or F12 (definition), Ctrl+F12
 * (implementation), Shift+F12 (references), or the right-click menu (all of them, type definition too).
 * `completion` is asked as the person types (Ctrl+Space, an identifier character after a short
 * pause, a trigger character) and `signature` on `(` and `,` and Ctrl+Shift+Space, in an editable
 * document only. `rename` is asked on F2 or the menu's "Rename symbol" (first without `newName`,
 * to find the symbol, then with it) and `actions` on the cursor's rest (the lightbulb), Ctrl+. and
 * the menu's "Quick fix…" and "Refactor…"; both in an editable document only. `highlights` is
 * asked when the cursor rests (250 ms) on a word. `format` is asked on Shift+Alt+F (the document) and
 * Ctrl+K Ctrl+F or the menu's "Format selection" (the selection, as `range`), in an editable
 * document only.
 */
export const EDITOR_PLACED_SLOTS = ["hover", "definition", "typeDefinition", "implementation", "references", "completion", "signature", "rename", "actions", "highlights", "format"] as const satisfies readonly EditorSlotName[];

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

/** What kinds of completion item the shell draws an icon for. */
export const COMPLETION_KINDS = ["function", "method", "variable", "field", "property", "class", "interface", "enum", "enumMember", "constant", "module", "keyword", "snippet", "type", "text"] as const;
export type CompletionKind = (typeof COMPLETION_KINDS)[number];

/**
 * `files.editor.completion`: one proposal at the cursor. `insertText` (the `label` when left out)
 * replaces `range` (the word before the cursor when left out); with `snippet`, it uses
 * `${1:name}` and `$0` placeholders. `documentation` is Markdown drawn without HTML, in the side
 * panel. `filterText` is what the typed prefix is matched against (the `label` when left out);
 * proposals sort by `sortText`, else `label`. The slot's args carry `trigger`, the character
 * typed that opened it (`.`), when there was one.
 */
export interface CompletionItem {
  label: string;
  kind?: CompletionKind;
  detail?: string;
  documentation?: string;
  insertText?: string;
  snippet?: boolean;
  filterText?: string;
  sortText?: string;
  range?: { from: LineCol; to: LineCol };
}

/**
 * What `files.editor.completion` answers, as the widget reads it: `incomplete` says the list is
 * partial, so the widget asks again as the person keeps typing (otherwise it filters locally).
 */
export interface CompletionAnswer extends EditorSlotAnswer<CompletionItem> {
  incomplete?: boolean;
}

/**
 * `files.editor.signature`: one signature of the call the cursor is in. `parameters[].label` is
 * a text, or `[from, to]` offsets into the signature's `label`; `activeParameter` (0-based) is
 * the one drawn in bold.
 */
export interface SignatureItem {
  label: string;
  documentation?: string;
  parameters?: { label: string | [number, number]; documentation?: string }[];
  activeParameter?: number;
}

/** What `files.editor.signature` answers: `activeSignature` is the index of the one shown first. */
export interface SignatureAnswer extends EditorSlotAnswer<SignatureItem> {
  activeSignature?: number;
}

/**
 * Edits to one file, against its **current** text (for the file being edited, the live buffer the
 * contributor was sent): `changes` do not overlap, and `insert` replaces `from`..`to`. A change
 * is never a file rename: a contributor that has one leaves it out and answers `partial: true`.
 */
export interface FileEdit {
  /** The file, as Files names it (relative to the workspace folder). */
  path: string;
  changes: { from: LineCol; to: LineCol; insert: string }[];
}

/**
 * `files.editor.rename`, asked without `newName` (prepare): the symbol at the position and the
 * name it has now, which the inline input starts with. No item: nothing can be renamed there.
 */
export interface RenameTarget {
  range: { from: LineCol; to: LineCol };
  placeholder: string;
}

/**
 * `files.editor.rename`, asked with `newName`: the edits that rename the symbol, across files.
 * One item per contributor's answer is read (the best contributor's); the edits to the file being
 * edited go into its buffer as one undo step, the others reach the view in the `edits` event.
 */
export type RenameItem = RenameTarget | FileEdit;

/** What `files.editor.rename` answers with `newName`: `partial` says some changes (a file rename) were left out. */
export interface RenameAnswer extends EditorSlotAnswer<FileEdit> {
  partial?: boolean;
}

/** What kinds of action the lightbulb and Ctrl+. list; `only` asks for one. */
export const CODE_ACTION_KINDS = ["quickfix", "refactor", "source"] as const;
export type CodeActionKind = (typeof CODE_ACTION_KINDS)[number];

/**
 * `files.editor.actions`: one fix or refactoring offered for the `range` asked about. Choosing it
 * applies `edits` as a rename's are. `preferred` ones come first, then by contributor priority;
 * `diagnostic` is the problem a quick fix is for. The shell draws the lightbulb when there are
 * items for the cursor's line, and lists them under Ctrl+. (quick fixes first).
 */
export interface CodeActionItem {
  title: string;
  kind?: CodeActionKind;
  preferred?: boolean;
  diagnostic?: string;
  edits: FileEdit[];
}

/** What kinds of symbol the shell draws an icon for: LSP's symbol kinds, as lowercase camel names. */
export const SYMBOL_KINDS = ["file", "module", "namespace", "package", "class", "method", "property", "field", "constructor", "enum", "interface", "function", "variable", "constant", "string", "number", "boolean", "array", "object", "key", "null", "enumMember", "struct", "event", "operator", "typeParameter"] as const;
export type SymbolKind = (typeof SYMBOL_KINDS)[number];

/**
 * `files.editor.symbols` (pushed): one symbol of the file, nested (`children`). `range` is the
 * whole symbol, `selection` its name; the breadcrumbs, the outline and Go to symbol (Ctrl+Shift+O)
 * read them.
 */
export interface SymbolItem {
  name: string;
  kind: SymbolKind;
  detail?: string;
  range: { from: LineCol; to: LineCol };
  selection: { from: LineCol; to: LineCol };
  children?: SymbolItem[];
}

/**
 * `files.editor.highlights` (placed at the cursor): another occurrence of the symbol there, drawn
 * tinted; `kind` tells a read (`read`) from a write (`write`), `text` a plain match (the default).
 */
export interface HighlightItem {
  from: LineCol;
  to: LineCol;
  kind?: "text" | "read" | "write";
}

/**
 * `files.editor.format` (placed): one edit that formats the document, or the `range` asked about.
 * `from`..`to` is replaced by `insert`, against the text at the `rev` asked; the edits do not
 * overlap. None: nothing to format (or no formatter).
 */
export interface FormatItem {
  from: LineCol;
  to: LineCol;
  insert: string;
}

/** `files.editor.inlay-hints` (pushed; named `inlayHints` here): a small label drawn inline at `at`. */
export interface InlayHintItem {
  at: LineCol;
  label: string;
  /** `type`: after a name (`: string`); `parameter`: before an argument (`name:`). */
  kind?: "type" | "parameter";
  paddingLeft?: boolean;
  paddingRight?: boolean;
  /** Shown in the hover. */
  tooltip?: string;
}

/** What kinds of range a {@link FoldItem} can say it is (`imports` and `comment` fold with "fold all"). */
export type FoldKind = "comment" | "imports" | "region";

/**
 * `files.editor.folding` (pushed): lines `from` to `to` (1-based) that can be folded: the first
 * line stays drawn, the rest hides.
 */
export interface FoldItem {
  from: number;
  to: number;
  kind?: FoldKind;
}

/**
 * `files.symbols` (a data slot Files owns, asked by its handler `symbols.search { query, limit? }`
 * as the person types in Go to symbol in workspace, Ctrl+T): a symbol of any file. `line` is
 * 1-based, `col` 0-based UTF-16, `container` the symbol it is in.
 */
export interface WorkspaceSymbol {
  name: string;
  kind: SymbolKind;
  path: string;
  line: number;
  col?: number;
  container?: string;
}

/** What `symbols.search` answers: the merged symbols, and what the contributors that failed said. */
export interface WorkspaceSymbolAnswer {
  items: WorkspaceSymbol[];
  errors?: unknown[];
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
  completion: CompletionItem;
  signature: SignatureItem;
  /** Asked without `newName`: a {@link RenameTarget}; with it: a {@link FileEdit}. */
  rename: RenameItem;
  actions: CodeActionItem;
  symbols: SymbolItem;
  highlights: HighlightItem;
  format: FormatItem;
  inlayHints: InlayHintItem;
  folding: FoldItem;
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
  /** `completion` only: the character typed that opened it (`.`), when there was one. */
  trigger?: string;
  /** `rename` only: the new name. Left out, the slot says what can be renamed at `position` (prepare). */
  newName?: string;
  /** `actions`: the range the actions are about (the selection, or the cursor as an empty range). `format`: the selection to format, left out for the whole document. */
  range?: { from: LineCol; to: LineCol };
  /** `actions` only: the kind of action wanted; left out, all. */
  only?: CodeActionKind;
  /** `format` only: how the file is indented. */
  options?: FormatOptions;
}

/** `format` only: how the file is indented, from the editor's options. */
export interface FormatOptions {
  tabSize: number;
  insertSpaces: boolean;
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
