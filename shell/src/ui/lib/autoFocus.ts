// A control that takes focus when it is shown: a rename field, a dialog's first field
// (`ui-text-field` `autoFocus`, the inline rename of `ui-tab`), its text selected; an icon button
// put back when an editor closes (`ui-icon-button` `autoFocus`). A control in a closed `<dialog>`
// is not shown yet: the `autofocus` attribute has the dialog's `showModal()` focus it, and the
// first focus after that selects a field's text (the text the dialog writes as it opens too),
// each time the dialog opens. A control of a plugin's view gives its view's root: the focus moves
// only as focusGate.ts allows.

import { onCleanup } from "solid-js";
import { viewMayFocus } from "./focusGate";

/** What may take the focus on its own: a field (its text selected) or a button. */
export type AutoFocusable = HTMLInputElement | HTMLTextAreaElement | HTMLButtonElement;

function selectText(el: AutoFocusable): void {
  if (!(el instanceof HTMLButtonElement)) el.select();
}

/** Focuses `el` and selects its text (a field's). */
export function focusAndSelect(el: AutoFocusable): void {
  el.focus({ preventScroll: true });
  selectText(el);
}

/** Whether `el` is drawn (in the page, not in a closed dialog nor under `display: none`). */
export function isShown(el: Element): boolean {
  return el.isConnected && el.getClientRects().length > 0;
}

/**
 * Called in the control's `ref`, within its owner: focuses it (and selects a field's text) once
 * it is on the page and drawn, else on the first focus a dialog gives it as it opens. `viewRoot`:
 * the root of the plugin's view the control belongs to; absent for the shell's own controls.
 */
export function autoFocusField(el: AutoFocusable, viewRoot?: () => Element | undefined): void {
  el.autofocus = true;
  let armed = true;
  const onFocus = () => {
    if (!armed) return;
    armed = false;
    selectText(el);
    // A dialog that writes the field's value as it opens (a rename's current name) does so after
    // this focus, in the same update, and a new value drops the selection: select once more when
    // that update is over.
    queueMicrotask(() => { if (document.activeElement === el) selectText(el); });
  };
  // Each time its dialog closes, the next opening selects again.
  const rearm = () => { armed = true; };
  el.addEventListener("focus", onFocus);
  let dialog: HTMLDialogElement | null = null;
  const frame = requestAnimationFrame(() => {
    dialog = el.closest("dialog");
    dialog?.addEventListener("close", rearm);
    if (!armed || !isShown(el) || document.activeElement === el) return;
    if (viewRoot && !viewMayFocus(el, viewRoot())) return;
    focusAndSelect(el);
  });
  onCleanup(() => {
    cancelAnimationFrame(frame);
    el.removeEventListener("focus", onFocus);
    dialog?.removeEventListener("close", rearm);
  });
}
