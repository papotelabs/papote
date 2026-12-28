// Where a dialog's focus first lands. The browser's own choice is its first control, the ✕ of the
// head; a dialog is opened to fill a field or to answer, so: the first enabled field of the body,
// else the safe button (Cancel: the footer's first, never a danger button), and the ✕ only when
// the body holds neither. A control marked `autofocus` keeps the focus the browser gave it. A
// view's dialog may draw its body after it opens: the body is watched until a field has the
// focus, or the person presses a key or the pointer in the dialog, or has moved the focus.

const FIELDS = "input:not([disabled]):not([type=hidden]), textarea:not([disabled]), select:not([disabled])";
const BUTTONS = "button:not([disabled]):not([data-tone=danger]), a[href]";

/** Focuses the first of `list` that takes it (one that is not drawn does not). */
function focusFirstOf(list: Iterable<HTMLElement>): boolean {
  for (const el of list) {
    el.focus({ preventScroll: true });
    if (document.activeElement === el) return true;
  }
  return false;
}

/** Moves the focus as the rule says; true once a field has it (nothing better can come). */
function place(body: HTMLElement): boolean {
  if (focusFirstOf(body.querySelectorAll<HTMLElement>(FIELDS))) return true;
  const buttons = [...body.querySelectorAll<HTMLElement>(BUTTONS)];
  focusFirstOf([...buttons.filter((b) => b.closest(".ui-dialog-foot") !== null), ...buttons]);
  return false;
}

/** Called once `dialog` is shown; answers what ends the watch (the dialog closes). */
export function firstFocus(dialog: HTMLDialogElement): () => void {
  const body = dialog.querySelector<HTMLElement>(".ui-dialog-body");
  const given = document.activeElement;
  if (!body || (given !== null && given !== dialog && dialog.contains(given) && given.matches("[autofocus]"))) return () => undefined;
  if (place(body)) return () => undefined;
  // What holds the focus by this file's doing or the browser's: anything else is the person's choice.
  let ours = document.activeElement;
  const done = new AbortController();
  const stop = () => { done.abort(); };
  const watch = new MutationObserver(() => {
    const now = document.activeElement;
    if ((now !== ours && now !== dialog && now !== document.body) || place(body)) stop();
    else ours = document.activeElement;
  });
  watch.observe(body, { childList: true, subtree: true });
  done.signal.addEventListener("abort", () => { watch.disconnect(); });
  dialog.addEventListener("keydown", stop, { signal: done.signal });
  dialog.addEventListener("pointerdown", stop, { signal: done.signal });
  return stop;
}
