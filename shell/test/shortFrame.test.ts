// @vitest-environment jsdom
// A phone sideways (740×360): the top bar, the status bar and the bottom bar left the pane too
// little height, and the conversation's composer (Attach, Done, End, Send) slid under the two
// bars below. In a compact window under 32rem high the frame now scrolls as a whole and the shell
// keeps the window's height (ui/frame/Layout.tsx), so every bar is in the flow, none over the pane.
// jsdom lays nothing out: the classes and the `short` variant are the contract.

import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, describe, expect, it } from "vitest";
import tailwind from "../src/styles/tailwind.css?raw";
import { BREAKPOINTS, SHORT_BELOW, expandBreakpoints } from "../src/styles/breakpoints";
import { APP_FRAME, FrameShell } from "../src/ui/frame/Layout";

let dispose: (() => void) | undefined;
afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; });

describe("a short phone window", () => {
  it("is Tailwind's `short:`, a window under bp(short) high", () => {
    expect(tailwind).toMatch(/@custom-variant short \{\s*@media \(height < bp\(short\)\) \{\s*@slot;/);
    expect(expandBreakpoints("@media (height < bp(short))")).toBe("@media (height < 32rem)");
  });

  it("is under 32rem high: a phone sideways is short, one upright is not", () => {
    const below = SHORT_BELOW * 16;
    expect(below).toBe(512);
    expect(360).toBeLessThan(below);
    for (const tall of [640, 844]) expect(tall).toBeGreaterThanOrEqual(below);
    // 740px is compact: the rule applies to the phone layout, with its bottom bar.
    expect(740).toBeLessThan(BREAKPOINTS.regular * 16);
  });

  it("scrolls the frame, which clips as before everywhere else", () => {
    const classes = APP_FRAME.split(" ");
    expect(classes).toEqual(expect.arrayContaining(["block-dvh", "overflow-clip", "max-regular:short:overflow-y-auto"]));
    expect(classes.filter((c) => c.includes("short:"))).toEqual(["max-regular:short:overflow-y-auto"]);
  });

  it("keeps the shell the window's height, so the pane's foot is in reach above the bars", () => {
    const host = document.createElement("div");
    document.body.append(host);
    dispose = render(() => createComponent(FrameShell, { workspace: "w", get children() { return "x"; } }), host);
    const shell = host.querySelector<HTMLElement>("[data-frame-shell]");
    const classes = shell?.className.split(" ") ?? [];
    expect(classes).toEqual(expect.arrayContaining(["flex-1", "min-block-0", "max-regular:short:min-block-[100dvh]"]));
  });
});
