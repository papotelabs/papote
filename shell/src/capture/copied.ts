// What tells the person their screenshot reached the clipboard: the sketch modal closes on Copy,
// so a toast says it worked. Nothing is said for a failed copy (the modal stays open and shows why)
// nor for a cancel.

import { toasts } from "../state/toasts";
import { captureText } from "./strings";

/** The toasts' owner: a second copy's toast replaces the first's. */
const OWNER = {};

/** The toast "Copied to the clipboard", signed `from` (the plugin whose capture it was). */
export function copiedToast(from: string): void {
  toasts.pushView(OWNER, "copied", from, { text: captureText("sketch.copied"), tone: "success" }, null);
}
