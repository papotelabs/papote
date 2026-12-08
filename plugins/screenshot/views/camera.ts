// The Screenshot plugin's only code: the camera in the header (a `shell.status` item with
// `area: "header"`). It draws a `ui-icon-button` and a `ui-capture`; the shell draws the capture
// itself (the veil, the sketch, the PNG on the clipboard), and the picture never reaches this
// worker (wiki: Screenshot plugin, "The design in one rule").
//
// A press on the camera, or the notice `capture` (the command "Take a screenshot", Alt+P),
// opens a capture by setting the widget's `open` to `true`, at once: the shell refuses an `open`
// that comes more than about a second after the person's input (`no-gesture`). The view keeps no
// state of its own: the shell ignores an `open` that is already `true`. `done`, `cancel` and an
// `error` that closes the widget set it back to `false`, so the next `true` is a change.
//
// The notice carries `{ source }`, and with a system-wide key `{ source: "global", capture }`:
// the handle of the screen the desktop app took before coming to the front. It goes to the widget
// as `handle`, in the same message as `open` (one batch); no handle asks the shell to capture now.
// Bundled into dist/views/camera.js by `pnpm build` (plugin.json names that file).

import {
  ROOT_ID, el, insert, onEnvironmentChange, onInit, onViewEvent, send, setProp, toast,
  type ComponentEvents, type ElementNode,
} from "@papote/plugin/view";
import { strings } from "./strings.ts";

let words = strings("en");

/** Built in `onInit`, once the locale is known. */
let camera: ElementNode<"ui-icon-button"> | null = null;
const capture = el("ui-capture", { open: false }, [], {
  done: () => close(),
  cancel: () => close(),
  error: (e) => failed(e),
});

/** Opens a capture. Synchronous: the gesture's window is short. */
function start(handle?: string): void {
  send(setProp(capture, "handle", handle ?? null), setProp(capture, "open", true));
}

/** The `capture` handle of the command's notice, when it carries one. */
function handleOf(data: unknown): string | undefined {
  const value = typeof data === "object" && data !== null ? (data as { capture?: unknown }).capture : undefined;
  return typeof value === "string" ? value : undefined;
}

function close(): void {
  send(setProp(capture, "open", false));
}

/** `clipboard-failed` keeps the modal open with its message; every other error closes it. */
function failed(e: ComponentEvents["ui-capture"]["error"] | null | undefined): void {
  if (e?.code === "clipboard-failed") return;
  close();
  const message = typeof e?.message === "string" && e.message !== "" ? e.message : words.t("captureFailed");
  toast(message, { tone: "danger" });
}

onInit((_context, init) => {
  words = strings(init.locale);
  camera = el("ui-icon-button", { icon: "camera", label: words.t("camera") }, [], { press: () => start() });
  send(insert(ROOT_ID, 0, camera), insert(ROOT_ID, 1, capture));
});

onEnvironmentChange((environment, changed) => {
  if (!camera || !changed.includes("locale")) return;
  words = strings(environment.locale);
  send(setProp(camera, "label", words.t("camera")));
});

onViewEvent("capture", (data) => start(handleOf(data)));
