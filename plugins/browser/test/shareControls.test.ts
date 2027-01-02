// What the tab menu (views/tabMenu.ts) and the share dialog (views/shareDialog.ts) turn off, and
// when: nothing is shared with no conversation chosen, nor twice while a share runs.

import { describe, expect, it, vi } from "vitest";
import { shareable } from "../views/tabMenu.ts";
import { agentPage, backend, calls, dialog, lifecycle, menuItem, modelTab, person, rightClick, send, share, shareWorld as world, shell, slowCalls, start } from "./harness.ts";

lifecycle();

const disabled = () => Object.fromEntries(shell.all("ui-menu-item").map((i) => [i.props.label, i.props.disabled === true]));

describe("shareable", () => {
  it.each(["http://a.test/", "https://docs.rs/", "HTTPS://A.TEST/", "http://localhost:5173/"])("lets %s be shared", (url) => {
    expect(shareable(modelTab({ url }))).toBe(true);
  });

  it.each(["", "about:blank", "chrome-error://chromewebdata/", "ftp://a.test/", "file:///x", "https:/a.test"])("never shares %j", (url) => {
    expect(shareable(modelTab({ url }))).toBe(false);
  });

  it("never shares an agent's page, even on a web address", () => {
    expect(shareable(modelTab({ id: "c_a", agent: "c_a", url: "https://docs.rs/" }))).toBe(false);
  });
});

describe("the tab menu", () => {
  it("turns nothing off on a web page among others", async () => {
    await start(backend(world()));
    await rightClick("t1");
    expect(disabled()).toEqual({ Reload: false, Duplicate: false, "Share with an agent…": false, Close: false, "Close your other tabs": false });
  });

  it("turns Reload off on a closed tab, which may still be duplicated and closed", async () => {
    await start(backend(world({ tabs: [person(1, { closed: true }), person(2)] })));
    await rightClick("t1");
    expect(disabled()).toMatchObject({ Reload: true, Duplicate: false, Close: false });
  });

  it("does not count an agent's page as another tab to close", async () => {
    await start(backend(world({ tabs: [person(1), agentPage("c_fixlayout")] })));
    await rightClick("t1");
    expect(disabled()["Close your other tabs"]).toBe(true);
    await rightClick("c_fixlayout");
    // From the agent's page it would close every tab of the person's: it is off there (an agent's page can only be closed).
    expect(disabled()["Close your other tabs"]).toBe(true);
  });

  it("offers Stop sharing only on a shared tab, turned on", async () => {
    await start(backend(world({ tabs: [person(1, { shares: [share("read")] }), person(2)] })));
    await rightClick("t1");
    expect(disabled()["Stop sharing"]).toBe(false);
    await rightClick("t2");
    expect(disabled()).not.toHaveProperty("Stop sharing");
  });

  it("turns Share off on a new tab", async () => {
    await start(backend(world({ tabs: [person(1, { url: "about:blank", title: "" }), person(2)] })));
    await rightClick("t1");
    expect(disabled()["Share with an agent…"]).toBe(true);
  });
});

describe("the share dialog", () => {
  async function openDialog(over: Parameters<typeof backend>[1] = {}): Promise<void> {
    await start(backend(world(), over));
    await rightClick("t1");
    await send(menuItem("Share with an agent…"), "select");
  }

  it("turns Share off when no conversation is chosen, sends nothing, and on again once one is", async () => {
    await openDialog();
    expect(dialog().props.submitDisabled).toBe(false);
    await send(shell.one("ui-select"), "change", { value: "" });
    expect(dialog().props.submitDisabled).toBe(true);
    await send(dialog(), "submit");
    expect(calls("page.share")).toEqual([]);
    expect(dialog().props.busy).toBeUndefined();
    await send(shell.one("ui-select"), "change", { value: "c_other" });
    expect(dialog().props.submitDisabled).toBe(false);
  });

  it("is busy while the share runs, with no error, and goes once it is done", async () => {
    const slow = slowCalls({ tabs: [person(1, { shares: [share("read")] }), person(2)], active: "t1" });
    await openDialog({ "page.share": slow.handler });
    shell.event(dialog(), "submit");
    await vi.waitFor(() => { expect(dialog().props.busy).toBe(true); });
    expect(dialog().props.error).toBeUndefined(); // `null` removes the prop, as in the shell
    slow.pending[0]?.resolve();
    await vi.waitFor(() => { expect(shell.all("ui-form-dialog")).toEqual([]); });
    expect(calls("page.share")).toHaveLength(1);
  });

  it("clears the last refusal when shared again, and turns busy off after each", async () => {
    let refuse = true;
    await openDialog({ "page.share": () => { if (refuse) throw new Error("not now"); return { tabs: [person(1), person(2)], active: "t1" }; } });
    await send(dialog(), "submit");
    expect(dialog().props).toMatchObject({ busy: false, error: "not now" });
    refuse = false;
    await send(dialog(), "submit");
    expect(shell.all("ui-form-dialog")).toEqual([]);
  });
});
