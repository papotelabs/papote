// The Review screen's v key (the manifest's command `review-viewed`) while the backend has not
// answered a mark yet (views/reviewDiff.ts): the screen moves on at once, so quick presses mark one
// file after another.

import { describe, expect, it, vi } from "vitest";
import { FakeShell, preload } from "./fakeShell.ts";
import { rowOf, shown, startScreen, texts } from "./reviewScreenFixtures.ts";

await preload(() => import("../views/tab.ts"));

/** A `review.mark` that records the paths it is sent and answers once `release` is called. */
function heldMark(): { sent: string[]; release: () => void; handler: (args: Record<string, unknown>) => Promise<unknown> } {
  let release: () => void = () => undefined;
  const gate = new Promise<void>((resolve) => { release = resolve; });
  const sent: string[] = [];
  const handler = async (args: Record<string, unknown>): Promise<unknown> => {
    sent.push(String(args.path));
    await gate;
    return { state: "ok", key: "k", path: args.path, review: "reviewed", id: `id-${String(args.path)}` };
  };
  return { sent, release: () => release(), handler };
}

async function pressV(shell: FakeShell): Promise<void> {
  shell.viewEvent("review-viewed");
  await shell.settle();
}

describe("v before the backend answers", () => {
  it("moves on at once, so a second press marks the next file", async () => {
    const mark = heldMark();
    const { shell } = await startScreen([rowOf("a.ts"), rowOf("b.ts"), rowOf("c.ts")], { handlers: { "review.mark": mark.handler } });
    shell.holdCalls();
    await pressV(shell);
    expect(shown(shell)).toBe("b.ts");
    await pressV(shell);
    expect(shown(shell)).toBe("c.ts");
    expect(mark.sent).toEqual(["a.ts", "b.ts"]);
    mark.release();
    await vi.waitFor(() => expect(texts(shell)).toContain("1 file left to view"));
    expect(shown(shell)).toBe("c.ts");
  });

  it("does nothing for a file whose mark is still on its way", async () => {
    const mark = heldMark();
    const { shell } = await startScreen([rowOf("a.ts")], { handlers: { "review.mark": mark.handler } });
    shell.holdCalls();
    await pressV(shell);
    await pressV(shell);
    expect(mark.sent).toEqual(["a.ts"]);
    mark.release();
    await vi.waitFor(() => expect(shell.all("ui-empty")).toHaveLength(1));
  });
});
