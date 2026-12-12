// @vitest-environment jsdom
// The navigation and feedback families, drawn (ui/lib/nav, ui/lib/feedback):
// - a toolbar is one tab stop the arrows move along; a toolbar and a breadcrumb hand the caller's
//   `ref` their element once (the spread does), not twice;
// - a split button's group has a name;
// - a busy Confirm or FormDialog is not closed by Escape, and a busy Confirm shows a spinner;
// - a Disclosure names the body it controls only while the body is there.

import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { Confirm, Disclosure, FormDialog } from "../src/ui/lib/feedback/Feedback";
import { Breadcrumb } from "../src/ui/lib/nav/Breadcrumb";
import { SplitButton } from "../src/ui/lib/nav/SplitButton";
import { Toolbar } from "../src/ui/lib/nav/Toolbar";

let dispose: (() => void) | undefined;
beforeAll(() => {
  if (typeof HTMLDialogElement.prototype.showModal !== "function") {
    HTMLDialogElement.prototype.showModal = function showModal(this: HTMLDialogElement) { this.open = true; };
    HTMLDialogElement.prototype.close = function close(this: HTMLDialogElement) { this.open = false; };
  }
});
afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; });

function mount(draw: () => unknown): HTMLElement {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => draw() as Element, host);
  return host;
}

const key = (el: Element, k: string) => { el.dispatchEvent(new KeyboardEvent("keydown", { key: k, bubbles: true, cancelable: true })); };

describe("a toolbar", () => {
  const items = [
    { key: "bold", label: "Bold", icon: "bold", iconOnly: true },
    { key: "italic", label: "Italic", icon: "italic", iconOnly: true, disabled: true },
    { key: "link", label: "Link", icon: "link", iconOnly: true },
  ];

  it("is one tab stop, and the arrows move along its entries past a disabled one", () => {
    const host = mount(() => createComponent(Toolbar, { label: "Format", items }));
    const bar = host.querySelector("[role=toolbar]");
    const live = (k: string) => host.querySelector<HTMLElement>(`[data-live] [data-key="${k}"]`);
    if (!bar) throw new Error("no toolbar");
    expect([live("bold")?.tabIndex, live("italic")?.tabIndex, live("link")?.tabIndex]).toEqual([0, -1, -1]);
    live("bold")?.focus();
    key(document.activeElement ?? bar, "ArrowRight");
    expect(document.activeElement).toBe(live("link"));
    expect([live("bold")?.tabIndex, live("link")?.tabIndex]).toEqual([-1, 0]);
    key(document.activeElement ?? bar, "Home");
    expect(document.activeElement).toBe(live("bold"));
  });

  it("hands the caller's ref its element, once", () => {
    const got: HTMLElement[] = [];
    const host = mount(() => createComponent(Toolbar, { label: "Format", items, ref: (el: HTMLElement) => { got.push(el); } }));
    expect(got).toEqual([host.querySelector("[role=toolbar]")]);
  });
});

describe("a breadcrumb", () => {
  it("hands the caller's ref its element, once", () => {
    const got: HTMLElement[] = [];
    const host = mount(() => createComponent(Breadcrumb, { label: "Path", items: [{ key: "a", label: "a" }], ref: (el: HTMLElement) => { got.push(el); } }));
    expect(got).toEqual([host.querySelector("nav")]);
  });
});

describe("a split button", () => {
  it("names its group by its main action when the caller gave no name", () => {
    const host = mount(() => createComponent(SplitButton, { text: "Start", options: [{ key: "stop", label: "Stop" }] }));
    expect(host.querySelector("fieldset")?.getAttribute("aria-label")).toBe("Start");
  });
});

describe("a busy dialog", () => {
  const escape = (host: HTMLElement) => { host.ownerDocument.querySelector("dialog")?.dispatchEvent(new Event("cancel", { cancelable: true })); };

  it("Confirm is not closed by Escape, and shows a spinner", () => {
    const onClose = vi.fn();
    const host = mount(() => createComponent(Confirm, { open: true, title: "Delete?", busy: true, onConfirm: () => undefined, onClose }));
    escape(host);
    expect(onClose).not.toHaveBeenCalled();
    expect(document.querySelector("dialog .ui-spinner")).not.toBeNull();
  });

  it("FormDialog is not closed by Escape; once idle it is", () => {
    const onClose = vi.fn();
    const host = mount(() => createComponent(FormDialog, { open: true, title: "Rename", busy: true, onSubmit: () => undefined, onClose }));
    escape(host);
    expect(onClose).not.toHaveBeenCalled();
    dispose?.();
    const idle = mount(() => createComponent(FormDialog, { open: true, title: "Rename", onSubmit: () => undefined, onClose }));
    escape(idle);
    expect(onClose).toHaveBeenCalledWith("escape");
  });
});

describe("a disclosure", () => {
  it("names the body it controls only while the body is drawn", () => {
    const closed = mount(() => createComponent(Disclosure, { label: "More", open: false, onToggle: () => undefined, children: "Body" }));
    expect(closed.querySelector("button")?.hasAttribute("aria-controls")).toBe(false);
    dispose?.();
    const open = mount(() => createComponent(Disclosure, { label: "More", open: true, onToggle: () => undefined, children: "Body" }));
    const id = open.querySelector("button")?.getAttribute("aria-controls");
    expect(id && document.getElementById(id)?.textContent).toBe("Body");
  });
});
