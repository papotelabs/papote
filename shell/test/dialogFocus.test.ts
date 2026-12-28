// @vitest-environment jsdom
// Where a dialog's focus first lands: the body's first enabled field, else the safe button (the
// footer's first, never a danger one), the ✕ only when there is nothing else; a body drawn late is
// followed until the person acts, and a control marked autofocus keeps the focus.

import { afterEach, describe, expect, it } from "vitest";
import { firstFocus } from "../src/ui/lib/dialogFocus";

afterEach(() => { document.body.innerHTML = ""; });

/** A dialog as the library draws it: the ✕ in the head, then the body. The ✕ has the focus. */
function dialogOf(body: string): { dialog: HTMLDialogElement; body: HTMLElement; focused: () => string | undefined } {
  document.body.innerHTML = `<dialog open><button data-t="x"></button><div class="ui-dialog-body">${body}</div></dialog>`;
  const dialog = document.querySelector("dialog");
  const inner = dialog?.querySelector<HTMLElement>(".ui-dialog-body");
  if (!dialog || !inner) throw new Error("no dialog");
  dialog.querySelector<HTMLElement>("[data-t=x]")?.focus();
  return { dialog, body: inner, focused: () => (document.activeElement as HTMLElement | null)?.dataset.t };
}
const FOOT = `<div class="ui-dialog-foot"><button data-t="cancel"></button><button data-t="ok"></button></div>`;
/** Lets the MutationObserver's callback run. */
const drawn = () => Promise.resolve();

describe("a dialog's first focus", () => {
  it("goes to the first enabled field of the body", () => {
    const d = dialogOf(`<button data-t="help"></button><input disabled data-t="off"><input type="hidden"><textarea data-t="text"></textarea>${FOOT}`);
    firstFocus(d.dialog);
    expect(d.focused()).toBe("text");
  });

  it("goes to the footer's first button when there is no field, never to a danger one", () => {
    const d = dialogOf(`<button data-t="help"></button>${FOOT}`);
    firstFocus(d.dialog);
    expect(d.focused()).toBe("cancel");
    const danger = dialogOf(`<div class="ui-dialog-foot"><button data-tone="danger" data-t="delete"></button><button disabled data-t="off"></button></div>`);
    firstFocus(danger.dialog);
    expect(danger.focused()).toBe("x");
    const link = dialogOf(`<a href="#a" data-t="link"></a>`);
    firstFocus(link.dialog);
    expect(link.focused()).toBe("link");
  });

  it("leaves the focus on a control marked autofocus, and does nothing without a body", () => {
    const d = dialogOf(`<input data-t="first"><input autofocus data-t="auto">`);
    d.dialog.querySelector<HTMLElement>("[data-t=auto]")?.focus();
    firstFocus(d.dialog);
    expect(d.focused()).toBe("auto");
    document.body.innerHTML = `<dialog open><button data-t="x"></button></dialog>`;
    const bare = document.querySelector("dialog");
    if (!bare) throw new Error("no dialog");
    expect(() => { firstFocus(bare)(); }).not.toThrow();
  });

  it("follows a body drawn after the dialog opened", async () => {
    const d = dialogOf("");
    firstFocus(d.dialog);
    expect(d.focused()).toBe("x");
    d.body.insertAdjacentHTML("beforeend", FOOT);
    await drawn();
    expect(d.focused()).toBe("cancel");
    d.body.insertAdjacentHTML("afterbegin", `<input data-t="name">`);
    await drawn();
    expect(d.focused()).toBe("name");
    // A field has it: the watch is over, a later field takes nothing.
    d.body.insertAdjacentHTML("afterbegin", `<input data-t="later">`);
    await drawn();
    expect(d.focused()).toBe("name");
  });

  it("stops following once the person moved the focus, pressed a key, or the dialog closed", async () => {
    const moved = dialogOf(FOOT);
    firstFocus(moved.dialog);
    moved.dialog.querySelector<HTMLElement>("[data-t=ok]")?.focus();
    moved.body.insertAdjacentHTML("afterbegin", `<input data-t="name">`);
    await drawn();
    expect(moved.focused()).toBe("ok");

    const keyed = dialogOf(FOOT);
    firstFocus(keyed.dialog);
    keyed.dialog.dispatchEvent(new KeyboardEvent("keydown", { key: "Tab", bubbles: true }));
    keyed.body.insertAdjacentHTML("afterbegin", `<input data-t="name">`);
    await drawn();
    expect(keyed.focused()).toBe("cancel");

    const closed = dialogOf(FOOT);
    firstFocus(closed.dialog)();
    closed.body.insertAdjacentHTML("afterbegin", `<input data-t="name">`);
    await drawn();
    expect(closed.focused()).toBe("cancel");
  });
});
