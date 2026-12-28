// @vitest-environment jsdom
// The parts a few views share: the labels beside a program (ui/plugins/ProgramLabels.tsx), a line
// of permissions (ui/settings/PermissionItem.tsx), and what stands in place of a view that has not
// drawn or failed (ui/plugins/viewChrome.tsx).

import { createComponent, createSignal } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, describe, expect, it } from "vitest";
import type { ViewState } from "../src/plugins/runtime";
import { LARGE_WORDS, RUNS_AS_YOU } from "../src/state/sandboxLines";
import type { PermissionRow } from "../src/state/storePage";
import { ProgramLabels } from "../src/ui/plugins/ProgramLabels";
import { ViewProgress, isDrawn } from "../src/ui/plugins/viewChrome";
import { PermissionItem } from "../src/ui/settings/PermissionItem";

let dispose: (() => void) | undefined;
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
});

function mount(view: () => unknown): HTMLElement {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(view as () => HTMLElement, host);
  return host;
}

describe("ProgramLabels", () => {
  it("draws nothing for a program the core did not flag", () => {
    const host = mount(() => createComponent(ProgramLabels, { flag: null }));
    expect(host.innerHTML).toBe("");
  });

  it("says the program runs commands as the person", () => {
    const host = mount(() => createComponent(ProgramLabels, { flag: { name: "git", large: null } }));
    expect(host.querySelector("[data-program]")?.getAttribute("data-program")).toBe("git");
    expect(host.textContent).toBe(RUNS_AS_YOU);
    expect(host.querySelector("[data-large]")).toBeNull();
  });

  it("adds the large-permission warning when the core classed the program", () => {
    const host = mount(() => createComponent(ProgramLabels, { flag: { name: "sudo", large: "elevation" } }));
    expect(host.querySelector("[data-large]")?.textContent).toBe(LARGE_WORDS.elevation);
  });
});

describe("PermissionItem", () => {
  const row: PermissionRow = { key: "network", icon: "globe", title: "Network", values: ["a.example", "b.example"], note: "Only these hosts", from: "" };

  it("draws the title, each value the way the caller says, and the note", () => {
    const host = mount(() => createComponent(PermissionItem, { row, value: (v: string) => `[${v}]` }));
    const item = host.querySelector("li");
    expect(item?.getAttribute("data-permission")).toBe("network");
    expect(item?.querySelector("b")?.textContent).toBe("Network");
    expect(item?.textContent).toContain("[a.example][b.example]");
    expect(item?.textContent).toContain("Only these hosts");
  });

  it("leaves the note out when there is none", () => {
    const host = mount(() => createComponent(PermissionItem, { row: { ...row, note: null }, value: (v: string) => v }));
    expect(host.textContent).not.toContain("Only these hosts");
  });
});

describe("isDrawn", () => {
  it("is true only for a running view that drew", () => {
    const states: ViewState[] = [{ kind: "loading" }, { kind: "running", drawn: false }, { kind: "running", drawn: true }, { kind: "failed", reason: "x" }];
    expect(states.map(isDrawn)).toEqual([false, false, true, false]);
  });
});

describe("ViewProgress", () => {
  const base = { plugin: "acme", pluginName: "Acme", path: "views/main.js", slot: "shell.tab", viewId: "main", onReload: () => undefined } as const;

  it("shows a loading line until the view draws, then nothing", () => {
    const [state, setState] = createSignal<ViewState>({ kind: "running", drawn: false });
    const host = mount(() => createComponent(ViewProgress, { ...base, get state() { return state(); } }));
    expect(host.querySelector("output")?.textContent).toBe("Loading Acme's view…");
    setState({ kind: "running", drawn: true });
    expect(host.querySelector("output")).toBeNull();
  });

  it("shows the plugin's own pending content in place of the loading line", () => {
    const pending = document.createElement("i");
    pending.textContent = "Wait";
    const host = mount(() => createComponent(ViewProgress, { ...base, state: { kind: "loading" }, pending }));
    expect(host.querySelector("output")).toBeNull();
    expect(host.querySelector("i")?.textContent).toBe("Wait");
  });

  it("says why the view failed, with Reload", () => {
    let reloaded = 0;
    const host = mount(() => createComponent(ViewProgress, { ...base, state: { kind: "failed", reason: "It broke." }, onReload: () => { reloaded += 1; } }));
    expect(host.textContent).toContain("It broke.");
    Array.from(host.querySelectorAll("button")).find((b) => /reload/i.test(b.textContent))?.click();
    expect(reloaded).toBe(1);
  });
});
