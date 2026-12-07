// The navigation family (wiki: UI lib gaps › Navigation): `ui-breadcrumb`, `ui-toolbar` with its
// overflow menu, `ui-split-button` and `ui-picker`. A view sends data (entries, options), never
// nodes: the shell measures the room, moves what does not fit into a menu and draws the popovers.
// The `collapse` prop of `ui-tabs` and `ui-segmented` is in components.ts. Their entries in
// `ComponentProps`, `ComponentEvents` and `COMPONENTS` are in components.ts too.

import type { ChoiceOption, ListboxGroup } from "./choices.js";
import type { Tone } from "./contract.js";

/** At most this many entries of a breadcrumb, toolbar, split button or picker are read. */
export const NAV_MAX_ITEMS = 100;

/** One step of a `ui-breadcrumb`: the last is the current page and is not pressable. */
export interface BreadcrumbItem {
  /** Its id in `select`. */
  key: string;
  label: string;
  /** A Lucide name, drawn before the label. */
  icon?: string;
}

/**
 * A trail of places, from the root to the current one. `label`: its accessible name. `current`
 * (true when absent): the last step is the page shown, not pressable; `false`: the trail leads to a
 * place the view shows below it (a page's folder), so every step, the last too, is pressable.
 */
export interface BreadcrumbProps {
  label: string;
  items: BreadcrumbItem[];
  current?: boolean;
  /** The accessible name of the menu holding the steps that were folded away when the trail is narrow. */
  moreLabel?: string;
}

/** `select`: a step before the last was pressed. */
export interface BreadcrumbEvents {
  select: { key: string };
}

/**
 * One entry of a `ui-toolbar`. `show` decides where it stands: `always` (the default) in the bar,
 * `auto` in the bar while it fits and in the overflow menu once it does not (the last `auto` entry
 * leaves first), `menu` always in the overflow menu. An entry with only an `icon` is an icon
 * button; with a `label` too, the label is drawn unless `iconOnly`. In the menu an entry always
 * shows its label. `pressed` makes a toggle. `separator`: a divider is drawn before it.
 */
export interface ToolbarItem {
  key: string;
  label: string;
  icon?: string;
  tone?: Tone;
  disabled?: boolean;
  pressed?: boolean;
  danger?: boolean;
  iconOnly?: boolean;
  separator?: boolean;
  show?: "always" | "auto" | "menu";
}

/** A row of actions that moves what does not fit into an overflow menu. */
export interface ToolbarProps {
  label: string;
  items: ToolbarItem[];
  /** The overflow button's accessible name and tooltip (`More`). */
  overflowLabel?: string;
}

/** `press`: an entry was pressed, in the bar or in the menu. */
export interface ToolbarEvents {
  press: { key: string };
}

/** One entry of a `ui-split-button`'s menu. */
export interface SplitOption {
  key: string;
  label: string;
  icon?: string;
  detail?: string;
  danger?: boolean;
  disabled?: boolean;
}

/**
 * A button with a main action and a caret that opens the others (Start, with Stop and Restart
 * under it). `text` is the main button's label; `icon` goes before it. `menuLabel`: the caret's
 * accessible name.
 */
export interface SplitButtonProps {
  text: string;
  icon?: string;
  tone?: Tone;
  disabled?: boolean;
  options: SplitOption[];
  menuLabel?: string;
  label?: string;
}

/** `press`: the main action; `select`: an entry of the menu. */
export interface SplitButtonEvents {
  press: null;
  select: { key: string };
}

/**
 * A chip that opens a popover holding a list of choices: a branch, a workspace, a dashboard. The
 * chip shows `icon`, then the chosen option's label (or `placeholder`). The shell opens and closes
 * the popover; choosing shows the choice at once, closes it and sends `change`. `filter`: a search
 * field above the list (as soon as there are more than eight options when absent). `label`: the
 * chip's and the list's accessible name. `width`: the popover's width in rem (10 to 40).
 */
export interface PickerProps {
  value?: string;
  options: ChoiceOption[];
  label: string;
  icon?: string;
  placeholder?: string;
  tone?: Tone;
  disabled?: boolean;
  mono?: boolean;
  dashed?: boolean;
  check?: "start" | "end";
  groups?: ListboxGroup[];
  filter?: boolean;
  /** The filter field's accessible name and placeholder. */
  filterLabel?: string;
  width?: number;
}

/** `change`: the person chose an option. */
export interface PickerEvents {
  change: { value: string };
}
