// The Review screen's guards (views/reviewDiff.ts, reviewPaneList.ts, reviewMarking.ts): a mark is
// only ever of a diff that was on screen; one refused because the file changed reads the review
// again; a file the pane opens while the review is read is opened once it is; the pane's filter
// lasts only while a pane answers; a folder change drops the marks on their way.

import { describe, expect, it, vi } from "vitest";
import type { FakeBackend } from "./fakeBackend.ts";
import { FakeShell, preload } from "./fakeShell.ts";
import { BRANCHES, QUERY, closePane, held, key, mainAction, marks, navText, paneOpens, paneTells, reviewOf, rowOf, shown, sidesOf, startScreen, texts } from "./reviewScreenFixtures.ts";
import { initView } from "./worktreeFixtures.ts";

await preload(() => import("../views/tab.ts"));

const FLAT = [rowOf("a.ts"), rowOf("b.ts"), rowOf("c.ts")];
const opens = (b: FakeBackend): number => b.reviewCalls.filter((c) => c.handler === "review.open").length;
const viewedSwitch = (s: FakeShell): Record<string, unknown> => s.one("ui-switch", { label: "Viewed" }).props;

describe("a mark while the file's diff is read", () => {
  it("is not made, by v or by the switch, until the diff is on screen; then it is the one of what was shown", async () => {
    const gate = held();
    let backend: FakeBackend | null = null;
    const file = async (args: Record<string, unknown>): Promise<unknown> => {
      if (args.path === "b.ts") await gate.wait();
      return backend?.handlers()["review.file"]?.(args);
    };
    const started = await startScreen(FLAT, { handlers: { "review.file": file } });
    const s = started.shell;
    backend = started.backend;
    s.holdCalls();
    await key(s, "next");
    expect(shown(s)).toBe("b.ts");
    // b.ts is still being read: a quick v v, the main button and the switch mark nothing.
    await key(s, "viewed");
    await key(s, "viewed");
    expect(viewedSwitch(s)).toMatchObject({ checked: false, disabled: true });
    expect(s.one("ui-button", { tone: "primary" }).props.disabled).toBe(true);
    s.event(s.one("ui-switch", { label: "Viewed" }), "change", { checked: true });
    await s.settle();
    expect([marks(backend), shown(s)]).toEqual([[], "b.ts"]);
    gate.release();
    await vi.waitFor(() => expect(viewedSwitch(s).disabled).toBe(false));
    await key(s, "viewed");
    expect(marks(backend).map((m) => [m.path, m.id])).toEqual([["b.ts", "id-b.ts"]]);
  });
});

describe("a mark refused because the file changed since it was shown", () => {
  it("reads the review again, leaves the file not viewed, and the next mark is of the file as it is now", async () => {
    let refuse = true;
    let backend: FakeBackend | null = null;
    const mark = (args: Record<string, unknown>): unknown => {
      if (!refuse) return backend?.handlers()["review.mark"]?.(args);
      refuse = false;
      backend?.reviewCalls.push({ handler: "review.mark", ...args });
      // a.ts was edited meanwhile: its row and its sides carry another id now.
      const review = backend?.reviews.get(JSON.stringify(BRANCHES)) as { files: { path: string; id: string }[] };
      const row = review.files.find((f) => f.path === "a.ts");
      if (row !== undefined) row.id = "id-a.ts-now";
      backend?.reviewFiles.set("a.ts", sidesOf("a.ts", { id: "id-a.ts-now" }));
      return { state: "refused", reason: "changed", message: "a.ts changed since it was shown" };
    };
    const started = await startScreen(FLAT, { handlers: { "review.mark": mark } });
    const s = started.shell;
    backend = started.backend;
    const before = opens(backend);
    await key(s, "viewed");
    expect(s.told("danger")).toEqual(["Could not mark a.ts: a.ts changed since it was shown"]);
    await vi.waitFor(() => expect(opens(backend as FakeBackend)).toBe(before + 1));
    await s.settle();
    expect(texts(s)).toContain("3 files left to view");
    await paneOpens(s, "a.ts");
    expect(viewedSwitch(s).checked).toBe(false);
    await key(s, "viewed");
    expect(marks(backend).map((m) => m.id)).toEqual(["id-a.ts", "id-a.ts-now"]);
  });
});

describe("a file the pane opens while the review is read", () => {
  it("is opened once the review is read, though the list read before lacked it", async () => {
    const gate = held();
    let holding = false;
    let files = FLAT;
    const open = async (): Promise<unknown> => {
      if (holding) await gate.wait();
      return reviewOf(BRANCHES, files.map((f) => ({ ...f })));
    };
    const started = await startScreen(FLAT, { handlers: { "review.open": open } });
    const s = started.shell;
    started.backend.reviewFiles.set("d.ts", sidesOf("d.ts"));
    holding = true;
    files = [...FLAT, rowOf("d.ts")];
    s.holdCalls();
    // A link to the review's list is read again; meanwhile the pane, which read d.ts already, opens it.
    s.context([], QUERY);
    await s.settle();
    s.context(["d.ts"], QUERY);
    await s.settle();
    gate.release();
    await vi.waitFor(() => expect(shown(s)).toBe("d.ts"));
  });
});

describe("the pane's filter", () => {
  it("is walked while the pane answers, and dropped for all the files once no pane does", async () => {
    const { shell: s } = await startScreen([rowOf("a.ts"), rowOf("b.md"), rowOf("c.ts")]);
    await paneTells(s, { kind: "list", filter: { text: ".ts", chip: "all" }, options: {} });
    expect(navText(s)).toContain("File 1 of 2");
    // The pane is closed: the move asks for the list, and nobody answers.
    closePane(s);
    await key(s, "next");
    expect(shown(s)).toBe("c.ts");
    await vi.waitFor(() => expect(navText(s)).toContain("File 3 of 3"), { timeout: 5_000 });
    expect(mainAction(s)).toBe("Viewed, next: a.ts");
  });
});

describe("a change of the folder looked at", () => {
  it("drops the marks on their way: the file can be marked in the new folder", async () => {
    const gate = held();
    let backend: FakeBackend | null = null;
    const mark = async (args: Record<string, unknown>): Promise<unknown> => {
      backend?.reviewCalls.push({ handler: "review.mark", ...args });
      await gate.wait();
      return { state: "ok", key: "k", path: args.path, review: "reviewed", id: "blob" };
    };
    const started = await startScreen(FLAT, { handlers: { "review.mark": mark } });
    const s = started.shell;
    backend = started.backend;
    s.holdCalls();
    // a.ts's mark is on its way when the person looks at a conversation's worktree.
    await key(s, "viewed");
    initView(s, "shell.tab", { tab: "git", path: [], query: QUERY }, "fix-runner", "wide");
    await vi.waitFor(() => expect(shown(s)).toBe("a.ts"));
    await key(s, "viewed");
    expect(marks(backend).map((m) => m.path)).toEqual(["a.ts", "a.ts"]);
    gate.release();
  });
});
