// @vitest-environment jsdom
// The panel's splitter stands inside the pane it resizes (ui/frame/PanelChrome.tsx), so it is in a
// landmark (axe's region rule), and still measures the shell's grid around it (Layout.tsx's
// FrameShell, `data-frame-shell`) to bound the width ← and → give.

import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { dockWidth, setDockWidth } from "../src/state/layout";
import { Splitter } from "../src/ui/frame/PanelChrome";

let dispose: (() => void) | undefined;
beforeAll(() => {
  vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } disconnect(): void { /* none */ } });
});
afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; setDockWidth(null); });

describe("the panel's splitter", () => {
  it("is in the pane's landmark and resizes against the shell's grid", async () => {
    const shell = document.createElement("div");
    shell.dataset.frameShell = "";
    shell.style.gridTemplateColumns = "800px 0px 400px 48px";
    Object.defineProperty(shell, "clientWidth", { value: 1248 });
    const pane = document.createElement("aside");
    pane.setAttribute("aria-label", "Conversations");
    shell.append(pane);
    document.body.append(shell);
    dispose = render(() => createComponent(Splitter, {}), pane);
    const bar = pane.querySelector<HTMLElement>('[role="separator"]');
    expect(bar?.closest("aside")).toBe(pane);
    await vi.waitFor(() => { expect(bar?.getAttribute("aria-valuenow")).toBe("400"); });
    bar?.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowLeft", bubbles: true }));
    expect(dockWidth()).toBe(416);
  });
});
