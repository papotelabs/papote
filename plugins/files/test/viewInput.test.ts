// The tab view (views/tab.ts) answering the person's clicks and keys, against the stand-in shell:
// a click on a file in the Explorer opens it, a click on a folder only selects it; a double-click or
// Enter opens a file and opens or closes a folder; the arrows, a right-click and a Ctrl or Shift click
// only select; and Enter in Go to file opens the match for the text as typed, even when pressed
// before its results came back.

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { bestPick } from "../views/quickOpen.ts";
import { strings } from "../views/strings.ts";
import { FakeShell } from "./fakeShell.ts";
import "./loadTab.ts";

const s = strings("en");

const listings: Record<string, unknown> = {
  "": { path: "", entries: [{ name: "lib", dir: true }, { name: "src", dir: true }, { name: "README.md", dir: false, size: 10 }] },
  lib: { path: "lib", entries: [{ name: "util.rs", dir: false, size: 5 }] },
  src: { path: "src", entries: [{ name: "main.rs", dir: false, size: 30 }] },
};

/** The workspace's files as `files.find` sees them, in path order (an empty query lists them all). */
const FILES = ["README.md", "lib/util.rs", "src/main.rs"];

let shell: FakeShell;
let listed: string[];
/** How long `files.find` takes to answer, in ms. */
let findDelay: number;

function find({ query, limit }: Record<string, unknown>): Promise<unknown> {
  const q = String(query);
  const colon = /^(.*):(\d+)$/.exec(q);
  const name = colon ? (colon[1] ?? "") : q;
  const files = FILES.filter((p) => p.includes(name)).map((path) => (colon ? { path, line: Number(colon[2]) } : { path }));
  return new Promise((resolve) => setTimeout(() => resolve({ files: files.slice(0, Number(limit ?? files.length)), total: files.length }), findDelay));
}

/** Each `papote:watch` the view asked: its id and paths. */
let watched: { id: string; paths: string[] }[];

beforeEach(async () => {
  listed = [];
  watched = [];
  findDelay = 0;
  shell = new FakeShell({
    "tree.list": ({ path }) => {
      listed.push(String(path));
      return listings[String(path)] ?? Promise.reject(new Error("no such folder"));
    },
    "files.find": find,
    "papote:watch": ({ id, paths }) => {
      watched.push({ id: String(id), paths: paths as string[] });
      return { id: `v1.${String(id)}` };
    },
    "file.info": ({ path }) => ({ path, size: 1, binary: false, tooLarge: false, maxOpenMB: 8 }),
  });
  shell.install();
  vi.resetModules();
  await import("../views/tab.ts");
  shell.init();
  await shell.settle();
});

afterEach(async () => {
  shell.post({ t: "dispose" });
  await shell.settle();
});

const tree = () => shell.find("ui-tree", (n) => n.props.label === s.t("treeLabel"));
const rows = () => shell.rows(tree());
const navigations = () =>
  shell.messages
    .filter((m) => (m as { t: string }).t === "navigate")
    .map((m) => {
      const { path, query } = m as { path?: string[]; query?: Record<string, string> };
      return { path, query };
    });

const hasStrip = () => shell.all("ui-tabs").some((n) => n.props.label === s.t("tabsLabel"));
const tabKeys = () =>
  shell.find("ui-tabs", (n) => n.props.label === s.t("tabsLabel")).children.map((id) => shell.nodes.get(id)?.props.key);

/** Does what the shell does after a `navigate`: hands the view the address it asked for. */
async function follow(): Promise<void> {
  const last = navigations().at(-1);
  if (!last) return;
  shell.post({ t: "context", context: { tab: "files", path: last.path ?? [], query: last.query ?? {} } });
  await shell.settle();
}

async function click(key: string, via: "click" | "key" | "menu" = "click", mods: { ctrl?: boolean; shift?: boolean } = {}): Promise<void> {
  shell.select(tree(), key, via, mods);
  await shell.settle();
}

/**
 * Runs `act` (which sends events, nothing awaited) with the view's timers on a fake clock, lets
 * `ms` pass, then settles on the real one: a delayed effect shows up without the test waiting.
 */
async function pass(ms: number, act: () => void = () => {}): Promise<void> {
  vi.useFakeTimers();
  try {
    act();
    await vi.advanceTimersByTimeAsync(ms);
  } finally {
    vi.useRealTimers();
  }
  await shell.settle();
}

/** A double-click or Enter on a row: the tree's `activate`. */
async function activate(key: string): Promise<void> {
  shell.event(tree(), "activate", { key, index: rows().indexOf(key) });
  await shell.settle();
}

describe("the Explorer's Refresh button", () => {
  it("lists every folder listed so far again, and forgets one gone from disk", async () => {
    await activate("lib");
    await activate("src");
    expect(rows()).toEqual(["lib", "util.rs", "src", "main.rs", "README.md"]);
    const saved = { ...listings };
    try {
      // Changed on disk behind Files' back: lib deleted, a file added to src.
      listings[""] = { path: "", entries: [{ name: "src", dir: true }, { name: "README.md", dir: false, size: 10 }] };
      listings.src = { path: "src", entries: [{ name: "main.rs", dir: false, size: 30 }, { name: "new.rs", dir: false, size: 1 }] };
      delete listings.lib;
      listed = [];
      shell.event(shell.one("ui-icon-button", { label: s.t("refreshTree") }), "press", {});
      await shell.settle();
      expect(rows()).toEqual(["src", "main.rs", "new.rs", "README.md"]);
      expect(listed).toEqual(["", "src"]);
      expect(shell.refused).toEqual([]);
    } finally {
      Object.assign(listings, saved);
    }
  });
});

describe("the Explorer's watch on its open folders", () => {
  const trees = () => watched.filter((w) => w.id === "tree").map((w) => w.paths);

  it("watches the workspace folder and each folder opened, the latest first, and drops a closed one", async () => {
    expect(trees()).toEqual([["."]]);
    await activate("src");
    await activate("lib");
    expect(trees().at(-1)).toEqual([".", "lib", "src"]);
    await activate("src");
    expect(trees().at(-1)).toEqual([".", "lib"]);
  });

  it("lists a folder again when Papote says it changed, the changes of a burst gathered once", async () => {
    await activate("src");
    const saved = { ...listings };
    try {
      listings.src = { path: "src", entries: [{ name: "main.rs", dir: false, size: 30 }, { name: "new.rs", dir: false, size: 1 }] };
      listed = [];
      await pass(400, () => {
        shell.post({ t: "view-event", name: "fs.changed", data: { id: "v1.tree", paths: ["src"] } });
        shell.post({ t: "view-event", name: "fs.changed", data: { id: "v1.tree", paths: ["src"] } });
      });
      expect(rows()).toEqual(["lib", "src", "main.rs", "new.rs", "README.md"]);
      expect(listed).toEqual(["src"]);
      // The workspace folder is named ".".
      listings[""] = { path: "", entries: [{ name: "src", dir: true }] };
      listed = [];
      await pass(400, () => shell.post({ t: "view-event", name: "fs.changed", data: { id: "v1.tree", paths: ["."] } }));
      expect(rows()).toEqual(["src", "main.rs", "new.rs"]);
      expect(listed).toEqual([""]);
      expect(shell.refused).toEqual([]);
    } finally {
      Object.assign(listings, saved);
    }
  });
});

describe("a folder in the Explorer", () => {
  it("is only selected by a click: it stays closed and is not listed", async () => {
    await click("src");
    await click("src");
    expect(rows()).toEqual(["lib", "src", "README.md"]);
    expect(tree().props.selected).toEqual(["src"]);
    expect(listed).toEqual([""]);
  });

  it("opens on a double-click, listing it once, and closes on the next", async () => {
    await activate("src");
    expect(rows()).toEqual(["lib", "src", "main.rs", "README.md"]);
    await activate("src");
    expect(rows()).toEqual(["lib", "src", "README.md"]);
    await activate("src");
    expect(rows()).toEqual(["lib", "src", "main.rs", "README.md"]);
    expect(listed.filter((p) => p === "src")).toHaveLength(1);
    expect(shell.refused).toEqual([]);
  });

  it("agrees with the chevron: a double-click after the chevron opened it closes it", async () => {
    shell.event(tree(), "toggle", { key: "src", index: 1, expanded: true });
    await shell.settle();
    await activate("src");
    expect(rows()).toEqual(["lib", "src", "README.md"]);
  });

  it("opens none when the arrows walk over the folders", async () => {
    await click("lib", "key");
    await click("src", "key");
    expect(rows()).toEqual(["lib", "src", "README.md"]);
    expect(listed).toEqual([""]);
  });

  it("opens none on a right-click, a Ctrl click or a Shift click", async () => {
    await click("lib", "menu");
    await click("src", "click", { ctrl: true });
    await click("lib", "click", { shift: true });
    expect(rows()).toEqual(["lib", "src", "README.md"]);
    expect(listed).toEqual([""]);
  });

  it("opens no file (no tab) on a right-click, a Ctrl click or a Shift click", async () => {
    await pass(200, () => {
      shell.select(tree(), "README.md", "menu");
      shell.select(tree(), "README.md", "click", { ctrl: true });
      shell.select(tree(), "README.md", "click", { shift: true });
    });
    expect(navigations()).toEqual([]);
  });

  it("opens a file on a plain click, selecting it, and asks nothing more for a click on the file shown", async () => {
    await click("README.md");
    expect(navigations()).toEqual([{ path: ["README.md"], query: {} }]);
    expect(tree().props.selected).toEqual(["README.md"]);
    await follow();
    expect(tabKeys()).toEqual(["README.md"]);
    await click("README.md");
    expect(navigations()).toHaveLength(1);
    // Another file, then back: each click opens its file.
    await activate("src");
    await click("src/main.rs");
    await follow();
    await click("README.md");
    expect(navigations().map((n) => n.path?.join("/"))).toEqual(["README.md", "src/main.rs", "README.md"]);
  });
});

describe("a file in the Explorer", () => {
  it("opens nothing, and makes no tab, while the arrows walk over the files", async () => {
    await activate("src");
    await pass(200, () => {
      for (const key of ["main.rs", "README.md", "main.rs", "README.md"]) shell.select(tree(), key, "key");
    });
    expect(navigations()).toEqual([]);
    expect(hasStrip()).toBe(false);
  });

  it("opens on Enter", async () => {
    await click("README.md", "key");
    await activate("README.md");
    expect(navigations()).toEqual([{ path: ["README.md"], query: {} }]);
    await follow();
    expect(tabKeys()).toEqual(["README.md"]);
  });

  it("opens one tab, asked for once, on a double-click (two clicks, then activate)", async () => {
    await click("README.md");
    await click("README.md");
    await activate("README.md");
    expect(navigations()).toEqual([{ path: ["README.md"], query: {} }]);
    await follow();
    expect(tabKeys()).toEqual(["README.md"]);
    expect(shell.refused).toEqual([]);
  });
});

describe("Enter in Go to file", () => {
  const field = () => shell.find("ui-text-field", (n) => n.props.label === s.t("quickLabel"));
  const dialog = () => shell.find("ui-dialog", (n) => n.props.title === s.t("quickTitle"));

  async function openQuick(): Promise<void> {
    await pass(100, () => shell.post({ t: "view-event", name: "action", data: { action: "quick-open" } }));
    expect(dialog().props.open).toBe(true);
  }

  /** Types `value` and presses Enter at once, as a fast typist does. */
  async function typeAndEnter(value: string): Promise<void> {
    await pass(findDelay + 150, () => {
      shell.event(field(), "input", { value });
      shell.event(field(), "submit", { value });
    });
  }

  /** Presses Enter, then the field echoes the same text as an `input`: the Enter still opens. */
  async function enterThenInput(value: string): Promise<void> {
    await pass(findDelay + 150, () => {
      shell.event(field(), "submit", { value });
      shell.event(field(), "input", { value });
    });
  }

  const note = () => shell.text(shell.find("ui-text", (n) => dialog().children.some((id) => shell.nodes.get(id)?.children.includes(n.id))));

  it("puts the focus in its field each time it opens, and counts no unlisted files before anything is typed", async () => {
    expect(field().props.autoFocus).toBe(true);
    const saved = FILES.slice();
    try {
      // More files than the dialog lists (50): only a search cut short says how many are left out.
      FILES.push(...Array.from({ length: 80 }, (_, i) => `gen/file${String(i)}.rs`));
      await openQuick();
      expect(note()).toBe("");
      await pass(150, () => shell.event(field(), "input", { value: "gen" }));
      expect(note()).toBe(s.plural("moreFiles", 30));
      // Closed and opened again: the same field, still the one to focus.
      shell.event(dialog(), "close", {});
      await shell.settle();
      await openQuick();
      expect([field().props.autoFocus, note()]).toEqual([true, ""]);
    } finally {
      FILES.length = 0;
      FILES.push(...saved);
    }
  });

  it("opens the match for the text as typed, not the first file of an earlier list", async () => {
    await openQuick();
    const before = navigations().length;
    await typeAndEnter("main");
    expect(navigations().slice(before)).toEqual([{ path: ["src", "main.rs"], query: {} }]);
    expect(dialog().props.open).toBe(false);
  });

  it("keeps a pending Enter when the field echoes the same text as an input", async () => {
    await openQuick();
    const before = navigations().length;
    await enterThenInput("main");
    expect(navigations().slice(before)).toEqual([{ path: ["src", "main.rs"], query: {} }]);
  });

  it("waits for a slow answer", async () => {
    await openQuick();
    findDelay = 80;
    const before = navigations().length;
    await typeAndEnter("util");
    expect(navigations().slice(before)).toEqual([{ path: ["lib", "util.rs"], query: {} }]);
  });

  it("opens a path at its line", async () => {
    await openQuick();
    const before = navigations().length;
    await typeAndEnter("src/main.rs:12");
    expect(navigations().slice(before)).toEqual([{ path: ["src", "main.rs"], query: { line: "12" } }]);
  });

  it("stays open, opening nothing, when no file matches", async () => {
    await openQuick();
    const before = navigations().length;
    await typeAndEnter("nothing-like-it");
    expect(navigations()).toHaveLength(before);
    expect(dialog().props.open).toBe(true);
  });

  it("opens the first result once they are shown", async () => {
    await openQuick();
    await pass(150, () => shell.event(field(), "input", { value: "rs" }));
    const before = navigations().length;
    shell.event(field(), "submit", { value: "rs" });
    await shell.settle();
    expect(navigations().slice(before)).toEqual([{ path: ["lib", "util.rs"], query: {} }]);
  });
});

describe("bestPick", () => {
  const picks = [{ path: "src/main.rs.bak" }, { path: "src/main.rs" }];

  it("prefers the file the text names, line and ./ aside", () => {
    expect(bestPick("src/main.rs", picks)).toEqual({ path: "src/main.rs" });
    expect(bestPick("./src\\main.rs:12", [{ path: "a", line: 12 }, { path: "src/main.rs", line: 12 }])).toEqual({ path: "src/main.rs", line: 12 });
  });

  it("falls back to the first, and to nothing with no result", () => {
    expect(bestPick("main", picks)).toEqual({ path: "src/main.rs.bak" });
    expect(bestPick("main", [])).toBeUndefined();
  });
});
