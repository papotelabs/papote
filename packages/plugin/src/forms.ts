// The forms family (wiki: UI lib gaps › Forms): `ui-slider`, `ui-range-slider`, `ui-number-field`,
// `ui-combobox`, `ui-multi-picker`, `ui-tag-input`, `ui-kv-editor` and `ui-icon-picker`, with the
// `hint` and `error` text a field may carry and the one icon catalogue. A view sends data (a value,
// options, entries), never nodes: the shell owns what is typed or moved, shows it at once and then
// sends the event. Their entries in `ComponentProps`, `ComponentEvents` and `COMPONENTS` are in
// components.ts, componentEvents.ts and componentSpecs.ts.

import type { ChoiceOption } from "./choices.js";
import { LUCIDE_ICON_NAMES } from "./lucideNames.js";

/**
 * The icons a picker shows first, in this order: the common ones, which the shell draws at once
 * (the rest of the library comes in its own chunk). Each is a current Lucide name.
 */
export const COMMON_ICONS = [
  "layout-dashboard", "kanban", "house", "square-check", "file-text", "file-code", "book-open", "image", "bell", "globe",
  "brain", "bot", "coins", "eye", "key", "palette", "package", "wrench", "monitor", "play",
  "folder", "search", "settings", "clock", "camera", "link", "message-square", "share-2", "plug", "puzzle",
  "zap", "lock", "shield-check", "flask-conical", "hard-drive", "git-branch", "square-terminal", "terminal", "server", "cloud",
  "database", "container", "code",
] as const;

/** A name of {@link ICON_CATALOGUE}: a current Lucide name. */
export type CatalogueIcon = (typeof COMMON_ICONS)[number] | (typeof LUCIDE_ICON_NAMES)[number];

/** The common icons first, then every other name of the library, each once. */
function catalogue(): readonly CatalogueIcon[] {
  const common = new Set<string>(COMMON_ICONS);
  return [...COMMON_ICONS, ...LUCIDE_ICON_NAMES.filter((name) => !common.has(name))];
}

/**
 * The icons a view may offer for the person to choose among (a dashboard's, a terminal profile's):
 * the whole Lucide library, as names the shell draws, {@link COMMON_ICONS} first. A `ui-icon-picker`
 * with no `icons` offers all of them with a search field. The core and the contract take any
 * name, Lucide's older names too: this is what a picker offers. A view that does not import it
 * does not carry it (the package has no side effects).
 */
export const ICON_CATALOGUE: readonly CatalogueIcon[] = /* @__PURE__ */ catalogue();

/** Whether `name` is in {@link ICON_CATALOGUE}. */
export function isCatalogueIcon(name: unknown): name is CatalogueIcon {
  return typeof name === "string" && (ICON_CATALOGUE as readonly string[]).includes(name);
}

/** At most this many tags, entries or chosen values of one field are read. */
export const FORM_MAX_ITEMS = 200;
/** At most this many characters of a tag, a name, a value or a field's `hint` or `error` are kept. */
export const FORM_TEXT_MAX = 4096;

/**
 * The text under a field: `hint` says what to type (grey); `error` says what is wrong with it (in
 * the danger colour, read out when it appears). When both are given only the error is drawn. Both
 * are plain text, named by the field (`aria-describedby`); an `error` also marks it invalid.
 */
export interface FieldNotes {
  hint?: string;
  error?: string;
}

/**
 * A number on a track, moved by dragging or by the arrow keys, Home, End and Page Up and Down.
 * `label` is its accessible name and is required. `valueText` is what the reading shows beside it
 * (`40 %`; the number when absent). The shell shows the new value at once; `input` follows the
 * thumb while it moves (at most every 100 ms, only when the view listens) and `change` comes when
 * it is let go or a key moved it. `min` 0, `max` 100 and `step` 1 when absent.
 */
export interface SliderProps extends FieldNotes {
  label: string;
  value?: number;
  min?: number;
  max?: number;
  step?: number;
  disabled?: boolean;
  valueText?: string;
}

/** `input`: the thumb moved; `change`: it was let go, or a key moved it. */
export interface SliderEvents {
  input: { value: number };
  change: { value: number };
}

/**
 * Two thumbs on one track: a `low` and a `high` with `low` never past `high`. Props as a slider's;
 * `lowLabel` and `highLabel` are the thumbs' accessible names (`Minimum`, `Maximum`; they follow
 * `label` when absent). Events carry both.
 */
export interface RangeSliderProps extends FieldNotes {
  label: string;
  low?: number;
  high?: number;
  min?: number;
  max?: number;
  step?: number;
  disabled?: boolean;
  valueText?: string;
  lowLabel?: string;
  highLabel?: string;
}

/** As a slider's, with both ends. */
export interface RangeSliderEvents {
  input: { low: number; high: number };
  change: { low: number; high: number };
}

/**
 * A field for a number: typed, or stepped with ↑ ↓. `value` is the number, `null` or absent for
 * an empty field. The text is kept as typed until the person leaves the field or presses Enter,
 * then it is read, kept within `min` and `max` and sent as `change` (`null` when empty or not a
 * number; the view sets `value` back to what it keeps). `unit` is drawn after the field (`px`).
 */
export interface NumberFieldProps extends FieldNotes {
  label: string;
  labelHidden?: boolean;
  value?: number | null;
  min?: number;
  max?: number;
  step?: number;
  placeholder?: string;
  unit?: string;
  disabled?: boolean;
}

/** `change`: the number committed, or `null` for an empty field. */
export interface NumberFieldEvents {
  change: { value: number | null };
}

/** An option of a `ui-combobox`: `value` is what goes in the field. */
export interface ComboOption {
  value: string;
  label?: string;
  detail?: string;
  icon?: string;
}

/**
 * A text field with a list of options under it that narrows as the person types (a folder among
 * the folders in use). The text is free: an option fills the field, it does not limit it. The shell
 * owns the value and the list: `input` is sent as for a `ui-text-field` (with a `seq`), also when
 * an option is chosen (the field then holds its `value`), followed by `change`; `submit` on Enter
 * with no option active. The list opens when the field is focused or pressed, and on ↓; at most
 * 500 options. `label` is required; `labelHidden` makes it the accessible name only.
 */
export interface ComboboxProps extends FieldNotes {
  label: string;
  labelHidden?: boolean;
  value?: string;
  options: ComboOption[];
  placeholder?: string;
  disabled?: boolean;
  maxLength?: number;
  autoFocus?: boolean;
}

/** `input`, `submit` as a text field's; `change`: an option was chosen. */
export interface ComboboxEvents {
  input: { value: string };
  submit: { value: string };
  change: { value: string };
}

/**
 * Several choices from a list, with a filter (a set of folders, services, branches): a chip showing
 * how many are chosen opens a popover with a filter field and a check list. `value` holds the chosen
 * option values; choosing shows the change at once and sends `change` with the whole list, in the
 * options' order. `label` is the chip's and the list's accessible name; `placeholder` is what the
 * chip says when none is chosen; `filterLabel` the filter's name; `summary` the chip's text for a
 * choice (`{count} chosen`; `{count}` is filled in; when absent the labels, then a count). At most
 * 500 options.
 */
export interface MultiPickerProps extends FieldNotes {
  label: string;
  value?: string[];
  options: ChoiceOption[];
  placeholder?: string;
  filterLabel?: string;
  summary?: string;
  disabled?: boolean;
  width?: number;
}

/** `change`: the chosen values. */
export interface MultiPickerEvents {
  change: { values: string[] };
}

/**
 * A field that holds a list of short texts as chips (labels, extensions, hosts): Enter or a comma
 * adds what is typed, Backspace in an empty field removes the last, each chip has a remove button.
 * An empty or repeated tag is not added. `value` is the tags; the shell shows a change at once and
 * sends `change` with the whole list. `removeLabel` is a remove button's accessible name, with
 * `{tag}` filled in (`Remove {tag}`). `maxTags` caps the list (200 at most).
 */
export interface TagInputProps extends FieldNotes {
  label: string;
  value?: string[];
  placeholder?: string;
  removeLabel?: string;
  maxTags?: number;
  maxLength?: number;
  disabled?: boolean;
}

/** `change`: the tags. */
export interface TagInputEvents {
  change: { values: string[] };
}

/** One name and value of a `ui-kv-editor`. */
export interface KvEntry {
  name: string;
  value: string;
}

/**
 * Names and values to edit as rows, with a button that adds a row and one that removes each (an
 * environment, a header list). The shell keeps the rows as typed, an empty one included, and sends
 * `change` with all of them at each edit; the view checks them (an empty or repeated name) and says
 * what is wrong in `error`. `label` is required. The words of the buttons and fields come from
 * the view: `nameLabel` and `valueLabel` (the fields' accessible names and placeholders),
 * `addLabel`, and `removeLabel` with `{name}` filled in (and `removeUnnamedLabel` for a row with no
 * name yet). At most 200 rows.
 */
export interface KvEditorProps extends FieldNotes {
  label: string;
  entries?: KvEntry[];
  nameLabel?: string;
  valueLabel?: string;
  addLabel?: string;
  removeLabel?: string;
  removeUnnamedLabel?: string;
  disabled?: boolean;
}

/** `change`: every row, in order. */
export interface KvEditorEvents {
  change: { entries: KvEntry[] };
}

/**
 * A grid of icons to choose one from. `icons` are Lucide names the shell draws; the whole
 * {@link ICON_CATALOGUE} when absent, which the shell supplies with a search field (by name, label
 * and Lucide's tags) and a scrolling grid. A list longer than a few rows gets them too. `value` is
 * the chosen name, kept in the grid even when it is not among `icons` (an icon a file edited by
 * hand names), and shown on opening. `labels` maps a name to its accessible name and tooltip, in
 * the view's language; the name itself when absent.
 */
export interface IconPickerProps extends FieldNotes {
  label: string;
  value?: string;
  icons?: string[];
  labels?: Record<string, string>;
  disabled?: boolean;
}

/** `change`: the icon chosen. */
export interface IconPickerEvents {
  change: { value: string };
}
