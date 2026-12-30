// @vitest-environment jsdom
// What the install confirmation says over a copy already added: it restarts there, unless it
// comes from another place than the copy the permissions were given to.

import type { InstallPlan } from "@bindings/InstallPlan";
import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, expect, it } from "vitest";
import { InstallConfirmDialog, type InstallConfirm } from "../src/ui/settings/InstallConfirmDialog";

let dispose: (() => void) | undefined;

beforeAll(() => {
  // jsdom has no modal dialog.
  Object.assign(HTMLDialogElement.prototype, {
    showModal(this: HTMLDialogElement) { this.setAttribute("open", ""); },
    close(this: HTMLDialogElement) { this.removeAttribute("open"); },
  });
});

afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
});

/** The confirmation's text for a package picked as a folder, doing `kind`. */
function textOf(kind: InstallPlan["kind"]): string {
  const plan = { plugin: "acme", name: "Acme", version: "1.0.0", kind, replaces: null, problems: [], shadowedByLocal: false, permissions: {} } as unknown as InstallPlan;
  const confirm: InstallConfirm = {
    planId: "p1",
    plan,
    from: { kind: "file", picked: "folder" },
    permissions: { files: { read: [], write: [], cache: [] }, programs: { always: [], detect: [] }, network: [], embed: [], secrets: [], host: [] },
    workspace: { slug: "w", name: "W" },
  };
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(InstallConfirmDialog, { confirm, onDone: () => undefined, onExpired: () => undefined, onClose: () => undefined }), host);
  return document.body.textContent;
}

const RESTARTS = "Where it is added, it restarts with this version; anything it asks for beyond the grant there is asked next.";
const ELSEWHERE = "If it comes from another folder, file or source than the copy you added, it stops there until you remove it and add it again.";

it("says, over a copy already added, that one from another place stops there until added again", () => {
  const text = textOf("reinstall");
  expect(text).toContain(RESTARTS);
  expect(text).toContain(ELSEWHERE);
});

it("says neither for a new install", () => {
  const text = textOf("new");
  expect(text).not.toContain(RESTARTS);
  expect(text).not.toContain(ELSEWHERE);
});
