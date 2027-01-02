// What the URL check panel (views/panel/urlcheck.ts) keeps of itself, per panel: its settings form
// open with what was typed, until Save or Cancel, and its one-column Details fold. Its last result
// is urlcheckKept.test.ts's.

import { describe, expect, it, vi } from "vitest";
import { act, button, open, panelLifecycle, refusal, settled, shell } from "./panelHarness.ts";

panelLifecycle();

const check = { "url.check": () => ({ nope: true }) };

/** Stops the panel as the shell does when its dashboard is left, once what it keeps is written. */
async function leave(): Promise<Map<string, unknown>> {
  shell.dispose();
  await settled();
  return shell.state;
}

describe("the URL check panel's kept state", () => {
  it("comes back with its form open and what was typed in it, and forgets it on Cancel", async () => {
    await open(check);
    await act(shell.byText("ui-button", "Set the URL"));
    await act(shell.one("ui-text-field"), "input", { value: "localhost:30", seq: 1 });
    await act(shell.one("ui-number-field"), "change", { value: 7 });
    const state = await leave();
    expect(state.get("urlcheck.form")).toEqual([["p_1", { url: "localhost:30", minutes: 7 }]]);
    await open(check, {}, { state });
    expect(shell.one("ui-text-field").props.value).toBe("localhost:30");
    expect(shell.one("ui-number-field").props.value).toBe(7);
    await act(shell.byText("ui-button", "Cancel"));
    expect(shell.state.has("urlcheck.form")).toBe(false);
  });

  it("keeps the interval but never an address with a user part, a query or a fragment", async () => {
    await open(check, { url: "http://localhost:5173/", minutes: 5 });
    await act(button("Panel settings"));
    await act(shell.one("ui-text-field"), "input", { value: "https://example.test/health?key=1", seq: 1 });
    await act(shell.one("ui-number-field"), "change", { value: 9 });
    const state = await leave();
    const form = state.get("urlcheck.form") as [string, Record<string, unknown>][];
    expect(form.length).toBe(1);
    expect("url" in (form[0]?.[1] ?? {})).toBe(false);
    await open(check, { url: "http://localhost:5173/", minutes: 5 }, { state });
    expect(shell.one("ui-text-field").props.value).toBe("http://localhost:5173/");
    expect(shell.one("ui-number-field").props.value).toBe(9);
  });

  it("forgets the form once saved", async () => {
    await open(check, {}, { state: new Map([["urlcheck.form", [["p_1", { url: "docs.rs", minutes: 5 }]]]]) });
    await act(shell.byText("ui-button", "Save"));
    expect(shell.configs).toEqual([{ url: "https://docs.rs", minutes: 5 }]);
    expect(shell.state.has("urlcheck.form")).toBe(false);
  });

  it("reads only a form shaped as kept, and keeps another panel's apart", async () => {
    await open(check, {}, { state: new Map([["urlcheck.form", [["p_1", { url: 5 }], ["p_2", { url: "x", minutes: 2 }]]]]) });
    expect(shell.all("ui-text-field")).toEqual([]);
    expect(shell.one("ui-empty").props.title).toBe("No URL to check");
  });

  it("keeps the one-column Details fold open", async () => {
    const fails = { "url.check": () => { throw refusal("failed", "browser.check: could not open http://127.0.0.1:59999/: net::ERR_CONNECTION_REFUSED"); } };
    await open(fails, { url: "http://127.0.0.1:59999/" }, { columns: 1 });
    await act(shell.one("ui-disclosure"), "toggle", { open: true });
    const state = await leave();
    await open(fails, { url: "http://127.0.0.1:59999/" }, { columns: 1, state });
    expect(shell.one("ui-disclosure").props.open).toBe(true);
    await act(shell.one("ui-disclosure"), "toggle", { open: false });
    expect(shell.state.has("urlcheck.details")).toBe(false);
    expect(button("Check now")).toBeTruthy();
  });

  it("draws the fold open over the last failure restored, before the new check answers", async () => {
    const url = "http://127.0.0.1:59999/";
    await open({ "url.check": () => { throw refusal("failed", `browser.check: could not open ${url}: net::ERR_CONNECTION_REFUSED`); } }, { url }, { columns: 1 });
    await act(shell.one("ui-disclosure"), "toggle", { open: true });
    const state = await leave();
    // The new check never answers: what shows is the failure kept from before (lastChecks.ts).
    await open({ "url.check": () => new Promise(() => {}) }, { url }, { columns: 1, state, held: true });
    await vi.waitFor(() => { expect(shell.all("ui-disclosure").map((d) => d.props.open)).toEqual([true]); });
  });
});
