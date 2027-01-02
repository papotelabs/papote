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
// A dev build: its pill is drawn, after the logo or, under 44rem, on the second row.
vi.mock("../src/state/flavour", () => ({ flavour: () => "dev" }));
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

function bar(widthRem: number, settings = false): HTMLElement {
  media.set(widthRem);
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(Topbar, { workspace: null, settings }), host);
  const header = host.querySelector<HTMLElement>("[data-topbar]");
  if (!header) throw new Error("no bar");
  return header;
}

/** The bar's landmarks, in the page's order. */
function order(header: HTMLElement): string[] {
  const parts = header.querySelectorAll<HTMLElement>('[data-part="dev-pill"], [data-part="history-nav"], #workspace-switcher, [data-part="bar-search"], [data-part="bar-tools"], [data-part="bar-break"], [data-part="bar-tabs"], [data-action="sign-out-topbar"]');
  return Array.from(parts, (p) => p.dataset.part ?? p.dataset.action ?? p.id);
}

describe("the top bar's order", () => {
  it("is the order it is drawn in, at each width", () => {
    // The break, hidden but under 44rem, has no box of its own at these widths; Sign out is in the
    // tools there. From regular width the search field stands between the start and the end, and
    // the tabs are not in the bar (the tabs rail holds them, TabsRail.tsx).
    expect(order(bar(80))).toEqual(["dev-pill", "history-nav", "workspace-switcher", "bar-break", "bar-search", "bar-tools", "sign-out-topbar"]);
    dispose?.();
    expect(order(bar(46))).toEqual(["dev-pill", "history-nav", "workspace-switcher", "bar-break", "bar-tools", "sign-out-topbar", "bar-tabs"]);
    dispose?.();
    // Under 44rem Sign out ends the second row, after Back and Forward and the dev pill: the
    // first row's room goes to the workspace's name (a 360px phone showed "Ho…" for Home).
    expect(order(bar(24))).toEqual(["workspace-switcher", "bar-tools", "bar-break", "history-nav", "dev-pill", "sign-out-topbar", "bar-tabs"]);
  });

  it("keeps the utilities together at the bar's end from regular width: no auto margin among them", () => {
    // An auto margin in the end column takes its free room, leaving the items before it by the search.
    const header = bar(80);
    const end = header.querySelector<HTMLElement>('[data-part="bar-end"]');
    expect(end?.querySelector('[data-action="open-settings"]')).not.toBeNull();
    const pushed = [...(end?.querySelectorAll<HTMLElement>("*") ?? [])].filter((el) =>
      [...el.classList].some((c) => /^(regular:|wide:)?m[se]-auto$/.test(c) || /^(regular:|wide:)?mx-auto$/.test(c)),
    );
    expect(pushed.map((el) => el.dataset.action ?? el.dataset.part ?? el.tagName)).toEqual([]);
    // Below regular width the gear still ends the row.
    expect(header.querySelector('[data-action="open-settings"]')?.classList.contains("max-regular:ms-auto")).toBe(true);
  });

  it("marks the gear on a Settings page by its icon's colour alone, a box on hover only", () => {
    const gear = bar(80, true).querySelector<HTMLElement>('[data-action="open-settings"]');
    expect(gear?.getAttribute("aria-current")).toBe("page");
    expect([...(gear?.classList ?? [])].filter((c) => c.startsWith("aria-[current=page]:"))).toEqual(["aria-[current=page]:text-[var(--core)]"]);
  });

  it("moves the dev pill back after the logo when the window widens, keeping its focus", () => {
    const header = bar(24);
    const pill = header.querySelector<HTMLElement>('[data-part="dev-pill"]');
    pill?.focus();
    media.resize(80);
    expect(order(header).slice(0, 2)).toEqual(["dev-pill", "history-nav"]);
    expect(header.querySelector('[data-part="dev-pill"]')).toBe(pill);
    expect(document.activeElement).toBe(pill);
  });

  it("follows the window, the focused control keeping the focus, with no positive tabindex", () => {
    const header = bar(80);
    const gear = header.querySelector<HTMLElement>('[data-action="open-settings"]');
    gear?.focus();
    media.resize(24);
    expect(order(header)).toEqual(["workspace-switcher", "bar-tools", "bar-break", "history-nav", "dev-pill", "sign-out-topbar", "bar-tabs"]);
    expect(document.activeElement).toBe(gear);
    const back = header.querySelector<HTMLElement>('[data-part="history-nav"] button');
    back?.removeAttribute("disabled");
    back?.focus();
    media.resize(80);
    expect(order(header).slice(0, 2)).toEqual(["dev-pill", "history-nav"]);
    expect(document.activeElement).toBe(back);
    expect(header.querySelector("[tabindex]:not([tabindex='0']):not([tabindex='-1'])")).toBeNull();
  });
});
