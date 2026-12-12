// `ui-capture`'s contract (wiki: Screenshot plugin, "3. ui-capture, a shell-side rich widget";
// Remote rendering, "Rich widgets"). The shell draws it: a veil over the whole window to select an
// area, then a sketch modal, then a PNG on the clipboard. The picture never reaches the view: only
// these props and events cross.

/** Where the picture comes from. */
export type CaptureSource = "auto" | "window";

/**
 * The props of a `ui-capture`. It draws nothing inline.
 *
 * - `open`: `true` starts a capture; the shell sets it back to `false` when the capture ends
 *   (`done`, `cancel`, or an `error` that closes it). Setting it to `true` while one runs does
 *   nothing. The shell refuses it (`error` `no-gesture`) unless the person pressed or typed
 *   something within about a second before, and (`no-permission`) unless the plugin's grant
 *   holds `capture.window` (and `clipboard.write`, which OK needs).
 * - `source`: `"auto"` (the default) captures the screen in the desktop app where it can, else
 *   rebuilds Papote's window from the page; `"window"` always rebuilds the window. The screen
 *   needs the grant `capture.screen`; without it, or on a system whose screen the app cannot
 *   capture, `"auto"` takes the window.
 * - `handle`: an opaque id of a picture the desktop app already took (a system-wide key's
 *   `capture` in the command's view event `{ source: "global", capture }`), used instead of
 *   capturing. Set it with `open`, in the same message. Good once, within 30 s, and only for the
 *   plugin whose key it was; the shell clears it when the capture ends.
 */
export interface CaptureProps {
  open?: boolean;
  source?: CaptureSource;
  handle?: string;
}

/** Why a capture ended without a copy, in an `error` event. */
export type CaptureErrorCode = "no-permission" | "no-gesture" | "capture-failed" | "clipboard-failed";

/**
 * The events of a `ui-capture`:
 * - `done`: the PNG is on the clipboard; the widget has closed.
 * - `cancel`: the person gave up (`escape` on the veil or the modal, `button`: Cancel).
 * - `error`: `no-permission`, `no-gesture` and `capture-failed` close the widget;
 *   `clipboard-failed` keeps the modal open with the drawing, showing the message, so the person
 *   may press OK again or Cancel.
 */
export interface CaptureEvents {
  done: { copied: true };
  cancel: { reason: "escape" | "button" };
  error: { code: CaptureErrorCode; message: string };
}
