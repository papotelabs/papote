// The events each component can send, with their payloads (see components.ts).

/* eslint-disable @typescript-eslint/no-generated-empty-object-type -- `Record<never, never>`: a component
   without events takes none, which is what `{}` means here. */

import type { BrowserEvents } from "./browser.js";
import type { CaptureEvents } from "./capture.js";
import type { GridEvents } from "./display.js";
import type { DiffEvents } from "./diff.js";
import type { CodeEditorEvents } from "./editor.js";
import type { ListEvents } from "./list.js";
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
  "ui-listbox": { change: { value: string } };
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
    rename: { key: string; value: string };
    renamecancel: { key: string };
  };
  "ui-tab": Record<never, never>;
  "ui-menu": { close: ClosePayload };
  "ui-menu-item": { select: null };
  "ui-popover": { close: ClosePayload };
  "ui-dialog": { close: ClosePayload };
  /** `key`: the item pressed. */
  "ui-rail": { select: { key: string } };
  "ui-rail-item": Record<never, never>;
  /** `value`: the first region's new share, in percent. */
  "ui-splitter": { change: { value: number } };
  "ui-tooltip": Record<never, never>;
  "ui-slot": SlotEvents;
  "ui-code-editor": CodeEditorEvents;
  "ui-diff": DiffEvents;
  "ui-log": LogEvents;
  "ui-terminal": TerminalEvents;
  "ui-markdown": { link: MarkdownLinkPayload; scroll: MarkdownScroll };
  "ui-svg": Record<never, never>;
  /** `select`: a node was pressed (or Enter on it): its `id`. */
  "ui-graph": { select: { id: string } };
  "ui-list": ListEvents;
  "ui-tree": ListEvents;
  "ui-list-item": Record<never, never>;
  /** `path`: the whole path, in the form of the machine the server runs on. */
  "ui-path-field": { change: { path: string } };
  /** `change`: the person chose (the shell closes it); `close`: Escape, outside or Cancel. */
  "ui-file-dialog": { change: { path: string }; close: ClosePayload };
  "ui-capture": CaptureEvents;
  "ui-browser": BrowserEvents;
  "ui-grid": GridEvents;
  "ui-grid-cell": Record<never, never>;
  "ui-grid-handle": Record<never, never>;
  "ui-panel": Record<never, never>;
  "ui-scroll": Record<never, never>;
  "ui-table": Record<never, never>;
  "ui-table-row": Record<never, never>;
  "ui-progress": Record<never, never>;
  "ui-empty": Record<never, never>;
  "ui-avatar": Record<never, never>;
}
