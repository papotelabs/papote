// @vitest-environment jsdom
// The top bar's nodes in the order each width draws them (ui/frame/Topbar.tsx, barLayout.ts), so
// the keyboard meets them in the order they are seen, with no CSS `order` and no positive tabindex;
// a width change keeps the focus on the control it moved.

import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";

vi.mock("../src/state/client", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../src/state/client")>()),
  workspaces: { status: "ready", error: null, list: [] },
}));
vi.mock("../src/state/browserAuth", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../src/state/browserAuth")>()),
  signedInBrowser: () => true,
}));
vi.mock("../src/state/router", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../src/state/router")>()),
  route: () => ({ name: "home" }),
  navigate: () => undefined,
}));

/** A window `width` rem wide, as matchMedia answers the bar's two queries; `resize` fires their changes. */
const media = vi.hoisted(() => {
  const listeners = new Set<() => void>();
  let width = 80;
  return {
    set: (w: number) => { width = w; },
    resize: (w: number) => { width = w; for (const l of listeners) l(); },
    matchMedia: (query: string) => {
      const under = Number(/width < ([\d.]+)rem/.exec(query)?.[1] ?? "0");
      return {
        get matches() { return width < under; },
        addEventListener: (_: string, l: () => void) => { listeners.add(l); },
        removeEventListener: (_: string, l: () => void) => { listeners.delete(l); },
      };
    },
  };
});

const { Topbar } = await import("../src/ui/frame/Topbar");

let dispose: (() => void) | undefined;
beforeAll(() => {
  vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } disconnect(): void { /* none */ } });
  vi.stubGlobal("matchMedia", media.matchMedia);
});
afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; });

function bar(widthRem: number): HTMLElement {
  media.set(widthRem);
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(Topbar, { workspace: null, settings: false }), host);
  const header = host.querySelector<HTMLElement>("[data-topbar]");
  if (!header) throw new Error("no bar");
  return header;
}

/** The bar's landmarks, in the page's order. */
function order(header: HTMLElement): string[] {
  const parts = header.querySelectorAll<HTMLElement>('[data-part="history-nav"], #workspace-switcher, [data-part="bar-tools"], [data-part="bar-break"], [data-part="bar-tabs"], [data-action="sign-out-topbar"]');
  return Array.from(parts, (p) => p.dataset.part ?? p.dataset.action ?? p.id);
}

describe("the top bar's order", () => {
  it("is the order it is drawn in, at each width", () => {
    // The break, hidden but under 44rem, has no box of its own at these widths; Sign out is in the tools there.
    expect(order(bar(80))).toEqual(["history-nav", "workspace-switcher", "bar-break", "bar-tabs", "bar-tools", "sign-out-topbar"]);
    dispose?.();
    expect(order(bar(46))).toEqual(["history-nav", "workspace-switcher", "bar-break", "bar-tools", "sign-out-topbar", "bar-tabs"]);
    dispose?.();
    // Under 44rem it ends the second row, after Back and Forward.
    expect(order(bar(24))).toEqual(["workspace-switcher", "bar-tools", "bar-break", "history-nav", "sign-out-topbar", "bar-tabs"]);
  });

  it("follows the window, the focused control keeping the focus, with no positive tabindex", () => {
    const header = bar(80);
    const gear = header.querySelector<HTMLElement>('[data-action="open-settings"]');
    gear?.focus();
    media.resize(24);
    expect(order(header)).toEqual(["workspace-switcher", "bar-tools", "bar-break", "history-nav", "sign-out-topbar", "bar-tabs"]);
    expect(document.activeElement).toBe(gear);
    const back = header.querySelector<HTMLElement>('[data-part="history-nav"] button');
    back?.removeAttribute("disabled");
    back?.focus();
    media.resize(80);
    expect(order(header)[0]).toBe("history-nav");
    expect(document.activeElement).toBe(back);
    expect(header.querySelector("[tabindex]:not([tabindex='0']):not([tabindex='-1'])")).toBeNull();
  });
});
