// The URL check panel keeps its nodes across a check (review M2 and L8): the settings form is not
// rebuilt when a check starts or ends, so the minutes being typed and the focus stay; Check now is
// the same node before, during and after its check, only its label and state change.

import { describe, expect, it, vi } from "vitest";
import type { Handler } from "./fakeShell.ts";
import { URL, act, answer, button, open, panelLifecycle, settled, shell } from "./panelHarness.ts";

panelLifecycle();

/** A `url.check` that answers each call when the test says so. */
function heldChecks() {
  const pending: ((v: unknown) => void)[] = [];
  const handler: Handler = () => new Promise((resolve) => { pending.push(resolve); });
  return { pending, handler, releaseAll: () => { for (const p of pending) p(answer()); } };
}

describe("the settings form while a check runs", () => {
  it("is not rebuilt when the check starts or ends", async () => {
    const held = heldChecks();
    await open({ "url.check": held.handler }, { url: URL }, { held: true });
    await vi.waitFor(() => { expect(held.pending).toHaveLength(1); });
    // The check is held: wait for the form itself, not for the shell to settle.
    shell.event(button("Panel settings"), "press");
    await vi.waitFor(() => { expect(shell.all("ui-number-field")).toHaveLength(1); });
    const url = shell.one("ui-text-field").id;
    const minutes = shell.one("ui-number-field").id;
    const inserts = shell.records.filter((r) => r.op === "insert").length;
    held.pending[0]?.(answer());
    await settled();
    expect(shell.one("ui-text-field").id).toBe(url);
    expect(shell.one("ui-number-field").id).toBe(minutes);
    expect(shell.records.filter((r) => r.op === "insert")).toHaveLength(inserts);
    held.releaseAll();
  });

  it("keeps the fields when a save is refused, and says why on the address", async () => {
    await open({ "url.check": () => answer() }, { url: URL });
    await act(button("Panel settings"));
    const url = shell.one("ui-text-field").id;
    const minutes = shell.one("ui-number-field").id;
    await act(shell.one("ui-text-field"), "input", { value: "ftp://x.test", seq: 1 });
    await act(shell.byText("ui-button", "Save"));
    expect(shell.one("ui-text-field")).toMatchObject({ id: url, props: { error: "Type an http or https address, without a user or password." } });
    expect(shell.one("ui-number-field").id).toBe(minutes);
  });

  it("shows a failed save in the form, with Save turned back on", async () => {
    await open({ "url.check": () => answer() }, { url: URL }, { host: () => ({ code: "denied", message: "no dashboard" }) });
    await act(button("Panel settings"));
    const minutes = shell.one("ui-number-field").id;
    await act(shell.byText("ui-button", "Save"));
    expect(shell.text()).toContain("The settings could not be saved");
    expect(shell.byText("ui-button", "Save").props.disabled).toBe(false);
    expect(shell.one("ui-number-field").id).toBe(minutes);
  });
});

describe("Check now", () => {
  it("is the same node before, during and after its check", async () => {
    const held = heldChecks();
    await open({ "url.check": held.handler }, { url: URL }, { held: true, columns: 2 });
    await vi.waitFor(() => { expect(held.pending).toHaveLength(1); });
    held.pending[0]?.(answer());
    await vi.waitFor(() => { expect(shell.all("ui-status")).toHaveLength(1); });
    const now = button("Check now").id;
    shell.event(button("Check now"), "press");
    await vi.waitFor(() => { expect(button("Checking…").props.disabled).toBe(true); });
    expect(button("Checking…").id).toBe(now);
    expect(shell.textOf(button("Checking…"))).toBe("Checking…");
    held.pending[1]?.(answer({ title: "Again" }));
    await vi.waitFor(() => { expect(button("Check now").props.disabled).toBe(false); });
    expect(button("Check now").id).toBe(now);
    expect(shell.textOf(button("Check now"))).toBe("Check now");
  });

  it("is the same node in one column too", async () => {
    const held = heldChecks();
    await open({ "url.check": held.handler }, { url: URL }, { held: true, columns: 1 });
    await vi.waitFor(() => { expect(held.pending).toHaveLength(1); });
    held.pending[0]?.(answer());
    await vi.waitFor(() => { expect(shell.all("ui-status")).toHaveLength(1); });
    const now = button("Check now").id;
    shell.event(button("Check now"), "press");
    await vi.waitFor(() => { expect(button("Checking…").id).toBe(now); });
    held.pending[1]?.(answer());
    await vi.waitFor(() => { expect(button("Check now").id).toBe(now); });
  });
});
