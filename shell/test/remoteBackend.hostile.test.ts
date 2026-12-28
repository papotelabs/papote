// @vitest-environment jsdom
// Settings › Remote backend and the sign-in screen against hostile text (a compromised app or
// server answering) and against leaks of the key (the DOM, storage, a second press).
// remoteBackend.test.ts has the plain cases.

import { createComponent, type JSX } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, describe, expect, it, vi } from "vitest";
import { clearSession } from "../src/api/session";
import { FLAGS_OFF, takeFlags } from "../src/state/experimental";
import { addressProblem, keyProblem, type RemoteSeam, type RemoteStatus } from "../src/state/remoteBackend";
import { rbt } from "../src/state/remoteBackendStrings";
import { sit } from "../src/state/signInStrings";
import { SignIn } from "../src/ui/SignIn";
import { RemoteBackend } from "../src/ui/settings/RemoteBackend";

const KEY = "ab".repeat(32);
const EVIL = '<img src=x onerror="document.body.dataset.pwned=1"><script>document.body.dataset.pwned=1</script><a href="javascript:alert(1)">x</a>';

function status(over: Partial<RemoteStatus> = {}): RemoteStatus {
  return { address: null, keySet: false, active: "local", activeAddress: null, problem: null, restartRequired: false, enabled: true, ...over };
}

let dispose: (() => void) | undefined;
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.replaceChildren();
  delete document.body.dataset.pwned;
  vi.unstubAllGlobals();
  takeFlags({ ...FLAGS_OFF });
  clearSession();
});

function mount(ui: () => JSX.Element): HTMLElement {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(ui, host);
  return host;
}

type Handler = (command: string, args?: Record<string, unknown>) => Promise<unknown>;
function drawn(handler: Handler): { host: HTMLElement; invoke: ReturnType<typeof vi.fn> } {
  vi.stubGlobal("isTauri", true);
  takeFlags({ ...FLAGS_OFF, remoteBackend: true });
  const invoke = vi.fn(handler);
  // The read goes through invoke; the changes through the seam, which this adapter records on the same mock.
  const seam: RemoteSeam = {
    set: (address, key) => invoke("remote_backend_set", key == null ? { address } : { address, key }),
    clear: () => invoke("remote_backend_clear", undefined),
    restart: () => invoke("remote_backend_restart"),
  };
  const host = mount(() => createComponent(RemoteBackend, { bridge: () => Promise.resolve({ invoke: invoke as never }), seam }));
  return { host, invoke };
}

const until = (check: () => boolean) => vi.waitFor(() => { expect(check()).toBe(true); });
const field = (host: HTMLElement, name: string) => host.querySelector<HTMLInputElement>(`input[name=${name}]`);
const action = (host: HTMLElement, name: string) => host.querySelector<HTMLButtonElement>(`[data-action=${name}]`);
const submit = (host: HTMLElement) => { host.querySelector("form")?.dispatchEvent(new Event("submit", { bubbles: true, cancelable: true })); };
function type(input: HTMLInputElement | null, value: string): void {
  if (!input) throw new Error("no field");
  input.value = value;
  input.dispatchEvent(new InputEvent("input", { bubbles: true }));
}
// eslint-disable-next-line @typescript-eslint/prefer-promise-reject-errors
const refuse = (reason: unknown): Promise<never> => Promise.reject(reason);

describe("text from the app is text", () => {
  it("draws a hostile address, problem, load error and refusal as characters: no element, no script, no handler", async () => {
    const { host, invoke } = drawn((command) => {
      if (command === "remote_backend_set") return refuse(EVIL);
      return Promise.resolve(status({ address: EVIL, keySet: true, active: "saved", activeAddress: EVIL, problem: EVIL, restartRequired: true }));
    });
    await until(() => host.querySelector("[data-part=remote-problem]") !== null);
    expect(host.querySelector("[data-part=remote-now]")?.textContent).toContain(EVIL);
    expect(host.querySelector("[data-part=remote-problem]")?.textContent).toContain(EVIL);
    type(field(host, "remoteAddress"), "https://h.example");
    // Another origin than the saved (hostile) address: the key must be typed again.
    submit(host);
    expect(host.querySelector("[data-save-error]")?.textContent).toBe(rbt("error.key.required"));
    type(field(host, "remoteKey"), KEY);
    submit(host);
    await until(() => host.querySelector("[data-save-error]")?.textContent === EVIL);
    expect(invoke).toHaveBeenCalledWith("remote_backend_set", { address: "https://h.example", key: KEY });
    expect(host.querySelector("img, script, iframe, a[href^=javascript]")).toBeNull();
    expect(host.innerHTML).not.toContain("<img");
    expect(host.innerHTML).not.toContain("<script");
    expect(document.body.dataset.pwned).toBeUndefined();
  });

  it("draws a load failure as text too", async () => {
    const { host } = drawn(() => refuse(EVIL));
    await until(() => host.querySelector("[data-action=retry-remote-backend]") !== null);
    expect(host.textContent).toContain(EVIL);
    expect(host.querySelector("img, script")).toBeNull();
  });

  it("refuses a status with the wrong types as a failed read, without drawing a key or throwing", async () => {
    const weird = { address: 7, keySet: "yes", active: "nonsense", activeAddress: { toString: () => "x" }, problem: 0, restartRequired: "true", key: KEY, token: KEY };
    const { host } = drawn(() => Promise.resolve(weird));
    await until(() => host.querySelector("[data-action=retry-remote-backend]") !== null);
    expect(host.querySelector("[data-part=remote-now]")).toBeNull();
    expect(host.textContent).toContain(rbt("loadFailed", { message: rbt("error.unknown") }));
    expect(host.textContent).not.toContain(KEY);
    expect(host.innerHTML).not.toContain(KEY);
  });

  it("drops the answer of an older read when a newer one was asked for: the latest call wins", async () => {
    const answers: ((s: RemoteStatus) => void)[] = [];
    const { host, invoke } = drawn(() => new Promise<RemoteStatus>((resolve) => { answers.push(resolve); }));
    await until(() => answers.length === 1);
    // The flag changing asks again while the first read is still out.
    takeFlags({ ...FLAGS_OFF, remoteBackend: false });
    await until(() => answers.length === 2);
    answers[1]?.(status({ address: "https://new.example", active: "saved", activeAddress: "https://new.example", restartRequired: true, enabled: false }));
    await until(() => host.querySelector("[data-part=remote-restart]") !== null);
    // The first read answers last, with a status that has no restart waiting: it must change nothing.
    answers[0]?.(status({ address: "https://old.example" }));
    for (let i = 0; i < 10; i += 1) await Promise.resolve();
    expect(invoke).toHaveBeenCalledTimes(2);
    expect(host.querySelector("[data-part=remote-restart]")).not.toBeNull();
  });
});

describe("the access key typed in settings", () => {
  it("is in no attribute, no storage and no text while typed, after a refused save and after a saved one", async () => {
    const setItem = vi.fn();
    vi.stubGlobal("localStorage", { getItem: () => null, setItem, removeItem: vi.fn() });
    let accept = false;
    const { host, invoke } = drawn((command) => {
      if (command === "remote_backend_set") return accept ? Promise.resolve(status({ address: "https://h.example", keySet: true })) : refuse(`The keychain refused ${EVIL}`);
      return Promise.resolve(status());
    });
    await until(() => field(host, "remoteKey") !== null);
    type(field(host, "remoteAddress"), "https://h.example");
    type(field(host, "remoteKey"), KEY);
    expect(host.innerHTML).not.toContain(KEY);
    submit(host);
    await until(() => host.querySelector("[data-save-error]") !== null);
    expect(field(host, "remoteKey")?.value).toBe("");
    expect(host.innerHTML).not.toContain(KEY);
    expect(host.textContent).not.toContain(KEY);
    accept = true;
    type(field(host, "remoteKey"), KEY);
    submit(host);
    await until(() => host.textContent.includes(rbt("done")));
    expect(field(host, "remoteKey")?.value).toBe("");
    expect(host.innerHTML).not.toContain(KEY);
    expect(JSON.stringify(Object.fromEntries(Object.entries(sessionStorage)))).not.toContain(KEY);
    expect(setItem).not.toHaveBeenCalled();
    expect(invoke.mock.calls.filter(([c]) => c === "remote_backend_set")).toHaveLength(2);
  });

  it("is emptied by Use the local backend too, and a second press while saving sends nothing more", async () => {
    let release: (s: RemoteStatus) => void = () => undefined;
    const { host, invoke } = drawn((command) => {
      if (command === "remote_backend_set") return new Promise<RemoteStatus>((resolve) => { release = resolve; });
      return Promise.resolve(status({ address: "https://a.example", keySet: true }));
    });
    await until(() => field(host, "remoteKey") !== null && action(host, "clear-remote-backend")?.disabled === false);
    type(field(host, "remoteKey"), KEY);
    submit(host);
    submit(host);
    submit(host);
    await until(() => invoke.mock.calls.some(([c]) => c === "remote_backend_set"));
    expect(invoke.mock.calls.filter(([c]) => c === "remote_backend_set")).toHaveLength(1);
    expect(field(host, "remoteKey")?.value).toBe("");
    release(status({ address: "https://a.example", keySet: true }));
    await until(() => action(host, "save-remote-backend")?.disabled === false);
    type(field(host, "remoteKey"), KEY);
    action(host, "clear-remote-backend")?.click();
    await until(() => invoke.mock.calls.some(([c]) => c === "remote_backend_clear"));
    expect(field(host, "remoteKey")?.value).toBe("");
  });

  it("is checked against the same shape here and in the form: nothing but 32 to 128 lowercase hex goes to the app", () => {
    for (const bad of ["", `${KEY}\n${KEY}`, `${KEY}\u0000`, KEY.toUpperCase(), "\uff41".repeat(32), `${KEY}${KEY}${KEY}`, "<script>", `ab cd${KEY}`]) {
      expect(keyProblem(bad, false) !== null, JSON.stringify(bad)).toBe(true);
    }
    expect(keyProblem(KEY, false)).toBeNull();
  });
});

describe("the address typed in settings", () => {
  it("refuses what would send the key somewhere else than the host it names, or in clear", () => {
    for (const text of [
      "http://h.example", "https://h.example@evil.example", "https://h.example:443@evil.example", "https://evil.example\\@h.example", "https://h.example/..", "https://h.example\u202e.com",
      "https://h.example\n.evil.example", "https://\uff48.example", "https://h.example%2f@evil.example", "https://h.example:443/", "ftp://h.example", "wss://h.example", "https:/h.example", "https:h.example",
      "https://h.example:65536", "https://[::1]:99999", "https://h.example:١٢٣",
    ]) {
      const problem = addressProblem(text);
      if (text === "https://h.example:443/") expect(problem, text).toBeNull();
      else expect(problem, JSON.stringify(text)).not.toBeNull();
    }
  });
});

describe("the sign-in screen", () => {
  it("draws a hostile notice as text, and keeps the key out of the markup while typing", () => {
    const host = mount(() => createComponent(SignIn, { onDone: () => undefined, notice: EVIL }));
    expect(host.querySelector("[data-sign-in-error]")?.textContent).toBe(EVIL);
    expect(host.querySelector("img, script, a")).toBeNull();
    const input = host.querySelector("input");
    expect(input?.type).toBe("password");
    if (input) { input.value = KEY; input.dispatchEvent(new InputEvent("input", { bubbles: true })); }
    expect(host.innerHTML).not.toContain(KEY);
    expect(document.body.dataset.pwned).toBeUndefined();
    expect(sit("button")).not.toBe("");
  });
});
