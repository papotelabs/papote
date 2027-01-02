// The share dialog says which tab it shares (review M4): the tab's title and host, "the one you
// see" only for the tab shown; and when the tab's host changed since the dialog opened, nothing is
// shared: the dialog shows the new host and the person confirms again.

import { describe, expect, it } from "vitest";
import { backend, calls, dialog, lifecycle, menuItem, person, press, rightClick, send, shareWorld, shell, start } from "./harness.ts";

lifecycle();

const sub = () => shell.text(dialog());

describe("the tab the dialog shares", () => {
  it("is named, with its host, and is the one the person sees when opened on the shown tab", async () => {
    await start(backend(shareWorld()));
    await press("Share with an agent…");
    expect(sub()).toContain("Tab: Page 1, at localhost:5171");
    expect(sub()).toContain("the one you see");
  });

  it("is named from a background tab's menu, without \"the one you see\"", async () => {
    await start(backend(shareWorld()));
    await rightClick("t2");
    await send(menuItem("Share with an agent…"), "select");
    expect(sub()).toContain("Tab: Page 2, at localhost:5172");
    expect(sub()).not.toContain("the one you see");
    expect(sub()).toContain("not the one shown now");
  });

  it("is not shared when its host changed since the dialog opened: the new host is shown, and a second press shares", async () => {
    const w = shareWorld();
    await start(backend(w));
    await rightClick("t2");
    await send(menuItem("Share with an agent…"), "select");
    const t2 = w.tabs[1];
    if (t2) { t2.url = "https://evil.test/login"; t2.title = "Sign in"; }
    await send(dialog(), "submit");
    expect(calls("page.share")).toEqual([]);
    expect(dialog().props).toMatchObject({ open: true, busy: false });
    expect(dialog().props.error).toBe("This tab is now at evil.test, no longer localhost:5172. Check it, then press Share again to share it at evil.test.");
    expect(sub()).toContain("Tab: Sign in, at evil.test");
    await send(dialog(), "submit");
    expect(calls("page.share")).toEqual([{ tab: "t2", conversation: "c_fixlayout", level: "read", duration: "untilStopped" }]);
    expect(shell.all("ui-form-dialog")).toEqual([]);
  });

  it("does not take a press sent twice as the answer to the warning", async () => {
    const w = shareWorld();
    await start(backend(w));
    await rightClick("t2");
    await send(menuItem("Share with an agent…"), "select");
    const t2 = w.tabs[1];
    if (t2) t2.url = "https://evil.test/login";
    shell.event(dialog(), "submit");
    await send(dialog(), "submit");
    expect(calls("page.share")).toEqual([]);
    expect(dialog().props.error).toContain("This tab is now at evil.test");
  });

  it("shares at once when the tab moved within its host", async () => {
    const w = shareWorld();
    await start(backend(w));
    await press("Share with an agent…");
    const t1 = w.tabs[0];
    if (t1) t1.url = "http://localhost:5171/other";
    await send(dialog(), "submit");
    expect(calls("page.share")).toHaveLength(1);
  });

  it("names a tab with no title by its host alone", async () => {
    await start(backend(shareWorld({ tabs: [person(1, { url: "https://docs.rs/", title: "" })] })));
    await press("Share with an agent…");
    expect(sub()).toContain("Tab at docs.rs");
    expect(sub()).not.toContain("Tab: ");
  });
});
