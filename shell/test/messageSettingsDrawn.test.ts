// @vitest-environment jsdom
// Settings › Workspace › Limits › Messages between conversations, drawn (MessageSettings.tsx): the
// card names itself and its one field, which shows the workspace's wait and says its range; Save
// sends the change once and says so, and the field follows the snapshot's patch; a value out of
// range is announced on the field and nothing is sent; a Save the server refuses says why and keeps
// what was typed; Reset, drawn only away from the default, puts it back; another workspace drops
// what was typed. And the Limits page (ThisWorkspace.tsx) draws its cards in their order.

import type { Workspace } from "@bindings/Workspace";
import type { WorkspaceSnapshot } from "@bindings/WorkspaceSnapshot";
import { createComponent, createSignal } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, describe, expect, it, vi } from "vitest";

const setSettings = vi.hoisted(() => vi.fn<(workspace: string, patch: unknown) => Promise<void>>(() => Promise.resolve()));
vi.mock("../src/state/client", async (importOriginal) => ({ ...(await importOriginal<object>()), setSettings }));
// The Limits page's other cards: the idle stop lists the plugins, the head has the workspace picker.
vi.mock("../src/state/plugins", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  usePlugins: () => () => ({ status: "loading", data: undefined, error: null }),
}));
vi.mock("../src/ui/settings/WorkspaceScope", async (importOriginal) => ({ ...(await importOriginal<object>()), WorkspaceScope: () => null }));

import { MESSAGE_ANCHOR, MessageSettings } from "../src/ui/settings/MessageSettings";
import { LimitsPage } from "../src/ui/settings/ThisWorkspace";
import { workspace as fixture } from "./runningFixtures";

const KEY = "messageWaitMinutes";
const LABEL = "Wait for another conversation's answer";

/** The workspace `slug` (`dev` is Dev), waiting `minutes` for another conversation's answer. */
function workspace(slug: string, minutes: number): Workspace {
  const w = fixture(slug);
  return { ...w, settings: { ...w.settings, [KEY]: minutes } };
}

let dispose: (() => void) | undefined;
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
  setSettings.mockReset();
  setSettings.mockImplementation(() => Promise.resolve());
});

function q(host: ParentNode, sel: string): HTMLElement {
  const el = host.querySelector(sel);
  if (!(el instanceof HTMLElement)) throw new Error(`missing ${sel}`);
  return el;
}

/** The text of the elements an `aria-labelledby` or `aria-describedby` of `el` names. */
function named(host: ParentNode, el: Element, attribute: string): string {
  const ids = (el.getAttribute(attribute) ?? "").split(" ").filter((id) => id !== "");
  return ids.map((id) => q(host, `#${id}`).textContent).join(" ");
}

function hostOf(draw: () => ReturnType<typeof createComponent>): HTMLElement {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(draw, host);
  return host;
}

function mount(minutes = 10) {
  const [ws, setWs] = createSignal(workspace("dev", minutes));
  const host = hostOf(() => createComponent(MessageSettings, { get workspace() { return ws(); } }));
  const field = () => {
    const el = q(host, `input[data-setting="${KEY}"]`);
    if (!(el instanceof HTMLInputElement)) throw new Error("the wait is not a field");
    return el;
  };
  const type = (text: string) => {
    const el = field();
    el.value = text;
    el.dispatchEvent(new InputEvent("input", { bubbles: true }));
  };
  const reset = () => {
    const el = q(host, `[data-action="reset-${KEY}"]`);
    if (!(el instanceof HTMLButtonElement)) throw new Error("Reset is not a button");
    return el;
  };
  return {
    host,
    field,
    type,
    reset,
    save: () => { host.querySelector("form")?.requestSubmit(); },
    /** What Save answered under its button. */
    done: () => q(host, "output").textContent,
    /** The snapshot's patch, or another workspace in `?ws=`. */
    show: (slug: string, saved: number) => { setWs(workspace(slug, saved)); },
  };
}

describe("the Messages between conversations card", () => {
  it("names itself, its field and the workspace's wait", () => {
    const { host, field } = mount(25);
    const form = q(host, `form#${MESSAGE_ANCHOR}`);
    expect(named(host, form, "aria-labelledby")).toBe("Messages between conversations");
    expect(q(form, "h2").textContent).toBe("Messages between conversations");
    expect(form.textContent).toContain("How long an agent waits when it sends a message to another conversation and asks for the answer.");

    expect(named(host, field(), "aria-labelledby")).toBe(LABEL);
    expect(field().value).toBe("25");
    expect(field().name).toBe(KEY);
    expect([field().min, field().max, field().step]).toEqual(["1", "240", "1"]);
    expect(field().closest("label")?.textContent).toContain("minutes");
    const hint = named(host, field(), "aria-describedby");
    expect(hint).toContain("waits for its answer");
    expect(hint).toContain("1 to 240. Default 10.");
    expect(field().hasAttribute("aria-invalid")).toBe(false);

    expect(q(form, '[data-action="save-message-settings"]').textContent).toBe("Save");
    // Where it is kept, for which workspace, and when a change counts.
    expect(form.textContent).toContain("not in Dev's files in git. A change applies to the next wait.");
  });

  it("sends the changed wait once, says it saved, then shows the snapshot's value", async () => {
    const { field, type, save, done, show } = mount(10);
    type("30");
    save();
    await vi.waitFor(() => { expect(done()).toBe("Saved."); });
    expect(setSettings.mock.calls).toEqual([["dev", { [KEY]: 30 }]]);
    show("dev", 30);
    expect(field().value).toBe("30");
  });

  it("sends nothing when the field holds the saved wait, and says so", async () => {
    const { save, done } = mount(25);
    save();
    await vi.waitFor(() => { expect(done()).toBe("Nothing to save: these are the values in use."); });
    expect(setSettings).not.toHaveBeenCalled();
  });

  it("announces a wait out of range on its field and sends nothing", async () => {
    const { host, field, type, save, done } = mount(10);
    type("241");
    save();
    const error = await vi.waitFor(() => q(host, `#${MESSAGE_ANCHOR}-${KEY}-error`));
    expect(error.getAttribute("role")).toBe("alert");
    expect(error.textContent).toContain("240 minutes");
    expect(field().getAttribute("aria-invalid")).toBe("true");
    expect(named(host, field(), "aria-describedby")).toContain(error.textContent);
    expect(field().value).toBe("241");
    expect(setSettings).not.toHaveBeenCalled();
    expect(done()).toBe("");
  });

  it("says why a save failed, and keeps what was typed", async () => {
    setSettings.mockImplementationOnce(() => Promise.reject(new Error("the database is locked")));
    const { host, field, type, save, done } = mount(10);
    type("30");
    save();
    const failed = await vi.waitFor(() => q(host, "[data-save-error]"));
    expect(failed.getAttribute("role")).toBe("alert");
    expect(failed.textContent).toBe("The message settings were not saved: the database is locked");
    expect(field().value).toBe("30");
    expect(done()).toBe("");

    // Typing again takes the failure away; the next Save goes through.
    type("31");
    expect(host.querySelector("[data-save-error]")).toBeNull();
    save();
    await vi.waitFor(() => { expect(done()).toBe("Saved."); });
    expect(setSettings).toHaveBeenLastCalledWith("dev", { [KEY]: 31 });
  });

  it("puts the default back with Reset, drawn only away from the default", () => {
    const { host, field, type, reset } = mount(25);
    const resetButton = () => host.querySelector(`[data-action="reset-${KEY}"]`);
    // Its name starts with its words and says which setting.
    expect(reset().getAttribute("aria-label")).toBe(`Reset to default: ${LABEL}`);
    expect(reset().textContent).toBe("Reset to default");
    reset().click();
    expect(field().value).toBe("10");
    expect(resetButton()).toBeNull();
    // The focus is not lost with the button: it goes to the field reset.
    expect(document.activeElement).toBe(field());
    // Reset alone saves nothing: the workspace waits 25 minutes until Save.
    expect(setSettings).not.toHaveBeenCalled();
    type("11");
    expect(resetButton()).not.toBeNull();
  });

  it("drops what was typed when the page moves to another workspace", async () => {
    const { field, type, save, done, show } = mount(10);
    type("99");
    show("diet", 45);
    expect(field().value).toBe("45");
    save();
    await vi.waitFor(() => { expect(done()).toBe("Nothing to save: these are the values in use."); });
    expect(setSettings).not.toHaveBeenCalled();
  });
});

describe("Settings › Workspace › Limits", () => {
  it("draws the Messages card between the per-turn cap and Claude Code, with the workspace's wait", () => {
    const snapshot = { workspace: workspace("dev", 45) } as unknown as WorkspaceSnapshot;
    const host = hostOf(() => createComponent(LimitsPage, { snapshot }));
    const page = q(host, '[data-settings-page="limits"]');
    expect(q(page, "h1").textContent).toBe("Limits");
    const cards = [...page.querySelectorAll("form")].map((f) => f.id);
    const at = cards.indexOf(MESSAGE_ANCHOR);
    expect(cards[at - 1]).toBe("per-turn-cap");
    expect(cards[at + 1]).toBe("claude-settings");
    expect(cards.slice(at + 2, at + 5)).toEqual(["command-settings", "idle-stop", "activity-retention"]);
    const field = q(page, `#${MESSAGE_ANCHOR} input[data-setting="${KEY}"]`);
    expect(field instanceof HTMLInputElement && field.value).toBe("45");
    // The idle stop's list of plugins is folded until opened.
    expect(q(page, "#idle-stop [aria-expanded]").getAttribute("aria-expanded")).toBe("false");
  });
});
