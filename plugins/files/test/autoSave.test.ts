// Files' `autoSave` setting (views/autoSave.ts, filePane.ts): the timer and the modes alone, then
// in the tab view against a stand-in shell (fakeShell.ts): an auto save is the editor's
// `save.run`, as Ctrl S, without the "Saved" toast, and never runs in a clash with the disk.

import { readFileSync } from "node:fs";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { AUTO_SAVE_DEFAULTS, AUTO_SAVE_MODES, AutoSave, autoSaveOf, type SaveAttempt } from "../views/autoSave.ts";
import { strings } from "../views/strings.ts";
import { FakeShell } from "./fakeShell.ts";
import "./loadTab.ts";

describe("the options", () => {
  it("holds the manifest's defaults: auto save after a delay of a second", () => {
    type Setting = { default?: unknown; oneOf?: { const: string }[] };
    const manifest = JSON.parse(readFileSync(new URL("../plugin.json", import.meta.url), "utf8")) as { settings: Record<string, Setting> };
    expect(AUTO_SAVE_DEFAULTS).toEqual({ autoSave: "afterDelay", autoSaveDelayMs: 1000 });
    expect(manifest.settings.autoSave?.default).toBe(AUTO_SAVE_DEFAULTS.autoSave);
    expect(manifest.settings.autoSaveDelayMs?.default).toBe(AUTO_SAVE_DEFAULTS.autoSaveDelayMs);
    expect(manifest.settings.autoSave?.oneOf?.map((o) => o.const)).toEqual([...AUTO_SAVE_MODES]);
  });

  it("reads the two keys of an editor.options answer, and nothing malformed", () => {
    expect(autoSaveOf({ liveDebounceMs: 300, liveMaxKB: 1024, autoSave: "afterDelay", autoSaveDelayMs: 500 })).toEqual({ autoSave: "afterDelay", autoSaveDelayMs: 500 });
    expect(autoSaveOf({ liveDebounceMs: 300, liveMaxKB: 1024 })).toBeNull();
    expect(autoSaveOf({ autoSave: "always", autoSaveDelayMs: 500 })).toBeNull();
    expect(autoSaveOf({ autoSave: "off", autoSaveDelayMs: 1.5 })).toBeNull();
    expect(autoSaveOf(null)).toBeNull();
  });
});

describe("the timer", () => {
  let saves: string[];
  let answer: SaveAttempt;
  let pending: { fn: () => void; ms: number } | null;
  let auto: AutoSave;

  beforeEach(() => {
    saves = [];
    answer = "started";
    pending = null;
    auto = new AutoSave({
      save: (path) => {
        saves.push(path);
        return answer;
      },
      schedule: (fn, ms) => (pending = { fn, ms }),
      cancel: () => (pending = null),
    });
  });

  const fire = () => {
    const p = pending;
    pending = null;
    p?.fn();
  };

  it("saves nothing until the backend's options come: a person who chose off never gets a save", () => {
    expect(auto.mode).toBe("off");
    auto.changed("a.txt");
    auto.blurred("a.txt");
    expect(auto.flush()).toBeNull();
    expect(pending).toBeNull();
    expect(saves).toEqual([]);
  });

  it("the manifest's default, once the options say it: after a delay of a second", () => {
    auto.setOptions(AUTO_SAVE_DEFAULTS);
    expect(auto.mode).toBe("afterDelay");
    auto.changed("a.txt");
    expect(pending?.ms).toBe(1000);
    expect(auto.pending).toBe(true);
  });

  it("explicit off stays off: no delayed save, none on a blur, none to flush", () => {
    auto.setOptions({ autoSave: "off", autoSaveDelayMs: 1000 });
    auto.changed("a.txt");
    auto.blurred("a.txt");
    expect(auto.pending).toBe(false);
    expect(auto.flush()).toBeNull();
    expect(saves).toEqual([]);
  });

  it("flush carries out the delayed save now, once; none waits after it", () => {
    auto.setOptions({ autoSave: "afterDelay", autoSaveDelayMs: 700 });
    auto.changed("a.txt");
    expect(auto.flush()).toBe("started");
    expect(saves).toEqual(["a.txt"]);
    expect(pending).toBeNull();
    expect(auto.pending).toBe(false);
    expect(auto.flush()).toBeNull();
    expect(saves).toEqual(["a.txt"]);
  });

  it("a flush that finds a save running waits another delay, as the delay's own end does", () => {
    auto.setOptions({ autoSave: "afterDelay", autoSaveDelayMs: 700 });
    answer = "busy";
    auto.changed("a.txt");
    expect(auto.flush()).toBe("busy");
    expect(auto.pending).toBe(true);
    answer = "started";
    fire();
    expect(saves).toEqual(["a.txt", "a.txt"]);
    expect(auto.pending).toBe(false);
  });

  it("after a delay: focus leaving the editor carries out the save that waits, and nothing when none does", () => {
    auto.setOptions({ autoSave: "afterDelay", autoSaveDelayMs: 700 });
    auto.blurred("a.txt");
    expect(saves).toEqual([]);
    auto.changed("a.txt");
    auto.blurred("a.txt");
    expect(saves).toEqual(["a.txt"]);
    expect(pending).toBeNull();
  });

  it("after a delay: each change starts the delay again, then one save", () => {
    auto.setOptions({ autoSave: "afterDelay", autoSaveDelayMs: 700 });
    auto.changed("a.txt");
    auto.changed("a.txt");
    expect(pending?.ms).toBe(700);
    expect(saves).toEqual([]);
    fire();
    expect(saves).toEqual(["a.txt"]);
    expect(pending).toBeNull();
    // A blur with no save waiting does not save in this mode.
    auto.blurred("a.txt");
    expect(saves).toEqual(["a.txt"]);
  });

  it("a save already running waits another delay; a skipped one is not tried again", () => {
    auto.setOptions({ autoSave: "afterDelay", autoSaveDelayMs: 700 });
    answer = "busy";
    auto.changed("a.txt");
    fire();
    expect(pending).not.toBeNull();
    answer = "skipped";
    fire();
    expect(saves).toEqual(["a.txt", "a.txt"]);
    expect(pending).toBeNull();
  });

  it("stop, or another mode, drops the delayed save", () => {
    auto.setOptions({ autoSave: "afterDelay", autoSaveDelayMs: 700 });
    auto.changed("a.txt");
    auto.stop();
    expect(pending).toBeNull();
    auto.changed("a.txt");
    auto.setOptions({ autoSave: "onFocusChange", autoSaveDelayMs: 700 });
    expect(pending).toBeNull();
    auto.changed("a.txt");
    expect(pending).toBeNull();
  });

  it("on focus change: a blur saves at once", () => {
    auto.setOptions({ autoSave: "onFocusChange", autoSaveDelayMs: 1000 });
    auto.blurred("a.txt");
    expect(saves).toEqual(["a.txt"]);
  });

  it("on focus change: a blur that finds a save running waits a delay, and the next blur starts over", () => {
    auto.setOptions({ autoSave: "onFocusChange", autoSaveDelayMs: 700 });
    answer = "busy";
    auto.blurred("a.txt");
    expect(pending?.ms).toBe(700);
    expect(auto.pending).toBe(true);
    // The same options again (a notice for another setting) keep it; it is then a delayed save's.
    auto.setOptions({ autoSave: "onFocusChange", autoSaveDelayMs: 700 });
    auto.setOptions({ autoSave: "afterDelay", autoSaveDelayMs: 700 });
    expect(auto.pending).toBe(true);
    auto.setOptions({ autoSave: "onFocusChange", autoSaveDelayMs: 700 });
    expect(auto.pending).toBe(false);
    auto.blurred("a.txt");
    answer = "started";
    auto.blurred("a.txt");
    expect(saves).toEqual(["a.txt", "a.txt", "a.txt"]);
    expect(pending).toBeNull();
    answer = "busy";
    auto.blurred("a.txt");
    answer = "started";
    fire();
    expect(saves).toEqual(["a.txt", "a.txt", "a.txt", "a.txt", "a.txt"]);
    expect(auto.pending).toBe(false);
  });

  it("a malformed notice keeps the mode held", () => {
    auto.setOptions({ autoSave: "onFocusChange", autoSaveDelayMs: 1000 });
    auto.setOptions({ liveDebounceMs: 300, liveMaxKB: 1024 });
    expect(auto.mode).toBe("onFocusChange");
  });
});

describe("in the Files tab", () => {
  const s = strings("en");
  let shell: FakeShell;

  // The view is closed as the shell closes it: left running, its disk watch polls on a real timer
  // during a later test.
  afterEach(async () => {
    vi.useRealTimers();
    shell.post({ t: "dispose" });
    await shell.settle();
  });

  /**
   * Lets the view and the stand-in shell finish: the shell's own wait, or, under fake timers (which
   * stop its `setTimeout`), turns of the fake clock, 1 ms each. The delayed save is the view's own
   * timer: on the real clock a loaded runner's `settle` can outlast it, so those tests run on the
   * fake one, where only the test moves time.
   */
  async function settled(): Promise<void> {
    if (!vi.isFakeTimers()) return shell.settle();
    for (let i = 0; i < 10; i += 1) await vi.advanceTimersByTimeAsync(1);
  }

  async function start(options: Record<string, unknown>): Promise<void> {
    shell = new FakeShell({
      "tree.list": () => ({ path: "", entries: [{ name: "a.txt", dir: false, size: 10 }] }),
      "file.info": ({ path }) => ({ path, size: 10, binary: false, tooLarge: false, maxOpenMB: 8 }),
      "editor.options": () => ({ liveDebounceMs: 300, liveMaxKB: 1024, ...options }),
      "editor.version": () => ({ version: "v1" }),
      "editor.dirty": () => ({}),
      "editor.proposals": () => ({ proposals: [] }),
    });
    shell.install();
    vi.resetModules();
    await import("../views/tab.ts");
    shell.init();
    await shell.settle();
    shell.post({ t: "context", context: { tab: "files", path: ["a.txt"], query: {} } });
    await shell.settle();
    await on(editor(), "ready", { version: "v1", mode: "buffer", lines: 3, eol: "\n", encoding: "utf-8" });
  }

  const editor = () => shell.find("ui-code-editor");
  /** The box around the editor: its `blur` is focus leaving the editor. */
  const body = () => shell.find("ui-stack", (n) => n.children.includes(editor().id));

  async function on(node: ReturnType<FakeShell["find"]>, name: string, payload: unknown): Promise<void> {
    shell.event(node, name, payload);
    await settled();
  }

  const saveRuns = () => shell.messages.filter((m) => (m as { t?: string; name?: string }).t === "command" && (m as { name?: string }).name === "save.run").length;
  const savedToasts = () => shell.messages.filter((m) => (m as { t?: string; text?: string }).t === "toast" && (m as { text?: string }).text === s.t("saved", { name: "a.txt" })).length;

  async function type(rev: number): Promise<void> {
    if (rev === 1) await on(editor(), "dirty", { dirty: true, rev });
    await on(editor(), "change", { rev, lines: 3 });
  }

  it("after a delay: saves through save.run once typing stops, without the Saved toast", async () => {
    await start({ autoSave: "afterDelay", autoSaveDelayMs: 100 });
    expect(editor().events).toContain("change");
    vi.useFakeTimers();
    await type(1);
    await type(2);
    expect(saveRuns()).toBe(0);
    await vi.advanceTimersByTimeAsync(150);
    await settled();
    expect(saveRuns()).toBe(1);
    await on(editor(), "saved", { version: "v2", rev: 2 });
    expect(savedToasts()).toBe(0);
    // Ctrl S still says Saved.
    await type(3);
    await on(editor(), "dirty", { dirty: true, rev: 3 });
    await on(editor(), "save", { rev: 3 });
    await on(editor(), "saved", { version: "v3", rev: 3 });
    expect(savedToasts()).toBe(1);
  });

  it("on focus change: the body's blur saves a dirty file, and nothing when clean", async () => {
    await start({ autoSave: "onFocusChange", autoSaveDelayMs: 1000 });
    expect(body().events).toContain("blur");
    await on(body(), "blur", {});
    expect(saveRuns()).toBe(0);
    await type(1);
    await on(body(), "blur", {});
    expect(saveRuns()).toBe(1);
  });

  it("never in a clash with the disk, until it is settled", async () => {
    await start({ autoSave: "onFocusChange", autoSaveDelayMs: 1000 });
    await type(1);
    await on(editor(), "conflict", { theirs: "v9" });
    await on(body(), "blur", {});
    expect(saveRuns()).toBe(0);
    await on(editor(), "resolved", { choice: "mine", version: "v9", rev: 2 });
    await on(body(), "blur", {});
    expect(saveRuns()).toBe(1);
  });

  it("off: neither typing nor a blur saves", async () => {
    await start({ autoSave: "off", autoSaveDelayMs: 100 });
    vi.useFakeTimers();
    await type(1);
    await on(body(), "blur", {});
    await vi.advanceTimersByTimeAsync(150);
    await settled();
    expect(saveRuns()).toBe(0);
  });

  it("follows the notice options", async () => {
    await start({ autoSave: "off", autoSaveDelayMs: 100 });
    shell.post({ t: "view-event", name: "options", data: { liveDebounceMs: 300, liveMaxKB: 1024, autoSave: "onFocusChange", autoSaveDelayMs: 100 } });
    await shell.settle();
    await type(1);
    await on(body(), "blur", {});
    expect(saveRuns()).toBe(1);
  });
});
