// The events each component can send, with their payloads (see components.ts).

/* eslint-disable @typescript-eslint/no-generated-empty-object-type -- `Record<never, never>`: a component
   without events takes none, which is what `{}` means here. */

import type { AgentChipEvents } from "./automation.js";
import type { BrowserEvents } from "./browser.js";
import type { BreadcrumbEvents, PickerEvents, SplitButtonEvents, ToolbarEvents } from "./navigation.js";
import type { PageToolbarEvents } from "./pageHeader.js";
import type { CaptureEvents } from "./capture.js";
import type { CopyEvents } from "./copy.js";
import type { FindingsEvents, ItemListEvents, TableEvents } from "./data.js";
import type { CalloutEvents, ConfirmEvents, DisclosureEvents, FormDialogEvents } from "./feedback.js";
import type { GridEvents } from "./display.js";
import type { GraphEvents } from "./graph.js";
import type { ImageEvents } from "./image.js";
import type { PdfEvents } from "./pdf.js";
import type { VideoEvents } from "./video.js";
import type { DiffEvents } from "./diff.js";
import type { BlameEvents, CommitListEvents, ConflictEvents } from "./git.js";
import type { ComboboxEvents, IconPickerEvents, KvEditorEvents, MultiPickerEvents, NumberFieldEvents, RangeSliderEvents, SliderEvents, TagInputEvents } from "./forms.js";
import type { CodeEditorEvents } from "./editor.js";
import type { DateTimeFieldEvents } from "./dateTime.js";
import type { FlatListEvents, ListEvents } from "./list.js";
import type { LogEvents } from "./log.js";
import type { MarkdownLinkPayload, MarkdownScroll } from "./markdown.js";
import type { SlotEvents } from "./slot.js";
import type { TerminalEvents } from "./terminal.js";
import type { ClosePayload, KeyEvents, TabsKeyPayload } from "./componentShared.js";

/** The events each component can send, with their payloads. */
export interface ComponentEvents {
  "ui-stack": KeyEvents;
  "ui-row": KeyEvents;
  "ui-divider": Record<never, never>;
  "ui-text": Record<never, never>;
  "ui-heading": Record<never, never>;
  "ui-code": Record<never, never>;
  "ui-badge": Record<never, never>;
  "ui-chip": { press: null };
  "ui-button": KeyEvents & { press: null };
  "ui-icon-button": KeyEvents & { press: null };
  "ui-link": Record<never, never>;
  /**
   * `input` comes with a `seq` rising by one per input of that field. `pick`: the person chose one of
   * the view's suggestions (`suggest`), already put in the field; it carries a new `seq` too.
   */
  "ui-text-field": KeyEvents & { input: { value: string }; submit: { value: string }; pick: { value: string } };
  "ui-spinner": Record<never, never>;
  /** As a text field's: `input` with a `seq`, and `submit` on Mod+Enter. */
  "ui-text-area": KeyEvents & { input: { value: string }; submit: { value: string } };
  "ui-segmented": { change: { value: string } };
  "ui-select": { change: { value: string } };
  "ui-checkbox": { change: { checked: boolean } };
  "ui-radio-group": { change: { value: string } };
  /** `toggle`: an option's toggle button was pressed; `pressed` is the state asked for. */
  "ui-listbox": { change: { value: string }; toggle: { value: string; pressed: boolean } };
  "ui-switch": { change: { checked: boolean } };
  /**
   * `to`: the tab's new index in the strip. `activate`: a double-click on the tab. `rename`: the
   * new name of a tab that was `editing` (trimmed, not empty, changed); `renamecancel`: its rename
   * ended without one (Escape, an empty or unchanged name).
   */
  "ui-tabs": Omit<KeyEvents, "key"> & {
    key: TabsKeyPayload;
    select: { key: string };
    close: { key: string };
    reorder: { key: string; to: number };
    activate: { key: string };
    /** The "+" of a `look` `browser` strip was pressed. */
    add: null;
    rename: { key: string; value: string };
    renamecancel: { key: string };
  };
  "ui-tab": Record<never, never>;
  "ui-menu": { close: ClosePayload };
  "ui-menu-item": { select: null };
  "ui-menu-heading": Record<never, never>;
  "ui-popover": { close: ClosePayload };
  "ui-dialog": { close: ClosePayload };
  /** `key`: the item pressed. */
  "ui-rail": { select: { key: string } };
  "ui-rail-item": Record<never, never>;
  /**
   * `change`: `value`, the first region's new share, in percent. `narrow` (only with the `narrow`
   * prop): whether the splitter is now under 40rem wide, its regions taking turns.
   */
  "ui-splitter": { change: { value: number }; narrow: { narrow: boolean } };
  "ui-tooltip": Record<never, never>;
  "ui-slot": SlotEvents;
  "ui-code-editor": CodeEditorEvents;
  "ui-diff": DiffEvents;
  "ui-log": LogEvents;
  "ui-terminal": TerminalEvents;
  "ui-markdown": { link: MarkdownLinkPayload; scroll: MarkdownScroll };
  "ui-svg": Record<never, never>;
  /**
   * `load`: the natural size of each image drawn; `error`: none could be (see `ImageErrorCode`).
   * Opt-in by listening: `click`, `drag`, `dragend` and `wheel`, at points in the image's own pixels.
   */
  "ui-image": ImageEvents;
  /** `load`: the number of pages of each document opened; `error`: none could be (see `PdfErrorCode`). */
  "ui-pdf": PdfEvents;
  /** `load`: the natural size of each clip fetched; `error`: none could be shown (see `VideoErrorCode`). */
  "ui-video": VideoEvents;
  /** `select`: a node was pressed (or Enter on it): its `id`. */
  "ui-graph": GraphEvents;
  "ui-list": FlatListEvents;
  "ui-tree": ListEvents;
  "ui-list-item": Record<never, never>;
  /** `path`: the whole path, in the form of the machine the server runs on. */
  "ui-path-field": { change: { path: string } };
  /** `change`: the person chose (the shell closes it); `close`: Escape, outside or Cancel. */
  "ui-file-dialog": { change: { path: string }; close: ClosePayload };
  "ui-capture": CaptureEvents;
  "ui-copy-button": CopyEvents;
  "ui-code-block": CopyEvents;
  "ui-browser": BrowserEvents;
  "ui-frame": Record<never, never>;
  "ui-grid": GridEvents;
  "ui-grid-cell": Record<never, never>;
  "ui-grid-handle": Record<never, never>;
  "ui-panel": Record<never, never>;
  "ui-scroll": Record<never, never>;
  "ui-table": TableEvents;
  "ui-table-row": Record<never, never>;
  "ui-kv": Record<never, never>;
  "ui-kv-item": Record<never, never>;
  "ui-stat": Record<never, never>;
  "ui-card": Record<never, never>;
  "ui-card-actions": Record<never, never>;
  "ui-card-header": Record<never, never>;
  "ui-findings": FindingsEvents;
  "ui-file-icon": Record<never, never>;
  "ui-item-list": ItemListEvents;
  "ui-progress": Record<never, never>;
  "ui-meter": Record<never, never>;
  "ui-gauge": Record<never, never>;
  "ui-status-dot": Record<never, never>;
  "ui-status": Record<never, never>;
  "ui-time": Record<never, never>;
  "ui-empty": Record<never, never>;
  "ui-avatar": Record<never, never>;
  "ui-callout": CalloutEvents;
  "ui-confirm": ConfirmEvents;
  "ui-form-dialog": FormDialogEvents;
  "ui-disclosure": DisclosureEvents;
  "ui-chart": Record<never, never>;
  "ui-legend": Record<never, never>;
  "ui-breadcrumb": BreadcrumbEvents;
  "ui-toolbar": ToolbarEvents;
  "ui-page-header": Record<never, never>;
  "ui-page-meta": Record<never, never>;
  "ui-page-toolbar": PageToolbarEvents;
  "ui-split-button": SplitButtonEvents;
  "ui-picker": PickerEvents;
  /** `input` follows the thumb, `change` comes when it is let go; see {@link SliderEvents}. */
  "ui-slider": SliderEvents;
  "ui-range-slider": RangeSliderEvents;
  "ui-number-field": NumberFieldEvents;
  /** `input` comes with a `seq` as a text field's; see {@link ComboboxEvents}. */
  "ui-combobox": ComboboxEvents;
  "ui-multi-picker": MultiPickerEvents;
  "ui-tag-input": TagInputEvents;
  "ui-kv-editor": KvEditorEvents;
  /** `change`: `YYYY-MM-DD`, or `""` when emptied; see {@link DateTimeFieldEvents}. */
  "ui-date-field": DateTimeFieldEvents;
  /** `change`: `HH:MM` (24-hour), or `""` when emptied. */
  "ui-time-field": DateTimeFieldEvents;
  "ui-icon-picker": IconPickerEvents;
  /** `change`: the whole new value, already shown; see {@link AgentChipEvents}. */
  "ui-agent-chip": AgentChipEvents;
  "ui-commit-list": CommitListEvents;
  "ui-blame": BlameEvents;
  "ui-conflict": ConflictEvents;
}
