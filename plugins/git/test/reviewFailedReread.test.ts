// A re-read of the review open that fails (views/reviewDiff.ts `ReviewSection.load`, gitTab.ts `load`):
// a read nobody asked for (Git's `changes` notice) leaves the review and the file on screen as they
// were and sends no toast; Refresh (asked) tells the failure in a toast but keeps them too.

import { describe, expect, it } from "vitest";
import { preload } from "./fakeShell.ts";
import { BRANCHES, reviewOf, rowOf, shown, startScreen, tool, type Started } from "./reviewScreenFixtures.ts";

await preload(() => import("../views/tab.ts"));

const FILES = [rowOf("a.ts"), rowOf("b.ts")];

/** The Git tab on the review of FILES, file a.ts shown, and a switch that makes the next reads of the review time out. */
async function start(): Promise<{ started: Started; failing: (on: boolean) => void }> {
  let fail = false;
  const handler = (): unknown => {
    if (fail) throw Object.assign(new Error("plugin timed out"), { code: "timeout" });
    return reviewOf(BRANCHES, structuredClone(FILES));
  };
  const started = await startScreen(FILES, { handlers: { "review.open": handler } });
  expect(shown(started.shell)).toBe("a.ts");
  expect(started.shell.all("ui-diff")).toHaveLength(1);
  return { started, failing: (on) => { fail = on; } };
}

/** The review and the file shown are still on screen: the header's path, the diff, no "not loaded". */
function keptOnScreen(started: Started): void {
  const { shell } = started;
  expect(shown(shell)).toBe("a.ts");
  expect(shell.all("ui-diff")).toHaveLength(1);
  expect(shell.text()).not.toContain("not loaded");
}

describe("a read of the review that fails", () => {
  it("keeps the review and the file on screen and sends no toast when a notice read it", async () => {
    const { started, failing } = await start();
    failing(true);
    started.shell.viewEvent("changes", { fingerprint: "f2" });
    await started.shell.settle();
    expect(started.shell.refused).toEqual([]);
    expect(started.shell.told()).toEqual([]);
    keptOnScreen(started);
  });

  it("keeps the review and the file on screen and sends no toast when a branch notice read it", async () => {
    const { started, failing } = await start();
    failing(true);
    started.shell.viewEvent("branch");
    await started.shell.settle();
    expect(started.shell.told()).toEqual([]);
    keptOnScreen(started);
  });

  it("tells the failure in a toast when the person asked (Refresh), and still keeps the file on screen", async () => {
    const { started, failing } = await start();
    failing(true);
    await tool(started.shell, "refresh");
    expect(started.shell.told("danger")).toHaveLength(1);
    keptOnScreen(started);
  });
});
