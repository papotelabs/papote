// The options of the choice components (`ui-select`, `ui-segmented`, `ui-radio-group`,
// `ui-listbox`, with the list box's own props) and the props the file selectors share;
// re-exported by components.ts.

import type { Tone } from "./contract.js";

/** An option of a `ui-select`. */
export interface SelectOption {
  value: string;
  label: string;
  /** A second line of help, shown as the option's tooltip. */
  detail?: string;
}

/**
 * An option of a `ui-radio-group` or a `ui-listbox`: unlike a select's, drawn in full. `detail` is
 * a second line under the label (a radio's hint, a list item's note); `badge` a short mark after
 * the label (`default`, `Recommended`), in `badgeTone`; `icon` a Lucide name before it (a list
 * item's; a radio draws none). A list box's option also takes `trailing`, plain muted text at the
 * end of its row (`↑3 ↓1`, `2 days`), and `group`, the key of the {@link ListboxGroup} it is
 * listed under; a radio draws neither.
 */
export interface ChoiceOption {
  value: string;
  label: string;
  detail?: string;
  badge?: string;
  badgeTone?: Tone;
  icon?: string;
  disabled?: boolean;
  trailing?: string;
  group?: string;
  /** A list box's: a toggle button at the row's end, see {@link ChoiceToggle}; a radio draws none. */
  toggle?: ChoiceToggle;
}

/**
 * A list box option's toggle (a star, a pin): an icon button at the end of the row, apart from
 * choosing it. `label` is its accessible name (`Star main`); `icon` a Lucide name (`star` by
 * default), drawn filled while `pressed`. It shows on hover and focus, and always while pressed;
 * Tab from the focused row reaches it. A press sends the list box's `toggle` with the option's
 * `value` and the state asked for; the view sets `pressed` back. It works on a disabled option too.
 */
export interface ChoiceToggle {
  label: string;
  pressed: boolean;
  icon?: string;
}

/**
 * A heading of a `ui-listbox`, drawn before the first option of each run of options whose
 * `group` is its `key`: `label` (`Local branches`), and `trailing` at its end, plain (`5`,
 * `without a local one`). A run whose `group` no heading names is listed without one.
 */
export interface ListboxGroup {
  key: string;
  label: string;
  trailing?: string;
}

/**
 * A list of choices whose items carry an icon, a label and a `detail` (a workspace, a model, a
 * branch): inline, or in a `ui-popover` opened by a `ui-chip` with `caret`, as a picker. ↑ ↓
 * Home End and a typed letter move among the items; Enter, Space or a click chooses one: the shell
 * marks it at once and sends `change` (the view closes its popover). At most 500 options.
 * `mono`: the labels in the code font (branches, hashes). `check` `start`: the chosen item's check
 * in a leading column, where the other items show their `icon` (a lock, a globe); `end` (the
 * default): the check after the label, the icon before it. `groups`: the headings, see
 * {@link ListboxGroup}, at most 50.
 */
export interface ListboxProps {
  value?: string;
  options: ChoiceOption[];
  label: string;
  disabled?: boolean;
  mono?: boolean;
  check?: "start" | "end";
  groups?: ListboxGroup[];
}

/** What a file selector picks: a file, a folder, or either. */
export type PathMode = "file" | "folder" | "any";

/**
 * The props a file selector shares (wiki: File selector). `extensions` (`file` mode): lowercase,
 * without the dot, at most 20 of at most 16 characters; other files are dimmed. `writable`: the
 * pick must be where the plugin may write. `start`: where the dialog opens when `value` is empty
 * or not in scope. `value` and `start` at most 4,096 characters. Which folders are listed is
 * the plugin's own grant: the shell fills it in, no prop names it.
 */
export interface PathPicking {
  mode: PathMode;
  value?: string;
  extensions?: string[];
  writable?: boolean;
  start?: string;
}
