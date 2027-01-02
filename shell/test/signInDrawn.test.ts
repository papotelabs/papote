// @vitest-environment jsdom
// The browser sign-in screen and Settings' Sign out, drawn: a masked field the browser does not
// remember, each refusal said under it, the session kept on success, and Sign out only where a
// browser tab holds a session.

import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, describe, expect, it, vi } from "vitest";
import { SESSION_STORAGE_KEY, clearSession, loadSession } from "../src/api/session";

// The request the shell sends goes through the `fetch` taken at boot, never the global one.
const network = vi.hoisted(() => vi.fn<(input: string, init?: RequestInit) => Promise<Response>>());
vi.mock("../src/api/guard", async (importOriginal) => {
  const real = await importOriginal<typeof import("../src/api/guard")>();
  return { ...real, nativeFetch: (input: string, init?: RequestInit) => network(input, init) };
});
const signedIn = vi.hoisted(() => ({ value: true }));
const signOutAndReload = vi.hoisted(() => vi.fn(() => Promise.resolve()));
const signOutEverywhereAndReload = vi.hoisted(() => vi.fn(() => Promise.resolve()));
vi.mock("../src/state/browserAuth", async (importOriginal) => {
  const real = await importOriginal<typeof import("../src/state/browserAuth")>();
  return { ...real, signedInBrowser: () => signedIn.value, signOutAndReload, signOutEverywhereAndReload };
});

import { sit } from "../src/state/signInStrings";
import { SignIn } from "../src/ui/SignIn";
import { SignOut } from "../src/ui/settings/SignOut";

const KEY = "ab".repeat(32);
const SESSION = "cd".repeat(32);

let dispose: (() => void) | undefined;
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.replaceChildren();
  vi.unstubAllGlobals();
  clearSession();
});

function mount(ui: () => import("solid-js").JSX.Element): HTMLElement {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(ui, host);
  return host;
}

async function until(check: () => boolean): Promise<void> {
  await vi.waitFor(() => { expect(check()).toBe(true); });
}

function submit(host: HTMLElement, key: string): void {
  const field = host.querySelector("input");
  if (!field) throw new Error("no field");
  field.value = key;
  field.dispatchEvent(new InputEvent("input", { bubbles: true }));
  host.querySelector("form")?.dispatchEvent(new Event("submit", { bubbles: true, cancelable: true }));
}

describe("the sign-in screen of a phone that scanned a pairing QR", () => {
  it("signs in with the key from the address, once, without a press, and keeps it nowhere", async () => {
    network.mockReset();
    network.mockImplementation(() => Promise.resolve(new Response(JSON.stringify({ session: SESSION, expiresIn: 3600 }), { status: 200 })));
    const done = vi.fn();
    const host = mount(() => createComponent(SignIn, { onDone: done, autoKey: KEY }));
    await until(() => done.mock.calls.length === 1);
    expect(network).toHaveBeenCalledOnce();
    const body = network.mock.calls[0]?.[1]?.body;
    expect(typeof body === "string" ? (JSON.parse(body) as unknown) : null).toEqual({ key: KEY });
    expect(loadSession()?.session).toBe(SESSION);
    expect(host.querySelector("input")?.value).toBe("");
    expect(host.innerHTML).not.toContain(KEY);
  });

  it("says the key was refused and shows the form, empty", async () => {
    network.mockReset();
    network.mockImplementation(() => Promise.resolve(new Response(null, { status: 401 })));
    const host = mount(() => createComponent(SignIn, { onDone: () => undefined, autoKey: KEY }));
    await until(() => host.querySelector("[data-sign-in-error]")?.textContent === sit("error.wrong"));
    expect(host.querySelector("input")?.value).toBe("");
    expect(network).toHaveBeenCalledOnce();
  });
});

describe("the sign-in screen", () => {
  it("has a masked field a password manager can save and fill, in a real form with a Sign in button", () => {
    const host = mount(() => createComponent(SignIn, { onDone: () => undefined }));
    const field = host.querySelector("input");
    expect(field?.type).toBe("password");
    expect(field?.getAttribute("autocomplete")).toBe("current-password");
    expect(field?.getAttribute("name")).toBe("papote-access-key");
    expect(host.querySelector("form")?.getAttribute("autocomplete")).toBeNull();
    expect(field?.closest("form")).not.toBeNull();
    expect(host.querySelector("button[type=submit]")?.textContent).toBe(sit("button"));
  });

  it("ties the error to the field, and marks the field invalid after an empty, misshaped or refused key", async () => {
    network.mockReset();
    network.mockImplementation(() => Promise.resolve(new Response(null, { status: 401 })));
    const host = mount(() => createComponent(SignIn, { onDone: () => undefined }));
    const field = host.querySelector("input");
    expect(field?.hasAttribute("aria-describedby")).toBe(false);
    expect(field?.hasAttribute("aria-invalid")).toBe(false);
    for (const [typed, words] of [["", sit("error.empty")], ["nope", sit("error.shape")], [KEY, sit("error.wrong")]] as const) {
      submit(host, typed);
      await until(() => host.querySelector("[data-sign-in-error]")?.textContent === words);
      const error = host.querySelector("[data-sign-in-error]");
      expect(error?.id).not.toBe("");
      expect(field?.getAttribute("aria-describedby")).toBe(error?.id);
      expect(field?.getAttribute("aria-invalid")).toBe("true");
    }
  });

  it("does not mark the field invalid for a notice or the server's trouble", async () => {
    network.mockReset();
    network.mockImplementation(() => Promise.reject(new TypeError("Failed to fetch")));
    const host = mount(() => createComponent(SignIn, { onDone: () => undefined, notice: sit("expired") }));
    const field = host.querySelector("input");
    expect(field?.getAttribute("aria-describedby")).toBe(host.querySelector("[data-sign-in-error]")?.id);
    expect(field?.hasAttribute("aria-invalid")).toBe(false);
    submit(host, KEY);
    await until(() => host.querySelector("[data-sign-in-error]")?.textContent === sit("error.unreachable"));
    expect(field?.hasAttribute("aria-invalid")).toBe(false);
  });

  it("sends one request for a second submit while one is out", async () => {
    let release: (r: Response) => void = () => undefined;
    network.mockReset();
    network.mockImplementation(() => new Promise<Response>((resolve) => { release = resolve; }));
    const host = mount(() => createComponent(SignIn, { onDone: () => undefined }));
    submit(host, KEY);
    submit(host, KEY);
    host.querySelector("form")?.dispatchEvent(new Event("submit", { bubbles: true, cancelable: true }));
    await until(() => network.mock.calls.length === 1);
    expect(host.querySelector<HTMLButtonElement>("button[type=submit]")?.disabled).toBe(true);
    release(new Response(null, { status: 401 }));
    await until(() => host.querySelector("[data-sign-in-error]") !== null);
    expect(network).toHaveBeenCalledTimes(1);
  });

  it("shows the wait a 429 asks for, disables the button until it ends, and sends nothing meanwhile", async () => {
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });
    try {
      network.mockReset();
      network.mockImplementation(() => Promise.resolve(new Response(null, { status: 429, headers: { "Retry-After": "3" } })));
      const host = mount(() => createComponent(SignIn, { onDone: () => undefined }));
      const button = host.querySelector<HTMLButtonElement>("button[type=submit]");
      submit(host, KEY);
      await vi.waitFor(() => { expect(host.querySelector("[data-sign-in-error]")?.textContent).toBe(sit("error.tooMany.wait", { seconds: 3 })); });
      expect(button?.disabled).toBe(true);
      host.querySelector("form")?.dispatchEvent(new Event("submit", { bubbles: true, cancelable: true }));
      expect(network).toHaveBeenCalledTimes(1);
      vi.advanceTimersByTime(1000);
      await vi.waitFor(() => { expect(host.querySelector("[data-sign-in-error]")?.textContent).toBe(sit("error.tooMany.wait", { seconds: 2 })); });
      vi.advanceTimersByTime(2000);
      await vi.waitFor(() => { expect(button?.disabled).toBe(false); });
      expect(host.querySelector("[data-sign-in-error]")).toBeNull();
      // The screen going away stops the timer.
      submit(host, KEY);
      await vi.waitFor(() => { expect(button?.disabled).toBe(true); });
      dispose?.();
      dispose = undefined;
      expect(vi.getTimerCount()).toBe(0);
    } finally {
      vi.useRealTimers();
    }
  });

  it("says too many attempts with no wait when the server gave none", async () => {
    network.mockReset();
    network.mockImplementation(() => Promise.resolve(new Response(null, { status: 429 })));
    const host = mount(() => createComponent(SignIn, { onDone: () => undefined }));
    submit(host, KEY);
    await until(() => host.querySelector("[data-sign-in-error]")?.textContent === sit("error.tooMany"));
    expect(host.querySelector<HTMLButtonElement>("button[type=submit]")?.disabled).toBe(false);
  });

  it("says a wrong key, too many attempts and an unreachable server", async () => {
    for (const [response, words] of [
      [() => Promise.resolve(new Response(null, { status: 401 })), sit("error.wrong")],
      [() => Promise.resolve(new Response(null, { status: 429 })), sit("error.tooMany")],
      [() => Promise.reject(new TypeError("Failed to fetch")), sit("error.unreachable")],
    ] as const) {
      network.mockReset();
      network.mockImplementation(response);
      const host = mount(() => createComponent(SignIn, { onDone: () => undefined }));
      submit(host, KEY);
      await until(() => host.querySelector("[data-sign-in-error]")?.textContent === words);
      dispose?.();
      document.body.replaceChildren();
    }
  });

  it("keeps the session in memory (never the key, nothing in the storage) and calls onDone on success", async () => {
    network.mockReset();
    network.mockImplementation(() => Promise.resolve(new Response(JSON.stringify({ session: SESSION, expiresIn: 3600 }), { status: 200 })));
    const onDone = vi.fn();
    const host = mount(() => createComponent(SignIn, { onDone }));
    submit(host, KEY);
    await until(() => onDone.mock.calls.length === 1);
    expect(loadSession()?.session).toBe(SESSION);
    expect(sessionStorage.getItem(SESSION_STORAGE_KEY)).toBeNull();
  });

  it("sends the key trimmed and lowercased, and sends nothing for a typo", async () => {
    network.mockReset();
    network.mockImplementation(() => Promise.resolve(new Response(null, { status: 401 })));
    const host = mount(() => createComponent(SignIn, { onDone: () => undefined }));
    submit(host, `  ${KEY.toUpperCase()}\n`);
    await until(() => host.querySelector("[data-sign-in-error]")?.textContent === sit("error.wrong"));
    const body = network.mock.calls[0]?.[1]?.body;
    expect(JSON.parse(typeof body === "string" ? body : "null")).toEqual({ key: KEY });
    network.mockClear();
    submit(host, "not a key");
    await until(() => host.querySelector("[data-sign-in-error]")?.textContent === sit("error.shape"));
    expect(network).not.toHaveBeenCalled();
  });

  it("shows the session-ended note first", () => {
    const host = mount(() => createComponent(SignIn, { onDone: () => undefined, notice: sit("expired") }));
    expect(host.querySelector("[data-sign-in-error]")?.textContent).toBe(sit("expired"));
  });
});

describe("Sign out", () => {
  it("is drawn in a browser tab with a session, and signs out on press", async () => {
    signedIn.value = true;
    const host = mount(() => createComponent(SignOut, {}));
    const button = host.querySelector<HTMLButtonElement>("[data-action=sign-out]");
    expect(button?.textContent).toBe(sit("signOut"));
    button?.click();
    await until(() => signOutAndReload.mock.calls.length === 1);
  });

  it("says that closing the tab does not sign out, and offers Sign out everywhere beside it", async () => {
    signedIn.value = true;
    const host = mount(() => createComponent(SignOut, {}));
    expect(host.textContent).toContain("Closing the tab does not sign out");
    const everywhere = host.querySelector<HTMLButtonElement>("[data-action=sign-out-everywhere]");
    expect(everywhere?.textContent).toBe(sit("signOutEverywhere"));
    signOutEverywhereAndReload.mockClear();
    everywhere?.click();
    await until(() => signOutEverywhereAndReload.mock.calls.length === 1);
    expect(host.querySelector<HTMLButtonElement>("[data-action=sign-out]")?.disabled).toBe(true);
  });

  it("is not drawn in the desktop app or the dev server", () => {
    signedIn.value = false;
    const host = mount(() => createComponent(SignOut, {}));
    expect(host.querySelector("[data-action=sign-out]")).toBeNull();
    signedIn.value = true;
  });
});
