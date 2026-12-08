// @vitest-environment jsdom
// The consent guard: a press on a card in the consent layer counts only when it is trusted, the
// control is visible, and nothing covers it in the layer's root or in the page; a refused press
// is stopped before the card hears it (wiki: Plugin sandbox › The line).

import { afterEach, describe, expect, it, vi } from "vitest";
import { guardPresses, pressAllowed, pressPoint, type PressDeps } from "../src/ui/consent/consentGuard";

afterEach(() => { document.body.innerHTML = ""; });

/** A closed root holding a card frame with a button (a span inside it) and a form. */
function layer() {
  const host = document.createElement("div");
  document.body.append(host);
  const root = host.attachShadow({ mode: "closed" });
  const card = document.createElement("div");
  card.setAttribute("data-card", "k1");
  const button = document.createElement("button");
  const label = document.createElement("span");
  label.textContent = "Confirm";
  button.append(label);
  const form = document.createElement("form");
  const field = document.createElement("input");
  form.append(field);
  card.append(button, form);
  root.append(card);
  return { host, root, card, button, label, form, field };
}

function deps(host: Element, over: Partial<PressDeps> & { under?: Element } = {}): PressDeps {
  const { under, ...rest } = over;
  return {
    trusted: () => true,
    visible: () => true,
    rootHit: () => (under ? [under] : []),
    pageHit: () => [host],
    host,
    ...rest,
  };
}

const click = (detail = 1, x = 10, y = 20) => new MouseEvent("click", { bubbles: true, composed: true, cancelable: true, detail, clientX: x, clientY: y });

describe("pressAllowed", () => {
  it("takes a trusted press on the visible, uncovered button, or on its inside", () => {
    const { host, button, label } = layer();
    expect(pressAllowed(click(), button, deps(host, { under: button }))).toBe(true);
    expect(pressAllowed(click(), button, deps(host, { under: label }))).toBe(true);
  });

  it("refuses an untrusted press", () => {
    const { host, button } = layer();
    expect(pressAllowed(click(), button, deps(host, { under: button, trusted: (e) => e.isTrusted }))).toBe(false);
  });

  it("refuses a press on a button that is not visible", () => {
    const { host, button } = layer();
    expect(pressAllowed(click(), button, deps(host, { under: button, visible: () => false }))).toBe(false);
  });

  it("refuses a press where something else of the root is on top", () => {
    const { host, button, card } = layer();
    expect(pressAllowed(click(), button, deps(host, { under: card }))).toBe(false);
    expect(pressAllowed(click(), button, deps(host))).toBe(false);
  });

  it("refuses a press where something of the page covers the layer", () => {
    const { host, button } = layer();
    const overlay = document.createElement("div");
    document.body.append(overlay);
    expect(pressAllowed(click(), button, deps(host, { under: button, pageHit: () => [overlay, host] }))).toBe(false);
  });

  it("refuses when a check throws (a browser without it)", () => {
    const { host, button } = layer();
    expect(pressAllowed(click(), button, deps(host, { under: button, pageHit: () => { throw new Error("none"); } }))).toBe(false);
  });

  it("hit-tests the pointer's place, or the button's centre for a keyboard's click", () => {
    const { host, button } = layer();
    vi.spyOn(button, "getBoundingClientRect").mockReturnValue(DOMRect.fromRect({ x: 100, y: 200, width: 40, height: 20 }));
    expect(pressPoint(click(1, 5, 6), button)).toEqual({ x: 5, y: 6 });
    expect(pressPoint(click(0, 0, 0), button)).toEqual({ x: 120, y: 210 });
    const seen: [number, number][] = [];
    pressAllowed(click(0), button, deps(host, { rootHit: (x, y) => { seen.push([x, y]); return [button]; } }));
    expect(seen).toEqual([[120, 210]]);
  });
});

describe("guardPresses", () => {
  it("stops a refused click before the card hears it, and says so for that card", () => {
    const { host, root, button } = layer();
    const heard = vi.fn();
    button.addEventListener("click", heard);
    const refused = vi.fn<(card: string) => void>();
    const stop = new AbortController();
    guardPresses(root, () => deps(host, { under: button, trusted: (e) => e.isTrusted }), { refused, taken: vi.fn() }, stop.signal);
    const event = click();
    button.dispatchEvent(event);
    expect(heard).not.toHaveBeenCalled();
    expect(event.defaultPrevented).toBe(true);
    expect(refused).toHaveBeenCalledWith("k1");
    stop.abort();
  });

  it("lets a taken click through", () => {
    const { host, root, button } = layer();
    const heard = vi.fn();
    button.addEventListener("click", heard);
    const taken = vi.fn<(card: string) => void>();
    const stop = new AbortController();
    guardPresses(root, () => deps(host, { under: button }), { refused: vi.fn(), taken }, stop.signal);
    button.dispatchEvent(click());
    expect(heard).toHaveBeenCalledTimes(1);
    expect(taken).toHaveBeenCalledWith("k1");
    stop.abort();
    // Once stopped, a press is not judged any more.
    button.dispatchEvent(click());
    expect(taken).toHaveBeenCalledTimes(1);
  });

  it("refuses a form's submit that a script made", () => {
    const { host, root, form } = layer();
    const submitted = vi.fn((e: Event) => { e.preventDefault(); });
    form.addEventListener("submit", submitted);
    const refused = vi.fn<(card: string) => void>();
    const stop = new AbortController();
    guardPresses(root, () => deps(host, { trusted: (e) => e.isTrusted }), { refused, taken: vi.fn() }, stop.signal);
    form.dispatchEvent(new Event("submit", { bubbles: true, cancelable: true }));
    expect(submitted).not.toHaveBeenCalled();
    expect(refused).toHaveBeenCalledWith("k1");
    stop.abort();
  });

  it("leaves presses outside any card alone", () => {
    const { host, root } = layer();
    const loose = document.createElement("button");
    root.append(loose);
    const heard = vi.fn();
    loose.addEventListener("click", heard);
    const refused = vi.fn<(card: string) => void>();
    const stop = new AbortController();
    guardPresses(root, () => deps(host, { trusted: () => false }), { refused, taken: vi.fn() }, stop.signal);
    loose.dispatchEvent(click());
    expect(heard).toHaveBeenCalledTimes(1);
    expect(refused).not.toHaveBeenCalled();
    stop.abort();
  });
});
