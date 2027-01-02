// @vitest-environment jsdom
// Settings › General › Remote backend: the checks on what is typed (hostile inputs included), the
// command calls (success, the app's error text, read-only from the environment, restart required)
// and the section hidden outside the desktop app.

import { createComponent, type JSX } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, describe, expect, it, vi } from "vitest";
import { FLAGS_OFF, takeFlags } from "../src/state/experimental";
import { flushPending } from "../src/state/keptCells";
import { addressProblem, createRemoteBackend, isRemoteStatus, keyProblem, savedKeyApplies, type RemoteSeam, type RemoteStatus } from "../src/state/remoteBackend";
import { rbt } from "../src/state/remoteBackendStrings";
import { RemoteBackend } from "../src/ui/settings/RemoteBackend";

/** The app's commands reject with a plain string, which is what the shell must show as is. */
// eslint-disable-next-line @typescript-eslint/prefer-promise-reject-errors
const tauriRefuses = (reason: unknown): Promise<never> => Promise.reject(reason);

const KEY = "ab".repeat(32);

function status(over: Partial<RemoteStatus> = {}): RemoteStatus {
  return { address: null, keySet: false, active: "local", activeAddress: null, problem: null, restartRequired: false, enabled: true, ...over };
}

describe("addressProblem", () => {
  it.each(["https://papote.example.com", "https://papote.example.com/", "HTTPS://Host.example:8443", "https://10.0.0.1:7420", "https://localhost"])(
    "accepts %s",
    (text) => { expect(addressProblem(text)).toBeNull(); },
  );

  it.each([
    ["", "error.address.empty"],
    ["   ", "error.address.empty"],
    ["x".repeat(301), "error.address.empty"],
    ["https://exa mple.com", "error.address.chars"],
    ["https://exämple.com", "error.address.chars"],
    ["https://host\u0000", "error.address.chars"],
    ["http://host.example", "error.address.scheme"],
    ["host.example", "error.address.scheme"],
    ["javascript:alert(1)", "error.address.scheme"],
    ["wss://host.example", "error.address.scheme"],
    ["https://user:pw@host.example", "error.address.user"],
    ["https://host.example/path", "error.address.path"],
    ["https://host.example?x=1", "error.address.path"],
    ["https://host.example#frag", "error.address.path"],
    ["https://host.example\\evil", "error.address.path"],
    ["https://host%2eexample", "error.address.path"],
    ["https://host.example//", "error.address.path"],
    ["https://", "error.address.host"],
    ["https://-bad.example", "error.address.host"],
    ["https://host_name.example", "error.address.host"],
    ["https://[::1]:7420", "error.address.ipv6"],
    ["https://[::1", "error.address.ipv6"],
    ["https://[zz]", "error.address.ipv6"],
    ["https://[2001:db8::1]", "error.address.ipv6"],
    ["https://host.example:", "error.address.port"],
    ["https://host.example:0", "error.address.port"],
    ["https://host.example:65536", "error.address.port"],
    ["https://host.example:80a", "error.address.port"],
    ["https://[::1]x", "error.address.ipv6"],
  ] as const)("refuses %j with %s", (text, key) => { expect(addressProblem(text)).toBe(key); });

  it("tells a person who typed an IPv6 literal to use a host name", () => {
    expect(rbt("error.address.ipv6")).toContain("host name");
  });
});

describe("keyProblem", () => {
  it("takes 32 to 128 lowercase hex, and an empty key only when one is saved", () => {
    expect(keyProblem("a".repeat(32), false)).toBeNull();
    expect(keyProblem(` ${"f".repeat(128)} `, false)).toBeNull();
    expect(keyProblem("", true)).toBeNull();
    expect(keyProblem("  ", false)).toBe("error.key.required");
    for (const bad of ["a".repeat(31), "a".repeat(129), "A".repeat(32), `${"a".repeat(31)}g`, `${"a".repeat(32)}\n${"a".repeat(32)}`]) {
      expect(keyProblem(bad, true)).toBe("error.key.shape");
    }
  });
});

describe("savedKeyApplies", () => {
  const saved = { address: "https://a.example:8443", keySet: true };
  it("is true for the same origin however it is written", () => {
    for (const typed of ["https://a.example:8443", "HTTPS://A.EXAMPLE:8443/", " https://a.example:8443 "]) expect(savedKeyApplies(saved, typed), typed).toBe(true);
  });
  it("is false for another origin, no saved key, no saved address or text that is no address", () => {
    for (const typed of ["https://a.example", "http://a.example:8443", "https://b.example:8443", "a.example", "", "https://"]) expect(savedKeyApplies(saved, typed), typed).toBe(false);
    expect(savedKeyApplies({ address: "https://a.example", keySet: false }, "https://a.example")).toBe(false);
    expect(savedKeyApplies({ address: null, keySet: true }, "https://a.example")).toBe(false);
    expect(savedKeyApplies({ address: "not an address", keySet: true }, "not an address")).toBe(false);
  });
});

describe("the commands", () => {
  /** A seam whose members are recorded; each answers `answer`. */
  function seamOf(answer: () => Promise<unknown>): RemoteSeam & { set: ReturnType<typeof vi.fn>; clear: ReturnType<typeof vi.fn>; restart: ReturnType<typeof vi.fn> } {
    return { set: vi.fn(answer), clear: vi.fn(answer), restart: vi.fn(answer) };
  }
  const bridgeOf = (invoke: unknown) => () => Promise.resolve({ invoke: invoke as never });

  it("reads the status with a plain invoke, and changes it through the launch seam, never a direct invoke", async () => {
    const invoke = vi.fn(() => Promise.resolve(status()));
    const seam = seamOf(() => Promise.resolve(status({ address: "https://h.example", keySet: true })));
    const api = createRemoteBackend(bridgeOf(invoke), seam);
    expect((await api.save(" https://h.example ", "")).ok).toBe(true);
    expect(seam.set).toHaveBeenLastCalledWith("https://h.example");
    await api.save("https://h.example", ` ${KEY} `);
    expect(seam.set).toHaveBeenLastCalledWith("https://h.example", KEY);
    await api.get();
    expect(invoke).toHaveBeenCalledExactlyOnceWith("remote_backend_get");
    await api.clear();
    expect(seam.clear).toHaveBeenCalledOnce();
    await api.restart();
    expect(seam.restart).toHaveBeenCalledOnce();
    // Nothing but the read went through invoke.
    expect(invoke).toHaveBeenCalledTimes(1);
  });

  it("gives the error text as is, whatever was thrown", async () => {
    for (const [thrown, text] of [["The key was refused.", "The key was refused."], [new Error("boom"), "boom"], [42, rbt("error.unknown")]] as const) {
      const seam = seamOf(() => tauriRefuses(thrown));
      const api = createRemoteBackend(bridgeOf(() => tauriRefuses(thrown)), seam);
      expect(await api.get()).toEqual({ ok: false, message: text });
      expect(await api.save("https://h.example", KEY)).toEqual({ ok: false, message: text });
      expect(await api.clear()).toEqual({ ok: false, message: text });
      expect(await api.restart()).toBe(text);
    }
  });

  it("refuses an answer that is not a status, instead of casting it", async () => {
    const answers: unknown[] = [null, "ok", 3, {}, status({ active: "other" as never }), { ...status(), keySet: "yes" }, { ...status(), address: 7 }, { ...status(), enabled: undefined }, { ...status(), restartRequired: null }];
    for (const answer of answers) {
      const api = createRemoteBackend(bridgeOf(() => Promise.resolve(answer)), seamOf(() => Promise.resolve(answer)));
      expect(await api.get(), JSON.stringify(answer)).toEqual({ ok: false, message: rbt("error.unknown") });
      expect(await api.clear(), JSON.stringify(answer)).toEqual({ ok: false, message: rbt("error.unknown") });
    }
    expect(isRemoteStatus(status({ active: "env", address: "https://h.example", problem: "p" }))).toBe(true);
  });

  it("restart answers a sentence even when the call returns", async () => {
    const api = createRemoteBackend(bridgeOf(() => Promise.resolve(null)), seamOf(() => Promise.resolve(null)));
    expect(await api.restart()).toBe(rbt("error.restart"));
  });
});

let dispose: (() => void) | undefined;
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.replaceChildren();
  vi.unstubAllGlobals();
  takeFlags({ ...FLAGS_OFF });
});

function mount(ui: () => JSX.Element): HTMLElement {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(ui, host);
  return host;
}

type Handler = (command: string, args?: Record<string, unknown>) => Promise<unknown>;

function drawn(handler: Handler, inTauri = true, flagOn = true, always = false): { host: HTMLElement; invoke: ReturnType<typeof vi.fn> } {
  vi.stubGlobal("isTauri", inTauri ? true : undefined);
  takeFlags({ ...FLAGS_OFF, remoteBackend: flagOn });
  const invoke = vi.fn(handler);
  // The read goes through invoke; the changes through the seam, which this adapter records on the same mock.
  const seam: RemoteSeam = {
    set: (address, key) => invoke("remote_backend_set", key == null ? { address } : { address, key }),
    clear: () => invoke("remote_backend_clear", undefined),
    restart: () => invoke("remote_backend_restart"),
  };
  const host = mount(() => createComponent(RemoteBackend, { bridge: () => Promise.resolve({ invoke: invoke as never }), seam, always }));
  return { host, invoke };
}

const until = (check: () => boolean) => vi.waitFor(() => { expect(check()).toBe(true); });
const field = (host: HTMLElement, name: string) => host.querySelector<HTMLInputElement>(`input[name=${name}]`);
const action = (host: HTMLElement, name: string) => host.querySelector<HTMLButtonElement>(`[data-action=${name}]`);

function type(input: HTMLInputElement | null, value: string): void {
  if (!input) throw new Error("no field");
  input.value = value;
  input.dispatchEvent(new InputEvent("input", { bubbles: true }));
}

const submit = (host: HTMLElement) => { host.querySelector("form")?.dispatchEvent(new Event("submit", { bubbles: true, cancelable: true })); };
const error = (host: HTMLElement) => host.querySelector("[data-save-error]")?.textContent ?? null;

describe("the section", () => {
  it("is not drawn outside the desktop app, and asks nothing", () => {
    const { host, invoke } = drawn(() => Promise.resolve(status()), false);
    expect(host.querySelector("[data-settings-section=remote-backend]")).toBeNull();
    expect(invoke).not.toHaveBeenCalled();
  });

  it("is not drawn while the Remote backend flag is off, and shows only a pending restart", async () => {
    const { host, invoke } = drawn(() => Promise.resolve(status()), true, false);
    await until(() => invoke.mock.calls.length === 1);
    expect(host.querySelector("[data-settings-section=remote-backend]")).toBeNull();
    expect(host.querySelector("[data-part=remote-restart]")).toBeNull();
    const pending = drawn(() => Promise.resolve(status({ address: "https://h.example", keySet: true, restartRequired: true, enabled: false })), true, false);
    await until(() => pending.host.querySelector("[data-part=remote-restart]") !== null);
    expect(pending.host.querySelector("[data-settings-section=remote-backend]")).toBeNull();
    expect(pending.host.querySelector("form")).toBeNull();
  });

  it("is drawn while the flag is off when asked to always draw (the key-refused dialog)", async () => {
    const { host } = drawn(() => Promise.resolve(status({ active: "saved", activeAddress: "https://h.example", enabled: false })), true, false, true);
    await until(() => host.querySelector("[data-settings-section=remote-backend] form") !== null);
  });

  it("follows the flag live, and reads the status again when it changes", async () => {
    let restartRequired = false;
    const { host, invoke } = drawn(() => Promise.resolve(status({ restartRequired })), true, false);
    await until(() => invoke.mock.calls.length === 1);
    expect(host.querySelector("[data-settings-section=remote-backend]")).toBeNull();
    restartRequired = true;
    takeFlags({ ...FLAGS_OFF, remoteBackend: true });
    await until(() => host.querySelector("[data-settings-section=remote-backend]") !== null);
    expect(invoke).toHaveBeenCalledTimes(2);
    await until(() => host.querySelector("[data-part=remote-restart]") !== null);
    takeFlags({ ...FLAGS_OFF });
    await until(() => host.querySelector("[data-settings-section=remote-backend]") === null);
    expect(invoke).toHaveBeenCalledTimes(3);
    await until(() => host.querySelector("[data-settings-section=remote-backend-restart]") !== null);
  });

  it("shows the local backend, an empty address and a masked, not prefilled key field", async () => {
    const { host } = drawn(() => Promise.resolve(status()));
    await until(() => host.querySelector("[data-part=remote-now]") !== null);
    expect(host.querySelector("[data-part=remote-now]")?.textContent).toBe(rbt("now.local"));
    expect(field(host, "remoteAddress")?.value).toBe("");
    expect(field(host, "remoteKey")?.type).toBe("password");
    expect(field(host, "remoteKey")?.value).toBe("");
    expect(field(host, "remoteKey")?.placeholder).toBe(rbt("key.placeholder"));
    expect(action(host, "clear-remote-backend")?.disabled).toBe(true);
    expect(host.querySelector("[data-part=remote-restart]")).toBeNull();
  });

  it("shows the remote address and says a key is saved without showing it", async () => {
    const { host } = drawn(() => Promise.resolve(status({ address: "https://h.example", keySet: true, active: "saved", activeAddress: "https://h.example" })));
    await until(() => field(host, "remoteAddress")?.value === "https://h.example");
    expect(host.querySelector("[data-part=remote-now]")?.textContent).toBe(rbt("now.remote", { address: "https://h.example" }));
    expect(field(host, "remoteKey")?.placeholder).toBe(rbt("key.saved"));
    expect(field(host, "remoteKey")?.value).toBe("");
  });

  it("is read-only when the environment sets the backend", async () => {
    const { host } = drawn(() => Promise.resolve(status({ active: "env", activeAddress: "https://e.example" })));
    await until(() => host.querySelector("[data-part=remote-now]") !== null);
    expect(host.querySelector("[data-part=remote-now]")?.textContent).toBe(rbt("now.env", { address: "https://e.example" }));
    expect(host.querySelector("form")).toBeNull();
  });

  it("shows a broken setting's problem", async () => {
    const { host } = drawn(() => Promise.resolve(status({ active: "broken", problem: "The keychain is locked." })));
    await until(() => host.querySelector("[data-part=remote-problem]") !== null);
    expect(host.querySelector("[data-part=remote-now]")?.textContent).toBe(rbt("now.broken"));
    expect(host.querySelector("[data-part=remote-problem]")?.textContent).toContain("The keychain is locked.");
  });

  it("says when the setting could not be read, and tries again", async () => {
    let calls = 0;
    const { host } = drawn(() => (++calls === 1 ? tauriRefuses("Keychain unavailable.") : Promise.resolve(status())));
    await until(() => host.querySelector("[data-action=retry-remote-backend]") !== null);
    expect(host.textContent).toContain(rbt("loadFailed", { message: "Keychain unavailable." }));
    action(host, "retry-remote-backend")?.click();
    await until(() => field(host, "remoteAddress") !== null);
  });

  it("refuses bad input before any call, without repeating the key", async () => {
    const { host, invoke } = drawn(() => Promise.resolve(status()));
    await until(() => field(host, "remoteAddress") !== null);
    type(field(host, "remoteAddress"), "http://h.example");
    type(field(host, "remoteKey"), KEY);
    submit(host);
    expect(error(host)).toBe(rbt("error.address.scheme"));
    type(field(host, "remoteAddress"), "https://h.example");
    type(field(host, "remoteKey"), "NOT-A-KEY");
    submit(host);
    expect(error(host)).toBe(rbt("error.key.shape"));
    expect(host.textContent).not.toContain("NOT-A-KEY");
    type(field(host, "remoteKey"), "");
    submit(host);
    expect(error(host)).toBe(rbt("error.key.required"));
    expect(invoke).toHaveBeenCalledTimes(1);
  });

  it("saves, empties the key field, and offers the restart", async () => {
    const saved = status({ address: "https://h.example", keySet: true, restartRequired: true });
    const { host, invoke } = drawn((command) => Promise.resolve(command === "remote_backend_set" ? saved : status()));
    await until(() => field(host, "remoteAddress") !== null);
    type(field(host, "remoteAddress"), "https://h.example");
    type(field(host, "remoteKey"), KEY);
    submit(host);
    await until(() => host.querySelector("[data-part=remote-restart]") !== null);
    expect(invoke).toHaveBeenCalledWith("remote_backend_set", { address: "https://h.example", key: KEY });
    expect(field(host, "remoteKey")?.value).toBe("");
    expect(field(host, "remoteKey")?.placeholder).toBe(rbt("key.saved"));
    expect(host.textContent).toContain(rbt("done"));
    expect(host.textContent).not.toContain(KEY);
  });

  it("keeps the saved key when the address keeps its origin (case, a closing slash, the default port)", async () => {
    const { host, invoke } = drawn((command) => Promise.resolve(command === "remote_backend_set" ? status({ keySet: true }) : status({ address: "https://a.example", keySet: true })));
    await until(() => field(host, "remoteAddress")?.value === "https://a.example");
    type(field(host, "remoteAddress"), "https://A.example:443/");
    expect(field(host, "remoteKey")?.placeholder).toBe(rbt("key.saved"));
    submit(host);
    await until(() => invoke.mock.calls.some(([c]) => c === "remote_backend_set"));
    expect(invoke).toHaveBeenCalledWith("remote_backend_set", { address: "https://A.example:443/" });
  });

  it("asks for the key again when the address changes origin, and sends nothing until it is typed", async () => {
    const { host, invoke } = drawn((command) => Promise.resolve(command === "remote_backend_set" ? status({ keySet: true }) : status({ address: "https://a.example", keySet: true })));
    await until(() => field(host, "remoteAddress")?.value === "https://a.example");
    for (const other of ["https://b.example", "https://a.example:8443", "https://sub.a.example", "https://a.exampl"]) {
      type(field(host, "remoteAddress"), other);
      expect(field(host, "remoteKey")?.placeholder, other).toBe(rbt("key.placeholder"));
      submit(host);
      expect(error(host), other).toBe(rbt("error.key.required"));
    }
    expect(invoke.mock.calls.some(([c]) => c === "remote_backend_set")).toBe(false);
    // Back to the saved origin: the saved key goes with it again.
    type(field(host, "remoteAddress"), "https://a.example");
    expect(field(host, "remoteKey")?.placeholder).toBe(rbt("key.saved"));
    type(field(host, "remoteAddress"), "https://b.example");
    type(field(host, "remoteKey"), KEY);
    submit(host);
    await until(() => invoke.mock.calls.some(([c]) => c === "remote_backend_set"));
    expect(invoke).toHaveBeenCalledWith("remote_backend_set", { address: "https://b.example", key: KEY });
  });

  it("shows the app's refusal as is and leaves the form usable", async () => {
    const { host } = drawn((command) => (command === "remote_backend_set" ? tauriRefuses("The keychain refused the key.") : Promise.resolve(status())));
    await until(() => field(host, "remoteAddress") !== null);
    type(field(host, "remoteAddress"), "https://h.example");
    type(field(host, "remoteKey"), KEY);
    submit(host);
    await until(() => error(host) === "The keychain refused the key.");
    expect(action(host, "save-remote-backend")?.disabled).toBe(false);
  });

  it("goes back to the local backend", async () => {
    const { host, invoke } = drawn((command) =>
      Promise.resolve(command === "remote_backend_clear" ? status({ restartRequired: true, active: "saved", activeAddress: "https://h.example" }) : status({ address: "https://h.example", keySet: true, active: "saved", activeAddress: "https://h.example" })),
    );
    await until(() => action(host, "clear-remote-backend")?.disabled === false);
    action(host, "clear-remote-backend")?.click();
    await until(() => host.querySelector("[data-part=remote-restart]") !== null);
    expect(invoke).toHaveBeenCalledWith("remote_backend_clear", undefined);
    expect(host.textContent).toContain(rbt("cleared"));
    expect(field(host, "remoteAddress")?.value).toBe("");
  });

  it("says a clear refusal", async () => {
    const { host } = drawn((command) => (command === "remote_backend_clear" ? tauriRefuses("Could not remove the key.") : Promise.resolve(status({ keySet: true }))));
    await until(() => action(host, "clear-remote-backend")?.disabled === false);
    action(host, "clear-remote-backend")?.click();
    await until(() => error(host) === "Could not remove the key.");
  });

  it("restarts on Restart now, and says when the app could not", async () => {
    const { host, invoke } = drawn((command) => (command === "remote_backend_restart" ? tauriRefuses("Could not restart.") : Promise.resolve(status({ restartRequired: true }))));
    await until(() => action(host, "restart-remote-backend") !== null);
    action(host, "restart-remote-backend")?.click();
    await until(() => error(host) === "Could not restart.");
    expect(invoke).toHaveBeenCalledWith("remote_backend_restart");
  });

  it("keeps the address typed on this machine until saved, never the access key", async () => {
    const first = drawn(() => Promise.resolve(status()));
    await until(() => field(first.host, "remoteAddress") !== null);
    type(field(first.host, "remoteAddress"), "https://kept.example");
    type(field(first.host, "remoteKey"), KEY);
    flushPending();
    const stored = Object.keys(localStorage).map((k) => localStorage.getItem(k) ?? "").join("\n");
    expect(stored.includes("https://kept.example")).toBe(true);
    expect(stored.includes(KEY)).toBe(false);
    dispose?.();
    const again = drawn(() => Promise.resolve(status()));
    await until(() => field(again.host, "remoteAddress")?.value === "https://kept.example");
    expect(field(again.host, "remoteKey")?.value).toBe("");
  });

  it("never keeps an address with a password or a query in it, and comes back with the saved one", async () => {
    const stored = (text: string) => Object.values(localStorage).some((v) => String(v).includes(text));
    const saved = () => Promise.resolve(status({ address: "https://saved.example", keySet: true }));
    const first = drawn(saved);
    await until(() => field(first.host, "remoteAddress")?.value === "https://saved.example");
    type(field(first.host, "remoteAddress"), "https://typed.example");
    flushPending();
    expect(stored("typed.example")).toBe(true);
    for (const parts of [["https://me:", "@typed.example"], ["https://typed.example?key=", ""]]) {
      const marker = ["kept", "marker", String(Math.random()).slice(2)].join("-");
      type(field(first.host, "remoteAddress"), [parts[0], marker, parts[1]].join(""));
      expect(field(first.host, "remoteAddress")?.value.includes(marker)).toBe(true);
      flushPending();
      expect(stored(marker)).toBe(false);
      expect(stored("typed.example")).toBe(false);
    }
    dispose?.();
    const again = drawn(saved);
    await until(() => field(again.host, "remoteAddress")?.value === "https://saved.example");
  });
});
