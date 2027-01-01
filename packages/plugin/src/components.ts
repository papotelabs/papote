// The components a view may use, with the props and events each takes (wiki: Remote rendering,
// "The first component set", "What the Files UI needs" and "Styling: design props, no CSS").
// `ComponentProps` and `ComponentEvents` type a view's nodes; `COMPONENTS` is the same list as
// data, which the shell checks every record against: an unknown tag or prop is refused, never
// guessed. Adding a component is one entry in each of the three, and its drawing in the shell.

/* eslint-disable @typescript-eslint/no-generated-empty-object-type -- `Record<never, never>`: a component
   without props or events takes none, which is what `{}` means here. */

import type { AgentChipProps } from "./automation.js";
import type { BrowserProps } from "./browser.js";
import type { FrameProps } from "./frame.js";
import type { CaptureProps } from "./capture.js";
import type { CodeBlockProps, CopyButtonProps } from "./copy.js";
import type { ChartProps, LegendProps } from "./chart.js";
import type { BreadcrumbProps, PickerProps, SplitButtonProps, ToolbarProps } from "./navigation.js";
import type { PageHeaderProps, PageToolbarProps } from "./pageHeader.js";
import type { GaugeProps, MeterProps, StatusDotProps, StatusProps, TimeProps } from "./meter.js";
import type { ChoiceOption, ListboxProps, PathPicking, SelectOption } from "./choices.js";
import type { Tone } from "./contract.js";
import type { AvatarProps, ChipProps, EmptyProps, GridCellProps, GridHandleProps, GridProps, PanelProps, ProgressProps, ScrollProps, TableProps } from "./display.js";
import type { CardProps, FileIconProps, FindingsProps, ItemListProps, KvItemProps, KvProps, StatProps, TableRowProps } from "./data.js";
import type { CalloutProps, ConfirmProps, DisclosureProps, FormDialogProps } from "./feedback.js";
import type { DiffProps } from "./diff.js";
import type { BlameProps, CommitListProps, ConflictProps } from "./git.js";
import type { ComboboxProps, FieldNotes, IconPickerProps, KvEditorProps, MultiPickerProps, NumberFieldProps, RangeSliderProps, SliderProps, TagInputProps } from "./forms.js";
import type { CodeEditorProps } from "./editor.js";
import type { DateFieldProps, TimeFieldProps } from "./dateTime.js";
import type { FlatListProps, ListItemProps, ListProps } from "./list.js";
import type { LogProps } from "./log.js";
import type { MarkdownProps } from "./markdown.js";
import type { GraphProps } from "./graph.js";
import type { ImageProps } from "./image.js";
import type { PdfProps } from "./pdf.js";
import type { VideoProps } from "./video.js";
import type { SlotProps } from "./slot.js";
import type { TerminalProps } from "./terminal.js";
import type { Align, Gap, Emphasis, Inset, Justify, Keyed, Look, MenuProps, Placement, Scoped, SharedProps, Size } from "./componentShared.js";

export type { ChoiceOption, ChoiceToggle, ListboxGroup, ListboxProps, PathMode, PathPicking, SelectOption } from "./choices.js";
export type * from "./componentShared.js";
export type { ComponentEvents } from "./componentEvents.js";
export type { ComponentSpec } from "./componentSpecs.js";
export { ANCHOR_PATTERN, COMPONENTS, MAX_MENU_DEPTH, SHARED_PROPS, TONES, componentSpec, isSharedProp, sharedPropFault, takesProp } from "./componentSpecs.js";

/**
 * A tab's second mark, drawn after its label as a small pill: `icon` then `text` (a session an
 * agent opened: `bot` and the conversation's short title). `text` is plain text, never markup, cut
 * with an ellipsis past 16rem as the label is. `label` joins the tab's accessible name and its
 * tooltip, after the label (`Windows PowerShell, opened by an agent: Start the dev server`): say
 * in it what `icon` and `text` show, for neither is read out. Without a non-blank `label` the
 * shell draws no mark.
 */
export interface TabMark {
  icon?: string;
  text?: string;
  label: string;
}

/** Each component's props. */
export interface ComponentProps {
  /**
   * `menu`, `menuContext`: right-click, the Menu key or Shift+F10 inside opens the `shell.menu`
   * place `menu` with the facts `menuContext` (an object), drawn by the shell; the view then gets
   * no `contextmenu` from it (wiki: Plugin manifest, "shell.menu").
   */
  "ui-stack": Keyed & MenuProps & Scoped & Inset & { gap?: Gap; align?: Align };
  "ui-row": Keyed & MenuProps & Scoped & Inset & { gap?: Gap; align?: Align; justify?: Justify; wrap?: boolean };
  "ui-divider": Record<never, never>;
  /** `truncate`: one line, cut with an ellipsis where the box ends (a path, a command line); the text stays whole for assistive software. */
  "ui-text": Look & { truncate?: boolean };
  /** `level` 1 is a tab's page title. */
  "ui-heading": Look & { level?: 1 | 2 | 3 | 4 | 5 | 6 };
  "ui-code": Record<never, never>;
  /**
   * `icon`: a Lucide name, before the text. `mark`: a dot before the text (and the icon), in the
   * badge's tone, as a state's light ("● Running"); decorative, the text says the state.
   */
  "ui-badge": { icon?: string; tone?: Tone; mark?: boolean };
  /** A small pill of text, or a picker's trigger: see {@link ChipProps}. */
  "ui-chip": ChipProps;
  /**
   * `label`: the accessible name, for a button showing an icon only. `emphasis` `low`: no border
   * or fill until hovered, for a secondary action beside a primary one.
   */
  "ui-button": Keyed & { tone?: Tone; size?: Size; emphasis?: Emphasis; icon?: string; disabled?: boolean; label?: string };
  /**
   * An icon alone: `label` is its accessible name and tooltip, and is required. `autoFocus`:
   * focused when it is inserted, under the rule of `ui-text-field`'s `autoFocus` (a pencil put
   * back when an editor closes keeps the focus in the view).
   */
  "ui-icon-button": Keyed & { icon: string; label: string; tone?: Tone; size?: Size; disabled?: boolean; autoFocus?: boolean };
  /**
   * `href`: an in-app route (`/settings/general`), a page of the view's own workspace written
   * `papote:<route>` (`papote:settings/plugins/plugin/runner`, `papote:files/src`; see `workspaceLink`),
   * an `https://` address, or a link of a plugin's scheme (`file:src/main.rs`), resolved by its
   * owner in the view's workspace. Anything else is drawn as text. Children are the text. Inside
   * a `ui-text` or `ui-heading` it takes that text's size (a `size: "small"` line); standing
   * alone in a row or a stack, the body text's, as a `ui-text`. `emphasis` `low`: a quiet link
   * (a compact panel's footer, a list of titles), in the muted text colour with no underline
   * until hovered or focused; absent, it is underlined in the accent colour. `truncate`: one line,
   * cut with an ellipsis where its box ends, the whole text as its tooltip and its accessible name.
   */
  "ui-link": { href: string; tone?: Tone; emphasis?: "low"; truncate?: boolean };
  /**
   * The shell owns the value: see `seq` on `input` events. `label` is drawn above the field;
   * with `labelHidden` it is its accessible name only, and the `placeholder` stands in the field
   * (a filter at the top of a popover). `search`: a filter, a search icon at its start; Escape
   * empties it, and once empty reaches its popover or dialog; ArrowDown, with no suggestions open,
   * moves to the first list after it in the `ui-stack` it stands in (a `ui-listbox`, `ui-list`,
   * `ui-tree`, `ui-table`), where that list's own keys go on. `keyHint`: a key shown at its end, a
   * hint only (`Esc`), at most 12 characters. `autoFocus`: focused, its text selected, when it is
   * inserted, when it turns `true` again on a field already drawn (set it `false`, then `true`), or
   * when the `ui-dialog` it is in opens (each time); outside a dialog only when the focus is already
   * in the view, on nothing, within about a second of the person's key or click in the view, or
   * within about a second of the person's key that ran one of the plugin's commands, for its views
   * in a tab or a pane, unless the person moved to a text field since (otherwise the field is not
   * focused). `maxLength`: the most characters
   * the person can type (a whole number from 1 to 10,000; any other value is none).
   */
  "ui-text-field": Keyed & FieldNotes & {
    label?: string;
    labelHidden?: boolean;
    placeholder?: string;
    value?: string;
    disabled?: boolean;
    search?: boolean;
    keyHint?: string;
    autoFocus?: boolean;
    maxLength?: number;
    /** Grows to fill the free width of the row it is in (an address bar). */
    grow?: boolean;
  };
  "ui-spinner": { label?: string };
  /**
   * Several lines of text; the shell owns the value, as a text field's. `rows`: its height in
   * lines (1 to 20; 3 when absent). Mod+Enter sends `submit`; Enter is a new line.
   */
  "ui-text-area": Keyed & FieldNotes & { label?: string; placeholder?: string; value?: string; disabled?: boolean; rows?: number };
  /**
   * A few exclusive choices as one row of buttons (an effort, a provider): the shell shows a
   * choice at once, then sends `change`. More than a handful of options is a `ui-select`.
   */
  "ui-segmented": { value?: string; options: SelectOption[]; label: string; disabled?: boolean; collapse?: boolean };
  /** The shell shows a choice at once, then sends `change`; the view may set `value` back. */
  "ui-select": FieldNotes & { value?: string; options: SelectOption[]; label: string; placeholder?: string; disabled?: boolean };
  /**
   * `detail`: a second line under the label; `badge`: a short mark after it (`Recommended`).
   * `done`: the label struck through, in the muted text colour (a done to-do); still readable.
   */
  "ui-checkbox": { checked?: boolean; indeterminate?: boolean; label: string; disabled?: boolean; detail?: string; badge?: string; done?: boolean };
  /**
   * One choice among a few, each shown with its label, `detail` and `badge` (a setting's options,
   * a question's answers). Arrow keys move the choice, as native radios do; the shell shows it at
   * once, then sends `change`. `label`: the group's accessible name.
   */
  "ui-radio-group": { value?: string; options: ChoiceOption[]; label: string; disabled?: boolean };
  /** A list of choices, inline or as a picker; see {@link ListboxProps}. */
  "ui-listbox": ListboxProps;
  "ui-switch": { checked?: boolean; label: string; disabled?: boolean };
  /**
   * A strip of `ui-tab`s (and nothing else). `label`: its accessible name. `look` `browser`: a
   * browser's tabs, rounded on a darker strip, the current one joined to what is below, each
   * tab shrinking as more open and the strip scrolling when they no longer fit. On any look, with
   * `addLabel` (the "+" button's name) and a listener for `add`, a "+" button (not a tab) stands
   * at the strip's end, always in view, beside the picker when `collapse` has folded the strip.
   * A strip wider than its room scrolls sideways (a vertical wheel too), its cut edges faded.
   */
  "ui-tabs": Keyed & Scoped & { label: string; reorderable?: boolean; collapse?: boolean; look?: "browser"; addLabel?: string };
  /**
   * One tab of a `ui-tabs`. `key`: its id in the strip's events. `dot`: not saved. `lock`: read
   * only. `preview`: in italics. A label longer than 16rem is cut with an ellipsis; the tab's
   * accessible name and tooltip keep it whole. `menu`, `menuContext`: the `shell.menu` place
   * opened on the tab (right-click, the Menu key, Shift+F10, or its ⋯ button, shown on hover, on
   * the current tab and on focus) and its facts; the strip then sends no `contextmenu` for it.
   * `editing`: the label is drawn in a field, focused with its text selected (under the rule of
   * `ui-text-field`'s `autoFocus`), to rename the tab;
   * Enter or leaving the field sends the strip's `rename { key, value }` (trimmed), Escape or an
   * empty or unchanged name `renamecancel { key }`; either way the shell turns `editing` off at
   * once, and the view sets it (and the new `label`) back. `maxLength`: the field's most
   * characters (1 to 10,000; 256 when absent). `mark`: a second mark after the label; see {@link TabMark}.
   */
  "ui-tab": {
    key: string;
    label: string;
    icon?: string;
    dot?: boolean;
    lock?: boolean;
    preview?: boolean;
    closable?: boolean;
    current?: boolean;
    menu?: string;
    menuContext?: Record<string, unknown>;
    editing?: boolean;
    maxLength?: number;
    mark?: TabMark;
  };
  /**
   * A menu of `ui-menu-item`s (and `ui-divider`s and `ui-menu-heading`s), drawn by the shell above
   * the view. Opens by `anchor` (a node's id), or at `at` (from a `contextmenu` event). A
   * `ui-menu-item` holding items of its own is a submenu (see {@link MAX_MENU_DEPTH}).
   */
  "ui-menu": { open?: boolean; anchor?: string; at?: { x: number; y: number }; label: string };
  /**
   * `keys`: shown only (`Ctrl ↵`); `checked`: a check item. `open`: an `https:` address the shell
   * opens in the system's browser when the item is chosen (the item shows its host, the whole
   * address on hover; any other address draws the item disabled, with a console warning).
   * `copyText`: text the shell puts on the clipboard when the item is chosen (at most 1,000,000
   * characters); it needs `capability:clipboard.write`, else the item is drawn disabled. Either
   * way the item's `select` is sent too, when listened to.
   *
   * Children (`ui-menu-item`s, `ui-divider`s, `ui-menu-heading`s) make it a submenu, marked `›`:
   * a click, hovering, Enter, Space or → opens it beside the item, ← or Escape closes it back to
   * the item. Opening it sends nothing and runs no `open` nor `copyText`; choosing an item in it
   * closes the whole menu (`close` with `select`). A menu nests at most {@link MAX_MENU_DEPTH}
   * levels deep: an item deeper is refused (`bad-node`).
   */
  "ui-menu-item": { label: string; icon?: string; keys?: string; danger?: boolean; disabled?: boolean; checked?: boolean; open?: string; copyText?: string };
  /**
   * A heading inside a `ui-menu` (or a submenu): text that names the items after it, up to the
   * next heading. Not an item: the arrow keys skip it, and it is the accessible name of the
   * group of items it heads (`role="group"`).
   */
  "ui-menu-heading": { label: string };
  /**
   * A panel of any nodes, drawn by the shell above the view, placed by `anchor` (a node's id).
   * `width`: its width in rem (10 to 40; any other value is none), steady as its content
   * changes and never wider than the window; none: its content's, from 14rem to 26rem.
   * `compactWidth` `fill`: the window's width less its margins at compact size (a picker
   * under a top-bar chip on a phone).
   */
  "ui-popover": { open?: boolean; anchor: string; placement?: Placement; label: string; width?: number; compactWidth?: "fill" };
  /** Modal. Children are the body and the action `ui-button`s. */
  "ui-dialog": { open?: boolean; title: string; size?: "small" | "regular" };
  /**
   * A bar of toggle buttons that show or hide panes (`ui-rail-item`s, and `ui-divider`s between
   * groups). `side`: the edge of the page it stands on (`start` when absent); the pressed mark and
   * the tooltips point away from it. `orientation` `horizontal` draws a bottom bar with the labels
   * shown. ↑ ↓ (← → when horizontal), Home and End move among the items.
   */
  "ui-rail": { label: string; side?: "start" | "end"; orientation?: "vertical" | "horizontal" };
  /**
   * One button of a `ui-rail`. `key`: its id in the rail's `select`. `label`: its accessible name
   * and tooltip; `detail`: a second line of the tooltip (its state). `badge`: a count, cut to 4
   * characters, in `badgeTone`. `pressed`: its pane is shown. `lent`: another plugin lends the
   * pane (drawn with the plugins' mark).
   */
  "ui-rail-item": { key: string; label: string; icon?: string; detail?: string; badge?: string; badgeTone?: Tone; pressed?: boolean; lent?: boolean };
  /**
   * Two regions and a bar between them that resizes them: the first two children are the regions,
   * side by side (`direction` `row`, the default) or stacked (`column`); others are not drawn.
   * `value`: the first region's share in percent (50 when absent), kept within `min` and `max` (10
   * and 90 when absent). The bar is dragged, or focused and moved by the arrow keys (Shift: by
   * 10), Home and End; the shell shows the size at once and sends `change` when a drag ends or a
   * key moves it. `label`: the bar's accessible name.
   *
   * `narrow`: while the splitter itself is under 40rem wide (the width under which a tab's side
   * pane and its page take turns), the two regions take turns too: only the region it names shows,
   * filling the splitter, and the bar is not drawn; the other stays mounted (its scroll and what was
   * typed kept), out of the tab order and of what assistive software reads. The view sets it to
   * `second` when the person opens something from the first region (a file from a list) and back
   * to `first` from a button of its own ("Back to …"). When it changes while narrow, the focus
   * moves to the region now shown: back to the control it left there, else its selected row or
   * first control (`first`), or the region itself (`second`). The shell sends `narrow` once it first
   * measures the splitter and each time its width crosses 40rem, so the view shows its button back
   * only while narrow. Without `narrow` the splitter acts as before and sends no `narrow`.
   */
  "ui-splitter": { label: string; value?: number; min?: number; max?: number; direction?: "row" | "column"; narrow?: "first" | "second" };
  /** Shown on hover or focus of node `for`. */
  "ui-tooltip": { for: string; text: string };
  /** Another plugin's view drawn in place; see {@link SlotProps}. */
  "ui-slot": SlotProps;
  /**
   * The code editor, drawn by the shell (wiki: Code editor widget): it loads and saves the text
   * itself through `<source>.open`, `.read`, `.save`; the view drives it with `view.command`.
   */
  "ui-code-editor": CodeEditorProps;
  /**
   * Two texts compared, drawn by the shell (wiki: Code editor widget, "The diff view"): side by
   * side or inline, read-only or resolving into a live buffer; driven with `view.command`. See
   * {@link DiffProps}.
   */
  "ui-diff": DiffProps;
  /**
   * Lines of text that grow over time (a run's output), drawn by the shell (wiki: Log widget):
   * ANSI colours, following the tail, a cap. The view sends new text with the command `append`, or
   * names a view event in `feed` that the shell routes to it. See {@link LogProps}.
   */
  "ui-log": LogProps;
  /**
   * An interactive terminal for a session the core owns, drawn by the shell on xterm.js (wiki:
   * Terminal widget): the bytes go between the core and the shell, never through the view, which
   * gets sizes, states and titles only. See {@link TerminalProps}.
   */
  "ui-terminal": TerminalProps;
  /**
   * A Markdown document (a README, a wiki page), drawn by the shell: headings, lists, tables,
   * code blocks, quotes, links and GitHub's alerts (`> [!NOTE]`). The HTML a README uses is drawn
   * too, from an allowlist (`<div align>`, `<p>`, `<h1>`-`<h6>`, `<img width height>`, `<a>`,
   * `<details>`, `<kbd>`, `<sub>`, `<sup>`, simple tables), under the same link and image checks
   * as Markdown; any other tag shows as its text, and the text is never given to the page as HTML.
   * In a tab's main area it fills the room left and scrolls alone, as the code editor does. See
   * {@link MarkdownProps} and {@link MarkdownLinkPayload}.
   */
  "ui-markdown": MarkdownProps;
  /**
   * An SVG the view made (a chart, a picture), drawn by the shell with zoom, pan and maximise, as
   * a diagram in a Markdown document is (wiki: Diagrams plugin › The widget: `ui-svg`). The shell
   * cleans it first: no script, handler, foreign link or `url()` that is not a `#fragment` survives.
   */
  "ui-svg": {
    /** The SVG markup, at most 2,000,000 characters (and within a message's size). */
    svg: string;
    /** What it shows, for assistive software: required. */
    label: string;
    /** `width` (the default): fitted to the column, never wider than drawn; `none`: drawn at its own size. */
    fit?: "width" | "none";
    /** `false`: no toolbar, gestures nor maximise. Default `true`. */
    zoom?: boolean;
  };
  /**
   * A raster image or an SVG, drawn by the shell as an `<img>` whose alt is `label`: the shell
   * fetches it itself through the plugin's handler `source` with `args` (again when `rev` changes),
   * so no bytes cross the worker. An SVG is never inlined: its scripts never run. A view that
   * listens to `click`, `drag`, `dragend` or `wheel` gets the pointer on it (a map). With `zoom`
   * the person zooms, pans, fits and maximises it, as an SVG drawing (not for a view that takes
   * the pointer itself). See
   * {@link ImageProps}, `ImageEvents`, {@link ImageAnswer} and `MAX_IMAGE_BYTES`.
   */
  "ui-image": ImageProps;
  /**
   * A PDF document, its pages one under another in a vertical scroll, fitted to the width: view and
   * scroll only. The shell reads it itself through the plugin's handler `source`, in slices of
   * `{ ...args, offset, length }` (again when `rev` changes), so no bytes cross the worker, and draws
   * it with no script nor link. See {@link PdfProps}, {@link PdfChunk} and `MAX_PDF_BYTES`.
   */
  "ui-pdf": PdfProps;
  /**
   * A short video clip (WebM) drawn inline as a `<video>` whose `aria-label` is `label`, looping,
   * muted and playing by itself by default (never by itself when the person prefers reduced
   * motion), at most `maxHeight` tall. The shell fetches it through the plugin's handler `source`
   * with `args`, so no bytes cross the worker. See {@link VideoProps}, `VideoEvents`,
   * {@link VideoAnswer} and `MAX_VIDEO_BYTES`.
   */
  "ui-video": VideoProps;
  /**
   * Boxes and arrows the shell lays out and draws (wiki: Graph widget): services and who calls
   * whom, a pipeline, dependencies. Laid out in layers along `direction`, with zoom, pan and
   * maximise as `ui-svg`. See {@link GraphProps}.
   */
  "ui-graph": GraphProps;
  /**
   * A virtual list: `count` rows, of which the view inserts only those the shell asks for with
   * `range` (wiki: Remote rendering, "Virtual lists"). The shell owns the keys among the rows,
   * focus, selection and scrolling. Holds only `ui-list-item`s.
   */
  "ui-list": FlatListProps;
  /** A virtual tree: a `ui-list` whose rows have a `depth` and may expand. */
  "ui-tree": ListProps;
  /** One row of a `ui-list` or `ui-tree`, placed by its `index`. Children: badges, text, a text field (rename). */
  "ui-list-item": ListItemProps;
  /**
   * A path in a text field, and **Browse…** after it, which opens the file dialog. The shell owns
   * the value, as a text field's; `change` comes when a path is committed: chosen in the dialog,
   * or typed and checked (it exists, is of `mode`, is writable when asked). `label` is required.
   */
  "ui-path-field": PathPicking & { label: string; placeholder?: string; disabled?: boolean };
  /**
   * The file dialog alone (a menu item's, a list's Browse…). Modal, as `ui-dialog`: the view owns
   * `open`. `title` is shown as it is; `confirm` labels the choosing button (Choose).
   */
  "ui-file-dialog": PathPicking & { open?: boolean; title: string; confirm?: string };
  /**
   * A screenshot, drawn by the shell (wiki: Screenshot plugin): when `open`, a veil over the
   * whole window to select an area, a sketch modal to draw on it, and a PNG on the clipboard.
   * Draws nothing inline; needs the grants `capture.window` and `clipboard.write` and the
   * person's input just before. See {@link CaptureProps} and {@link CaptureEvents}.
   */
  "ui-capture": CaptureProps;
  /** A button that puts `text` on the clipboard; needs the grant `clipboard.write`; see {@link CopyButtonProps}. */
  "ui-copy-button": CopyButtonProps;
  /** A monospace block of text with a copy button; needs the grant `clipboard.write`; see {@link CodeBlockProps}. */
  "ui-code-block": CodeBlockProps;
  /**
   * A page of the headless browser, drawn by the shell from the core's stream (wiki: Browser
   * plugin): the person's page takes their pointer and keys. Needs `host: browser` and a view
   * marked `actsForPerson`. See {@link BrowserProps} and {@link BrowserEvents}.
   */
  "ui-browser": BrowserProps;
  /** A page of a granted origin (`permissions.embed`), embedded; see {@link FrameProps}. */
  "ui-frame": FrameProps;
  /** A grid of equal columns; see {@link GridProps}. */
  "ui-grid": GridProps;
  /** One placed cell of a `ui-grid`, only there; see {@link GridCellProps}. */
  "ui-grid-cell": GridCellProps;
  /** The move handle of the cell it is in; see {@link GridHandleProps}. */
  "ui-grid-handle": GridHandleProps;
  /** A framed surface (a dashboard's panel); see {@link PanelProps}. */
  "ui-panel": PanelProps;
  /** A box whose content scrolls; see {@link ScrollProps}. */
  "ui-scroll": ScrollProps;
  /** A table of `ui-table-row`s under its `columns`; see {@link TableProps}. */
  "ui-table": TableProps;
  /** One row of a `ui-table`, only there: each child (a text, or one node) is a cell, in the columns' order. */
  "ui-table-row": TableRowProps;
  /** A key-value list of `ui-kv-item`s; see {@link KvProps}. */
  "ui-kv": KvProps;
  /** One name and value of a `ui-kv`, only there: the children are the value; see {@link KvItemProps}. */
  "ui-kv-item": KvItemProps;
  /** A tile with a label, a big value and a delta; see {@link StatProps}. */
  "ui-stat": StatProps;
  /** A card with a head (title, subtitle, actions) and a body; see {@link CardProps}. */
  "ui-card": CardProps;
  /** The actions of a `ui-card`'s head, only there: buttons, icon buttons, a chip or a menu's trigger. */
  "ui-card-actions": Record<never, never>;
  /** A `ui-card`'s own head content, only there and at most one: drawn instead of its `title` and `subtitle`. */
  "ui-card-header": Record<never, never>;
  /** A findings list: grouped, counted, with severity and a location link; see {@link FindingsProps}. */
  "ui-findings": FindingsProps;
  /** A file's or folder's icon from its path; see {@link FileIconProps}. */
  "ui-file-icon": FileIconProps;
  /** A list of rows of any height that sorts, pages and moves rows; see {@link ItemListProps}. */
  "ui-item-list": ItemListProps;
  "ui-progress": ProgressProps;
  /** A bar with its label and reading drawn; see {@link MeterProps}. */
  "ui-meter": MeterProps;
  /** A radial gauge; see {@link GaugeProps}. */
  "ui-gauge": GaugeProps;
  /** A dot in the colour of a state; see {@link StatusDotProps}. */
  "ui-status-dot": StatusDotProps;
  /** A badge for a state on the shared vocabulary; see {@link StatusProps}. */
  "ui-status": StatusProps;
  /** A time that updates itself in the shell: relative, duration or countdown; see {@link TimeProps}. */
  "ui-time": TimeProps;
  /** Children are its action. */
  "ui-empty": EmptyProps;
  /** A banner with an optional dismiss button and Details toggle; children are the message, then actions; see {@link CalloutProps}. */
  "ui-callout": CalloutProps;
  /** A modal question with a confirm button and Cancel; see {@link ConfirmProps}. */
  "ui-confirm": ConfirmProps;
  /** A modal form: the children are its fields; with an error line, Submit and Cancel; see {@link FormDialogProps}. */
  "ui-form-dialog": FormDialogProps;
  /** A heading that folds and unfolds its children; see {@link DisclosureProps}. */
  "ui-disclosure": DisclosureProps;
  "ui-avatar": AvatarProps;
  /** A line, area, bar, sparkline, donut or heatmap drawn from numbers; see {@link ChartProps}. */
  "ui-chart": ChartProps;
  /** Colour swatches with names, a chart's legend; see {@link LegendProps}. */
  "ui-legend": LegendProps;
  /** A trail of places, root to current; see {@link BreadcrumbProps}. */
  "ui-breadcrumb": BreadcrumbProps;
  /** A row of actions with an overflow menu; see {@link ToolbarProps}. */
  "ui-toolbar": ToolbarProps;
  /** The head of a tab or sub-view: title, badge, meta line, toolbar; see {@link PageHeaderProps}. */
  "ui-page-header": PageHeaderProps;
  /** A `ui-page-header`'s second line of facts, only there and at most one: any small nodes. */
  "ui-page-meta": Record<never, never>;
  /** A page header's controls (children) and actions (`items`); see {@link PageToolbarProps}. */
  "ui-page-toolbar": PageToolbarProps;
  /** A main action with a caret menu of the others; see {@link SplitButtonProps}. */
  "ui-split-button": SplitButtonProps;
  /** A chip that opens a popover with a list of choices; see {@link PickerProps}. */
  "ui-picker": PickerProps;
  /** A number on a track; see {@link SliderProps}. */
  "ui-slider": SliderProps;
  /** Two thumbs on one track; see {@link RangeSliderProps}. */
  "ui-range-slider": RangeSliderProps;
  /** A number typed or stepped; see {@link NumberFieldProps}. */
  "ui-number-field": NumberFieldProps;
  /** A text field with a list of options that narrows as one types; see {@link ComboboxProps}. */
  "ui-combobox": ComboboxProps;
  /** Several choices from a filtered list; see {@link MultiPickerProps}. */
  "ui-multi-picker": MultiPickerProps;
  /** A list of short texts as chips; see {@link TagInputProps}. */
  "ui-tag-input": TagInputProps;
  /** Names and values as rows to edit; see {@link KvEditorProps}. */
  "ui-kv-editor": KvEditorProps;
  /** A day, `YYYY-MM-DD`, shown in the person's locale with the system's picker; see {@link DateFieldProps}. */
  "ui-date-field": DateFieldProps;
  /** A time of day, `HH:MM` 24-hour, shown in the person's locale; see {@link TimeFieldProps}. */
  "ui-time-field": TimeFieldProps;
  /** A grid of icons to choose from; see {@link IconPickerProps}. */
  "ui-icon-picker": IconPickerProps;
  /** The shell's agent chip: agent, provider, model and effort chosen in one panel; see {@link AgentChipProps}. */
  "ui-agent-chip": AgentChipProps;
  /** Commits newest first, with an optional graph column; see {@link CommitListProps}. */
  "ui-commit-list": CommitListProps;
  /** A file's text with a blame column; see {@link BlameProps}. */
  "ui-blame": BlameProps;
  /** A file with merge conflict markers, each conflict resolved by a choice; see {@link ConflictProps}. */
  "ui-conflict": ConflictProps;
}

/** A component's tag. */
export type Tag = keyof ComponentProps;

/**
 * What a node of `tag` takes: its own props and the shared ones (`anchor`, see {@link SharedProps});
 * a tag's own prop of the same name wins (a `ui-popover`'s `anchor`).
 */
export type NodeProps<T extends Tag> = ComponentProps[T] & Omit<SharedProps, keyof ComponentProps[T]>;
