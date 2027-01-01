// What the forms' own tests (form.test.ts, QA's scenarioForm.test.ts) never reach in the required fields of
// @papote/plugin-common/saveform, counted in this plugin's coverage: an error Save's check clears by itself, a field not drawn.

import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { FakeShell } from "@papote/plugin-common/testing";

class Shell extends FakeShell {
  init(): void {
    this.initView("shell.tab", { tab: "form", path: [], query: {} });
  }
}

let shell: Shell;
let view: typeof import("@papote/plugin/view");
let saveform: typeof import("@papote/plugin-common/saveform");

beforeEach(async () => {
  shell = new Shell();
  shell.install();
  vi.resetModules();
  view = await import("@papote/plugin/view");
  saveform = await import("@papote/plugin-common/saveform");
  view.onInit(() => undefined);
  shell.init();
  await shell.settle();
});

// Settled, so what the view writes as it is disposed lands in its own shell, not the next test's.
afterEach(async () => {
  shell.post({ t: "dispose" });
  await shell.settle();
});

it("clears at Save the error of a field filled since, and sends nothing for a field not drawn", async () => {
  const fields = new saveform.RequiredFields({ name: "Enter a name", line: "Enter a command" });
  view.send(view.insert(view.ROOT_ID, 0, fields.bind("name", view.el("ui-text-field", { label: "name", value: "", ...fields.props("name") }))));
  const error = (): unknown => shell.one("ui-text-field").props.error ?? null;
  const batches = (): number => shell.sent("mutations").length;

  expect(fields.check({ name: "", line: "" })).toBe(false);
  await shell.settle();
  expect([error(), fields.props("line")]).toEqual(["Enter a name", { error: "Enter a command" }]);
  const flagged = batches();
  // Filled with nothing typed (the form set the value): the check alone clears it.
  expect(fields.check({ name: "dev", line: "" })).toBe(false);
  await shell.settle();
  expect([error(), batches()]).toEqual([null, flagged + 1]);
  // The field not drawn stops saying it is empty, and nothing is sent for it.
  fields.typed("line", "pnpm dev");
  await shell.settle();
  expect([fields.props("line"), batches(), shell.refused, fields.check({ name: "dev", line: "pnpm dev" })]).toEqual([{}, flagged + 1, [], true]);
});
