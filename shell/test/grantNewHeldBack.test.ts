// @vitest-environment jsdom
// The new-permissions dialog's "Reload again" (ui/settings/GrantNewDialog.tsx): when the new answer
// says the plugin is held back somewhere (`heldBack`), the dialog says where it does not run.

import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { RpcFailure, codes } from "../src/api/rpc";

const fake = vi.hoisted(() => ({ heldBack: [] as { workspace: string; reason: string }[] }));

vi.mock("../src/state/client", async (original) => ({
  ...(await original<typeof import("../src/state/client")>()),
  workspaces: { list: [{ slug: "papote", name: "Papote" }] },
}));
vi.mock("../src/state/plugins", () => ({
  grantNewPermissions: () => Promise.reject(new RpcFailure({ code: codes.conflict, message: "changed" })),
  reloadPlugin: (plugin: string) => Promise.resolve({ plugin, version: "1.0.2", ungranted: [], heldBack: fake.heldBack }),
}));

const { GrantNewDialog } = await import("../src/ui/settings/GrantNewDialog");

const perms = { files: { read: [], write: [], cache: [] }, programs: { always: [], detect: [] }, network: ["api.x.org"], embed: [], secrets: [], host: [] };
const flush = () => new Promise((r) => setTimeout(r, 0));
let dispose: (() => void) | null = null;

beforeAll(() => {
  vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } disconnect(): void { /* none */ } });
  // jsdom's <dialog> may lack the modal calls: a plain open is enough here.
  if (typeof HTMLDialogElement.prototype.showModal !== "function") {
    HTMLDialogElement.prototype.showModal = function showModal(this: HTMLDialogElement) { this.open = true; };
    HTMLDialogElement.prototype.close = function close(this: HTMLDialogElement) { this.open = false; };
  }
});

afterEach(() => {
  dispose?.();
  dispose = null;
  document.body.innerHTML = "";
});

async function reloadAgain(): Promise<void> {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(GrantNewDialog, {
    grants: [{ plugin: "files", version: "1.0.1", workspace: "papote", permissions: perms }],
    nameOf: () => "Files",
    onClose: () => {},
  }), host);
  document.querySelector<HTMLButtonElement>("[data-action=grant-new]")?.click();
  await flush();
  document.querySelector<HTMLButtonElement>("[data-action=reload-again]")?.click();
  await flush();
}

describe("Reload again in the new-permissions dialog", () => {
  it("says where the plugin does not run now", async () => {
    fake.heldBack = [{ workspace: "papote", reason: "given to another copy" }];
    await reloadAgain();
    expect(document.querySelector("[data-held-back=files]")?.textContent).toBe("Files does not run in Papote until it is removed there and added again: its page says why.");
  });

  it("says nothing more when it runs everywhere", async () => {
    fake.heldBack = [];
    await reloadAgain();
    expect(document.querySelector("[data-nothing-new=files]")).not.toBeNull();
    expect(document.querySelector("[data-held-back]")).toBeNull();
  });
});
