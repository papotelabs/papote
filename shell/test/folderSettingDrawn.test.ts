// @vitest-environment jsdom
// A machine folder setting, drawn: its row is a folder field in whole-machine scope that stays
// editable while a file-kept field beside it is off, and its grant dialog names the item, its size
// and what it lets the plugin do, Cancel and Grant and save answering it.

import type { SettingSchema } from "@bindings/SettingSchema";
import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { pluginBrowser } from "../src/state/fs";
import { FolderGrantDialog } from "../src/ui/settings/FolderGrantDialog";
import { SettingRow } from "../src/ui/settings/SettingRow";

let dispose: (() => void) | undefined;
beforeAll(() => {
  vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } disconnect(): void { /* none */ } });
  if (typeof HTMLDialogElement.prototype.showModal !== "function") {
    HTMLDialogElement.prototype.showModal = function showModal(this: HTMLDialogElement) { this.open = true; };
    HTMLDialogElement.prototype.close = function close(this: HTMLDialogElement) { this.open = false; };
  }
});
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
});

function mount(draw: () => Element): HTMLElement {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => draw(), host);
  return host;
}

const folder: SettingSchema = { type: "string", title: "Repositories", format: "path", pathMode: "folder", pathScope: "absolute", pathAccess: "write" };

describe("a machine folder setting", () => {
  it("is a folder field of the whole machine, with its note", () => {
    const host = mount(() => createComponent(SettingRow, {
      setting: "repos", schema: folder, draft: "C:\\Users\\ben\\repos", overridden: false, issue: undefined, error: undefined,
      disabled: false, file: ".papote/plugins/x.json", browse: { browser: pluginBrowser("dev", "x"), folder: null }, onDraft: () => undefined, onReset: () => undefined, onApprove: () => undefined,
    }) as Element);
    const input = host.querySelector<HTMLInputElement>('[data-setting="repos"] input');
    expect(input?.value).toBe("C:\\Users\\ben\\repos");
    // Without a workspace folder a workspace path is off; this one is not.
    expect(input?.disabled).toBe(false);
    expect(host.textContent).toContain("kept in Papote rather than in .papote/plugins/x.json");
  });
});

describe("the folder grant dialog", () => {
  it("names the item, its size and what it allows, and answers", () => {
    const onAnswer = vi.fn<(granted: boolean) => void>();
    mount(() => createComponent(FolderGrantDialog, {
      ask: { item: "files.write:c:/users/ben/repos", size: "large", access: "write", folder: "c:/users/ben/repos" }, plugin: "Git", workspace: "Dev", onAnswer,
    }) as Element);
    const dialog = document.querySelector<HTMLDialogElement>('[data-dialog="folder-grant"]');
    expect(dialog?.querySelector("[data-grant-item]")?.textContent).toBe("files.write:c:/users/ben/repos");
    expect(dialog?.querySelector('[data-size="large"]')).not.toBeNull();
    expect(dialog?.textContent).toContain("Git may read, create, change and delete every file in c:/users/ben/repos");
    dialog?.querySelector<HTMLButtonElement>('[data-action="folder-grant-confirm"]')?.click();
    dialog?.querySelector<HTMLButtonElement>('[data-action="folder-grant-cancel"]')?.click();
    expect(onAnswer.mock.calls).toEqual([[true], [false]]);
  });
});
