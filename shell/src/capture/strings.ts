// `ui-capture`'s words (the veil, the sketch modal, its errors), in one place by key: the shell
// has no i18n layer yet (wiki: UI component guidelines, "What exists"), so this is their English
// catalogue. They are the shell's words, never the plugin's. Values go in by named placeholder.

import type { Pen, Tool } from "./annotations";

const EN = {
  "veil.label": "Select an area to capture",
  "veil.hint": "Drag over the area to capture. Enter takes the whole window, Esc cancels.",
  "veil.hintScreen": "Drag over the area to capture. Enter takes the whole screen, Esc cancels.",
  "veil.capturing": "Capturing the window…",
  "veil.capturingScreen": "Capturing the screen…",
  "veil.windowOnly": "Only Papote's window was captured on this system.",
  "sketch.title": "Screenshot",
  "sketch.help": "Draw, add shapes or text, to point at what is wrong.",
  "sketch.canvas": "The screenshot, with what you drew on it",
  "sketch.tools": "Tool",
  "sketch.pens": "Colour",
  "sketch.text": "Text to add",
  "sketch.undo": "Undo",
  "sketch.cancel": "Cancel",
  "sketch.copy": "Copy",
  "sketch.copyHint": "Copy to the clipboard, to paste into a conversation",
  "sketch.copying": "Copying…",
  "sketch.copied": "Copied to the clipboard",
  "tool.pen": "Pen",
  "tool.rectangle": "Rectangle",
  "tool.ellipse": "Ellipse",
  "tool.arrow": "Arrow",
  "tool.text": "Text",
  "pen.red": "Red",
  "pen.yellow": "Yellow",
  "pen.green": "Green",
  "pen.blue": "Blue",
  "error.no-permission": "This plugin may not take screenshots: it was not granted {missing}.",
  "error.no-gesture": "A screenshot starts only right after you press or type something.",
  "error.busy": "Another screenshot is being taken.",
  "error.capture": "Could not capture the window: {reason}",
  "error.captureScreen": "Could not capture the screen: {reason}",
  "error.gone": "The screenshot taken with the key is gone: it was used already or is older than 30 seconds.",
  "key.taken": "{keys} is held by another program. It works only while Papote is in front.",
  "key.failed": "The system-wide key of “{title}” could not be set: {reason}",
  "key.from": "Keyboard shortcuts",
  "error.png": "The browser could not turn the screenshot into a PNG.",
  "error.noClipboard": "This browser cannot put an image on the clipboard.",
  "error.clipboard": "Could not copy the screenshot to the clipboard: {reason}",
} as const;

export type CaptureStringKey = keyof typeof EN;

/** The text of `key`, its `{name}` placeholders filled from `values`. */
export function captureText(key: CaptureStringKey, values: Record<string, string> = {}): string {
  return EN[key].replace(/\{(\w+)\}/g, (whole, name: string) => values[name] ?? whole);
}

/** A tool's name. */
export function toolName(tool: Tool): string {
  return captureText(`tool.${tool}`);
}

/** A colour's name. */
export function penName(pen: Pen): string {
  return captureText(`pen.${pen}`);
}
