// @vitest-environment jsdom
// The library's Dialog and PathField, drawn: a press that starts inside a dialog and is released on
// its backdrop (selecting text in a field) does not close it, while a press and release on the
// backdrop does; two path fields that both show an error each point at their own message.

import { createComponent, createSignal } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { Dialog } from "../src/ui/lib/Dialog";
import type { FileBrowser } from "../src/ui/lib/fileBrowse";
import { PathField } from "../src/ui/lib/PathField";

let dispose: (() => void) | undefined;
beforeAll(() => {
  vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } disconnect(): void { /* none */ } });
  // jsdom's <dialog> may lack the modal calls: a plain open is enough here.
  if (typeof HTMLDialogElement.prototype.showModal !== "function") {
    HTMLDialogElement.prototype.showModal = function showModal(this: HTMLDialogElement) { this.open = true; };
    HTMLDialogElement.prototype.close = function close(this: HTMLDialogElement) { this.open = false; };
  }
});
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
});

function mount(draw: () => unknown): HTMLElement {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => draw() as Element, host);
  return host;
}

/** A press: `pointerdown` (a PointerEvent where jsdom has one), bubbling as the browser's does. */
function press(el: Element): void {
  const init = { bubbles: true, cancelable: true, composed: true };
  el.dispatchEvent(typeof PointerEvent === "function" ? new PointerEvent("pointerdown", init) : new MouseEvent("pointerdown", init));
}
function click(el: Element): void {
  el.dispatchEvent(new MouseEvent("click", { bubbles: true, cancelable: true, composed: true }));
}

describe("a dialog's backdrop", () => {
  function openDialog() {
    const onClose = vi.fn<(reason: string) => void>();
    const host = mount(() => createComponent(Dialog, {
      open: true,
      title: "Rename",
      onClose,
      get children() {
        const field = document.createElement("input");
        field.setAttribute("data-test", "field");
        return field;
      },
    }));
    const dialog = host.querySelector("dialog");
    const field = host.querySelector("[data-test=field]");
    if (!dialog || !field) throw new Error("no dialog");
    return { dialog, field, onClose };
  }

  it("does not close on a drag that starts inside and ends on the backdrop", () => {
    const { dialog, field, onClose } = openDialog();
    press(field);
    // The release lands on the backdrop: the browser clicks the common ancestor, the dialog.
    click(dialog);
    expect(onClose).not.toHaveBeenCalled();
  });

  it("closes on a press and a release both on the backdrop, and only then", () => {
    const { dialog, field, onClose } = openDialog();
    press(dialog);
    click(dialog);
    expect(onClose.mock.calls).toEqual([["outside"]]);
    // A press on the backdrop, then a click inside: the field's, not the backdrop's.
    press(dialog);
    click(field);
    // A later click on the dialog with no press of its own does not close it either.
    click(dialog);
    expect(onClose).toHaveBeenCalledTimes(1);
  });
});

describe("two path fields with an error each", () => {
  it("give each error its own id, and each field describes itself by its own", () => {
    const browser = { scoped: false } as unknown as FileBrowser;
    const [errors, setErrors] = createSignal<[string | null, string | null]>([null, null]);
    const host = mount(() => [
      createComponent(PathField, { label: "Source", mode: "file", browser, get error() { return errors()[0]; } }),
      createComponent(PathField, { label: "Target", mode: "file", browser, get error() { return errors()[1]; } }),
    ]);
    // The errors come after both fields were made (a server refusing the saved values).
    setErrors(["Source is missing", "Target is missing"]);
    const messages = [...host.querySelectorAll<HTMLElement>("[data-part=path-error]")];
    expect(messages.map((m) => m.textContent)).toEqual(["Source is missing", "Target is missing"]);
    expect(new Set(messages.map((m) => m.id)).size).toBe(2);
    const inputs = [...host.querySelectorAll<HTMLLabelElement>(".ui-path-field > label")].map((l) => document.getElementById(l.htmlFor));
    expect(inputs).toHaveLength(2);
    inputs.forEach((input, i) => {
      expect(input?.getAttribute("aria-describedby")?.split(" ")).toContain(messages[i]?.id);
    });
  });
});
