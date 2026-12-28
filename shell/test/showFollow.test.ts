// @vitest-environment jsdom
// Following a `show:` link (wiki: Show links, "What the shell does"): the ring finds the element
// anywhere in the document, opens the `<details>` around it, rings it once when two callers ask
// (the link and Settings' own fragment), and says so when it is not drawn in time.

import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { LinkedText } from "../src/ui/links/LinkedText";
import { RING_MS, RING_WAIT_MS, ring } from "../src/state/links";
import { navigate } from "../src/state/router";
import { followShow, showHref, showWhere } from "../src/state/showFollow";
import { toasts } from "../src/state/toasts";

const scrolled: Element[] = [];

beforeEach(() => {
  vi.useFakeTimers();
  scrolled.length = 0;
  Element.prototype.scrollIntoView = function (this: Element) { scrolled.push(this); };
  vi.stubGlobal("requestAnimationFrame", (cb: FrameRequestCallback) => { cb(0); return 0; });
  // jsdom has no CSS.escape; an anchor's charset needs none.
  vi.stubGlobal("CSS", { escape: (s: string) => s });
});

afterEach(() => {
  vi.useRealTimers();
  vi.unstubAllGlobals();
  document.body.innerHTML = "";
  for (const t of [...toasts.list]) toasts.dismiss(t.id);
});

/** Lets the MutationObserver's callbacks run. */
const observed = async () => { await Promise.resolve(); await Promise.resolve(); };

describe("ring", () => {
  it("finds an element outside the work area when told the whole document, and opens the <details> around it", () => {
    document.body.innerHTML = `<main id="settings"><details id="advanced"><summary>Advanced</summary><section id="sources">x</section></details></main>`;
    ring('[data-anchor="sources"], [id="sources"]', null);
    const el = document.getElementById("sources");
    expect(el?.hasAttribute("data-link-ring")).toBe(true);
    expect(document.querySelector("details")?.open).toBe(true);
    vi.advanceTimersByTime(RING_MS);
    expect(el?.hasAttribute("data-link-ring")).toBe(false);
  });

  it("opens a section with no growing before it scrolls into it, and leaves its durations as they were", () => {
    document.body.innerHTML = `<details><summary>Advanced</summary><section id="closed"></section></details>`;
    const details = document.querySelector("details") as HTMLDetailsElement;
    const laidOut: unknown[] = [];
    details.getBoundingClientRect = () => {
      laidOut.push([details.open, details.style.getPropertyValue("--panel-dur"), details.style.getPropertyValue("--panel-fade"), scrolled.length]);
      return document.body.getBoundingClientRect();
    };
    ring('[id="closed"]', null);
    expect(laidOut).toEqual([[true, "0s", "0s", 0]]);
    expect(details.style.length).toBe(0);
    expect(scrolled.map((el) => el.id)).toEqual(["closed"]);
  });

  it("rings an element once when two callers ask while it rings", () => {
    document.body.innerHTML = `<section id="approval-levels"></section>`;
    ring('[id="approval-levels"]', null);
    ring('[id="approval-levels"]', "settings");
    expect(scrolled).toHaveLength(1);
    vi.advanceTimersByTime(RING_MS);
    ring('[id="approval-levels"]', null);
    expect(scrolled).toHaveLength(2);
  });

  it("waits for an element drawn later, or set its anchor later, and does not call onMissing then", async () => {
    const missing = vi.fn();
    ring('[data-anchor="runner.add-script"]', null, missing);
    const button = document.createElement("button");
    document.body.append(button);
    await observed();
    expect(button.hasAttribute("data-link-ring")).toBe(false);
    button.setAttribute("data-anchor", "runner.add-script");
    await observed();
    expect(button.hasAttribute("data-link-ring")).toBe(true);
    vi.advanceTimersByTime(RING_WAIT_MS);
    expect(missing).not.toHaveBeenCalled();
  });

  it("calls onMissing once nothing is drawn in time", () => {
    const missing = vi.fn();
    ring('[id="nowhere"]', null, missing);
    vi.advanceTimersByTime(RING_WAIT_MS - 1);
    expect(missing).not.toHaveBeenCalled();
    vi.advanceTimersByTime(1);
    expect(missing).toHaveBeenCalledOnce();
  });
});

describe("the chip a message draws", () => {
  it("is a link with its label and address, and a plain press opens it and rings the anchor", () => {
    const host = document.createElement("div");
    document.body.append(host);
    const section = document.createElement("section");
    section.id = "approval-levels";
    document.body.append(section);
    navigate("/w/dev?c=c_1", { replace: true });
    const dispose = render(() => createComponent(LinkedText, { text: "See [Approval levels](show:/settings/agents?ws=dev#approval-levels) or [[show:/w/dev#bell]]." }), host);
    const chips = host.querySelectorAll<HTMLAnchorElement>('a[data-link-state="show"]');
    expect(chips).toHaveLength(2);
    const [levels, bell] = [chips[0], chips[1]];
    expect(levels?.textContent).toBe("Approval levels");
    expect(bell?.textContent).toBe("bell");
    expect(levels?.querySelector('[data-icon="map-pin"]')).not.toBeNull();
    // The open conversation is kept, so Copy link and a new window land where a press does.
    expect(levels?.getAttribute("href")).toBe("/settings/agents?ws=dev&c=c_1#approval-levels");
    levels?.dispatchEvent(new MouseEvent("click", { bubbles: true, cancelable: true, button: 0 }));
    expect(window.location.pathname + window.location.search + window.location.hash).toBe("/settings/agents?ws=dev&c=c_1#approval-levels");
    expect(section.hasAttribute("data-link-ring")).toBe(true);
    dispose();
  });

  it("leaves a modified click to the browser", () => {
    const host = document.createElement("div");
    document.body.append(host);
    navigate("/w/dev", { replace: true });
    const dispose = render(() => createComponent(LinkedText, { text: "[[show:/conversations]]" }), host);
    const chip = host.querySelector("a");
    const click = new MouseEvent("click", { bubbles: true, cancelable: true, button: 0, ctrlKey: true });
    chip?.dispatchEvent(click);
    expect(window.location.pathname).toBe("/w/dev");
    dispose();
  });
});

describe("followShow", () => {
  it("keeps the open conversation and puts the anchor in the fragment", () => {
    expect(showHref({ route: "/settings/agents?ws=dev", anchor: "approval-levels" }, "?c=c_1")).toBe("/settings/agents?ws=dev&c=c_1#approval-levels");
    expect(showHref({ route: "/conversations", anchor: null }, "")).toBe("/conversations");
    expect(showWhere({ route: "/settings/agents?ws=dev", anchor: null })).toBe("/settings/agents");
    expect(showWhere({ route: "/", anchor: null })).toBe("Home");
  });

  it("goes to the route and rings the anchor", () => {
    document.body.innerHTML = `<header><button id="bell">Bell</button></header>`;
    followShow({ route: "/w/dev", anchor: "bell" });
    expect(window.location.pathname).toBe("/w/dev");
    expect(window.location.hash).toBe("#bell");
    expect(document.getElementById("bell")?.hasAttribute("data-link-ring")).toBe(true);
  });

  it("says so when the element is not found, leaving the page open", () => {
    followShow({ route: "/settings/agents?ws=dev", anchor: "gone" });
    vi.advanceTimersByTime(RING_WAIT_MS);
    expect(window.location.pathname).toBe("/settings/agents");
    const shown = toasts.list.map((t) => (t.kind === "view" ? t.view.text : ""));
    expect(shown).toEqual(["Opened /settings/agents, but the element was not found: it may be hidden or this version of the page changed."]);
  });
});
