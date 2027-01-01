// The Explorer of an empty workspace folder (views/explorerEmpty.ts, explorer.ts), in the tab view
// against a stand-in shell (fakeShell.ts): "Nothing here yet." over the tree, with New file and
// New folder, gone once the folder holds an entry.

import { afterEach, describe, expect, it, vi } from "vitest";
import { strings } from "../views/strings.ts";
import { FakeShell } from "./fakeShell.ts";
import "./loadTab.ts";

const s = strings("en");
let shell: FakeShell;
let entries: { name: string; dir: boolean; size?: number }[] = [];

afterEach(async () => {
  shell.post({ t: "dispose" });
  await shell.settle();
});

async function start(): Promise<void> {
  shell = new FakeShell({ "tree.list": ({ path }) => ({ path, entries }) });
  shell.install();
  vi.resetModules();
  await import("../views/tab.ts");
  shell.init();
  await shell.settle();
}

const empty = () => shell.all("ui-empty").find((n) => n.props.title === s.t("empty"));
const press = async (label: string) => {
  shell.event(shell.find("ui-button", (n) => shell.text(n) === label), "press", {});
  await shell.settle();
};

describe("the Explorer of an empty folder", () => {
  it("says Nothing here yet over the tree, offers New file and New folder, and goes once a file is there", async () => {
    entries = [];
    await start();
    expect(empty()?.props.text).toBe(s.t("emptyHint"));
    // Said over the tree, not again in the header's note line.
    expect(shell.find("ui-page-header", (n) => n.props.title === s.t("explorerTitle")).props.meta ?? null).toBeNull();
    await press(s.t("newFileTitle"));
    const dialog = shell.find("ui-form-dialog");
    expect([dialog.props.open, dialog.props.title]).toEqual([true, s.t("newFileTitle")]);
    entries = [{ name: "a.txt", dir: false, size: 1 }];
    shell.event(shell.find("ui-icon-button", (n) => n.props.label === s.t("refreshTree")), "press", {});
    await shell.settle();
    expect(empty()).toBeUndefined();
  });

  it("is not shown for a folder with entries", async () => {
    entries = [{ name: "src", dir: true }];
    await start();
    expect(empty()).toBeUndefined();
  });
});
