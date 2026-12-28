// @vitest-environment jsdom
// Settings › Secrets' password forms, drawn: a typing mistake is said under the field it is about
// (marked invalid, described by the sentence, focused) with no Investigate; a real failure is said
// above the buttons with Investigate. The store's calls are faked: no password is set here.

import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { RpcFailure, codes } from "../src/api/rpc";

const store = vi.hoisted(() => ({
  setMasterPassword: vi.fn<(password: string, current: string | null) => Promise<void>>(() => Promise.resolve()),
  moveKeyToVault: vi.fn<(password: string | null) => Promise<void>>(() => Promise.resolve()),
}));
vi.mock("../src/state/secrets", async (importOriginal) => ({ ...(await importOriginal<object>()), ...store }));
vi.mock("../src/state/router", async (importOriginal) => ({ ...(await importOriginal<object>()), navigate: () => undefined, framedWorkspace: () => "dev" }));

import { ChangePasswordDialog, NewPasswordForm, ToVaultDialog } from "../src/ui/settings/SecretsForms";

const refusal = (reason: string) => new RpcFailure({ code: codes.conflict, message: "refused", data: { reason } });
let dispose: (() => void) | undefined;
beforeAll(() => {
  vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } disconnect(): void { /* none */ } });
  if (typeof HTMLDialogElement.prototype.showModal !== "function") {
    HTMLDialogElement.prototype.showModal = function showModal(this: HTMLDialogElement) { this.open = true; };
    HTMLDialogElement.prototype.close = function close(this: HTMLDialogElement) { this.open = false; };
  }
});
afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; vi.clearAllMocks(); });

function mount(draw: () => unknown): void {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(draw as () => Element, host);
}
const field = (name: string) => {
  const el = document.querySelector<HTMLInputElement>(`[data-field="${name}"]`);
  if (el === null) throw new Error(`no field ${name}`);
  return el;
};
const press = (action: string) => { document.querySelector<HTMLButtonElement>(`[data-action="${action}"]`)?.click(); };
const mistakes = () => [...document.querySelectorAll("[data-field-error]")].map((p) => p.getAttribute("data-field-error"));
const failure = () => document.querySelector("[data-form-error]");
const investigate = () => document.querySelector('[data-action="investigate"]');

/** The field shows `text` as its mistake: under it, described by it, invalid and focused. */
function expectMistake(name: string, text: string): void {
  const p = document.querySelector(`[data-field-error="${name}"]`);
  expect(p?.textContent).toBe(text);
  expect(p?.getAttribute("role")).toBe("alert");
  expect(mistakes()).toEqual([name]);
  expect(field(name).getAttribute("aria-invalid")).toBe("true");
  expect(field(name).getAttribute("aria-describedby")?.split(" ")).toContain(p?.id);
  expect(field(name).parentElement?.parentElement?.contains(p ?? null)).toBe(true);
  expect(document.activeElement).toBe(field(name));
  expect(failure()).toBeNull();
  expect(investigate()).toBeNull();
}

type Form = "new" | "change" | "vault";
type Typed = Record<string, string>;
const ONE = "long enough one";
const NOW = "the current one";
const EMPTY = "Type a password.";
const SHORT = "Use at least 8 characters.";
const DIFFER = "The two passwords differ. Type it again.";
const WRONG = "This is not the current password. Nothing was changed.";
/** Each form: how it is drawn, its button, the store's call, and fields that pass its own check with what they send. */
const FORMS = {
  new: { draw: (onDone: () => void) => { mount(() => createComponent(NewPasswordForm, { submitLabel: "Use a master password", onDone })); }, submit: "use-master-password", call: store.setMasterPassword, good: { "first-password": ONE, "first-password-again": ONE }, sent: [ONE, null] },
  change: { draw: (onClose: () => void) => { mount(() => createComponent(ChangePasswordDialog, { open: true, onClose })); }, submit: "submit-change-password", call: store.setMasterPassword, good: { "current-password": NOW, "new-password": ONE, "new-password-again": ONE }, sent: [ONE, NOW] },
  vault: { draw: (onClose: () => void) => { mount(() => createComponent(ToVaultDialog, { open: true, locked: true, onClose })); }, submit: "submit-switch-to-vault", call: store.moveKeyToVault, good: { "vault-password": NOW }, sent: [NOW] },
};
/** Types in the form's fields, then presses its button. */
function send(form: Form, typed: Typed): void {
  for (const [name, text] of Object.entries(typed)) field(name).value = text;
  press(FORMS[form].submit);
}

/** Each form's typing mistakes, made one after the other: what is typed, the field said at, the sentence, what the fields then hold. */
const MISTAKES: [Form, [Typed, string, string, Typed][]][] = [
  ["new", [
    [{}, "first-password", EMPTY, {}],
    [{ "first-password": "short", "first-password-again": "short" }, "first-password", SHORT, { "first-password": "", "first-password-again": "" }],
    [{ "first-password": ONE, "first-password-again": "long enough two" }, "first-password-again", DIFFER, { "first-password": ONE, "first-password-again": "" }],
  ]],
  ["change", [
    [{ "current-password": "", "new-password": ONE, "new-password-again": ONE }, "current-password", EMPTY, { "new-password": ONE }],
    [{ "current-password": NOW, "new-password": "short", "new-password-again": "short" }, "new-password", SHORT, { "current-password": NOW }],
    [{ "current-password": NOW, "new-password": ONE, "new-password-again": "long enough two" }, "new-password-again", DIFFER, { "current-password": NOW, "new-password": ONE }],
  ]],
  ["vault", [[{}, "vault-password", EMPTY, {}]]],
];

describe("a typing mistake", () => {
  it.each(MISTAKES)("%s: is said under its own field, which alone is emptied, and nothing is sent", (form, steps) => {
    FORMS[form].draw(() => undefined);
    for (const [typed, name, text, after] of steps) {
      send(form, typed);
      expectMistake(name, text);
      for (const [kept, value] of Object.entries(after)) expect(field(kept).value, kept).toBe(value);
    }
    expect(FORMS[form].call).not.toHaveBeenCalled();
  });

  it("keeps the hint in what describes the field, and goes when the field is typed in again", () => {
    FORMS.new.draw(() => undefined);
    send("new", { "first-password": ONE, "first-password-again": "long enough two" });
    const again = field("first-password-again");
    expect(again.getAttribute("aria-describedby")?.split(" ")).toHaveLength(2);
    again.dispatchEvent(new InputEvent("input", { bubbles: true }));
    expect(mistakes()).toEqual([]);
    expect(again.hasAttribute("aria-invalid")).toBe(false);
  });

  it.each([
    ["new", "weakPassword", "first-password", SHORT],
    ["change", "wrongPassword", "current-password", WRONG],
    ["vault", "wrongPassword", "vault-password", WRONG],
  ] as const)("%s: %s from the store is said under its field, with no Investigate, every field emptied", async (form, reason, name, text) => {
    FORMS[form].call.mockRejectedValueOnce(refusal(reason));
    FORMS[form].draw(() => undefined);
    send(form, FORMS[form].good);
    await vi.waitFor(() => { expect(mistakes()).toEqual([name]); });
    expectMistake(name, text);
    expect(FORMS[form].call).toHaveBeenCalledWith(...FORMS[form].sent);
    for (const sent of Object.keys(FORMS[form].good)) expect(field(sent).value, sent).toBe("");
  });

  it.each([
    ["new", "weakPassword", "first-password", SHORT],
    ["change", "wrongPassword", "current-password", WRONG],
    // Not the dialog's first field, which the dialog itself would focus again.
    ["change", "weakPassword", "new-password", SHORT],
    ["vault", "wrongPassword", "vault-password", WRONG],
  ] as const)("%s: the fields are off while the store answers, and on again before a refusal's field is focused", async (form, reason, name, text) => {
    let refuse: (error: unknown) => void = () => undefined;
    FORMS[form].call.mockReturnValueOnce(new Promise<void>((_, reject) => { refuse = reject; }));
    FORMS[form].draw(() => undefined);
    send(form, FORMS[form].good);
    const sent = Object.keys(FORMS[form].good);
    // Nothing can be typed meanwhile, which the late refusal would empty.
    expect(sent.map((f) => field(f).disabled)).toEqual(sent.map(() => true));
    // A browser takes the focus off a field it disables; jsdom leaves it there.
    if (document.activeElement instanceof HTMLElement) document.activeElement.blur();
    refuse(refusal(reason));
    await vi.waitFor(() => { expect(mistakes()).toEqual([name]); });
    expect(sent.map((f) => field(f).disabled)).toEqual(sent.map(() => false));
    expectMistake(name, text);
  });
});

describe("a real failure", () => {
  it.each([
    ["new", refusal("unreadable"), null],
    ["change", new Error("the sidecar is gone"), "the sidecar is gone"],
    ["vault", refusal("noVault"), null],
  ] as const)("%s: is said above the buttons, with Investigate, and the form is done once the store answers", async (form, error, text) => {
    FORMS[form].call.mockRejectedValueOnce(error);
    const done = vi.fn();
    FORMS[form].draw(done);
    send(form, FORMS[form].good);
    await vi.waitFor(() => { expect(failure()).not.toBeNull(); });
    if (text !== null) expect(failure()?.textContent).toBe(text);
    expect(mistakes()).toEqual([]);
    expect(investigate()).not.toBeNull();
    for (const sent of Object.keys(FORMS[form].good)) expect(field(sent).value, sent).toBe("");
    expect(done).not.toHaveBeenCalled();
    send(form, FORMS[form].good);
    await vi.waitFor(() => { expect(done).toHaveBeenCalledTimes(1); });
    expect(failure()).toBeNull();
    expect(FORMS[form].call).toHaveBeenCalledTimes(2);
  });
});

describe("the rest", () => {
  it("empties a new password's fields on Cancel", () => {
    const cancel = vi.fn();
    mount(() => createComponent(NewPasswordForm, { submitLabel: "Use", onCancel: cancel, onDone: () => undefined }));
    field("first-password").value = "typed";
    press("cancel-master-password");
    expect(field("first-password").value).toBe("");
    expect(cancel).toHaveBeenCalledTimes(1);
  });

  it("sends no password to go back to the vault from an open store, and closes", async () => {
    const close = vi.fn();
    mount(() => createComponent(ToVaultDialog, { open: true, locked: false, onClose: close }));
    press("submit-switch-to-vault");
    await vi.waitFor(() => { expect(close).toHaveBeenCalledTimes(1); });
    expect(store.moveKeyToVault).toHaveBeenCalledWith(null);
  });
});
