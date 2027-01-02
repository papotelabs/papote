// @vitest-environment jsdom
// What a phone brings when it scans a pairing QR: `#key=<hex>` in the address. It is taken
// out of the address at once (api/hashKey.ts), used once for the sign-in (state/signIn.ts), never
// stored; and the `papote:phone.*` host calls that a plugin's views make (plugins/hostCalls.ts).

import { afterEach, describe, expect, it, vi } from "vitest";
import { HASH_KEY_NAME, takeHashKey, type HashPlace } from "../src/api/hashKey";
import { SESSION_PATH, clearSession, loadSession, signIn, type SignInResult } from "../src/api/session";
import { HostCalls, type HostPorts } from "../src/plugins/hostCalls";
import { createSignIn } from "../src/state/signIn";
import { sit } from "../src/state/signInStrings";

const KEY = "ab12".repeat(16);

function fakePlace(hash: string, pathname = "/", search = ""): { place: HashPlace; replace: ReturnType<typeof vi.fn<(url: string) => void>> } {
  return { place: { pathname, search, hash }, replace: vi.fn<(url: string) => void>() };
}

afterEach(() => {
  clearSession();
  history.replaceState(null, "", "/");
});

describe("the key in the address", () => {
  it("is taken out and the address rewritten without it", () => {
    const { place, replace } = fakePlace(`#${HASH_KEY_NAME}=${KEY}`, "/w/papote", "?tab=1");
    expect(takeHashKey({ place, replace })).toBe(KEY);
    expect(replace).toHaveBeenCalledExactlyOnceWith("/w/papote?tab=1");
  });

  it("is lowercased and trimmed like a typed key", () => {
    const { place, replace } = fakePlace(`#key=${KEY.toUpperCase()}`);
    expect(takeHashKey({ place, replace })).toBe(KEY);
  });

  it("leaves the other parts of the fragment", () => {
    const { place, replace } = fakePlace(`#a=1&key=${KEY}&b=2`);
    expect(takeHashKey({ place, replace })).toBe(KEY);
    expect(replace).toHaveBeenCalledWith("/#a=1&b=2");
  });

  it("removes a key that is not hex and gives none", () => {
    const { place, replace } = fakePlace("#key=not-a-key");
    expect(takeHashKey({ place, replace })).toBeNull();
    expect(replace).toHaveBeenCalledWith("/");
  });

  it("is a part named exactly `key`, nothing else", () => {
    const { place, replace } = fakePlace(`#keys=${KEY}&akey=${KEY}`);
    expect(takeHashKey({ place, replace })).toBeNull();
    expect(replace).not.toHaveBeenCalled();
  });

  it("does nothing when the fragment is empty or holds no key", () => {
    for (const hash of ["", "#", "#section"]) {
      const { place, replace } = fakePlace(hash);
      expect(takeHashKey({ place, replace })).toBeNull();
      expect(replace).not.toHaveBeenCalled();
    }
  });

  it("is still returned when the address cannot be rewritten", () => {
    const { place } = fakePlace(`#key=${KEY}`);
    expect(takeHashKey({ place, replace: () => { throw new Error("no history"); } })).toBe(KEY);
  });

  it("is given once: the page's own address no longer holds it", () => {
    history.replaceState(null, "", `/w/papote?x=1#key=${KEY}`);
    expect(takeHashKey()).toBe(KEY);
    expect(location.hash).toBe("");
    expect(location.pathname + location.search).toBe("/w/papote?x=1");
    expect(location.href).not.toContain(KEY);
    expect(takeHashKey()).toBeNull();
  });
});

describe("the sign-in with that key", () => {
  const ok: SignInResult = { kind: "ok", session: { session: "s", expiresAt: 1 } };
  const screen = (result: SignInResult) => {
    const onDone = vi.fn();
    const signInWith = vi.fn<(key: string) => Promise<SignInResult>>(() => Promise.resolve(result));
    return { c: createSignIn({ signIn: signInWith, onDone, autoKey: KEY }), onDone, signInWith };
  };

  it("signs in once, at once, without the person typing, and drops the key", async () => {
    const { c, onDone, signInWith } = screen(ok);
    await vi.waitFor(() => { expect(onDone).toHaveBeenCalledOnce(); });
    expect(signInWith).toHaveBeenCalledExactlyOnceWith(KEY);
    expect(c.key()).toBe("");
    expect(c.error()).toBeNull();
  });

  it("says the key was refused and leaves the field empty, never sending it twice", async () => {
    const { c, onDone, signInWith } = screen({ kind: "wrong-key" });
    await vi.waitFor(() => { expect(c.error()).toBe(sit("error.wrong")); });
    await vi.waitFor(() => { expect(c.key()).toBe(""); });
    expect(onDone).not.toHaveBeenCalled();
    expect(signInWith).toHaveBeenCalledOnce();
  });

  it("asks for nothing when there is no key from the address", () => {
    const signInWith = vi.fn<(key: string) => Promise<SignInResult>>();
    const c = createSignIn({ signIn: signInWith, onDone: vi.fn() });
    expect(signInWith).not.toHaveBeenCalled();
    expect(c.key()).toBe("");
  });

  it("goes to the server only over https, and keeps the key nowhere", async () => {
    const fetch = vi.fn<(input: string, init?: RequestInit) => Promise<Response>>(() => Promise.resolve(new Response(JSON.stringify({ session: "c".repeat(64), expiresIn: 3600 }), { status: 200, headers: { "Content-Type": "application/json" } })));
    const written: string[] = [];
    const store = { getItem: () => null, removeItem: () => undefined, setItem: (_k: string, v: string) => { written.push(v); } };
    // A plain-http page on the network: refused before any request (the existing rule still holds).
    expect(await signIn(KEY, { fetch, store, place: { protocol: "http:", hostname: "192.168.1.20" } })).toEqual({ kind: "not-https" });
    expect(fetch).not.toHaveBeenCalled();
    const result = await signIn(KEY, { fetch, store, place: { protocol: "https:", hostname: "192.168.1.20" } });
    expect(result.kind).toBe("ok");
    expect(fetch).toHaveBeenCalledOnce();
    expect(fetch.mock.calls[0]?.[0]).toBe(SESSION_PATH);
    expect(loadSession()).not.toBeNull();
    const dump = (s: Storage): string => Array.from({ length: s.length }, (_, i) => s.key(i) ?? "").map((k) => `${k}=${s.getItem(k) ?? ""}`).join("\n");
    const kept = [...written, dump(sessionStorage), dump(localStorage), document.cookie, location.href];
    expect(kept.some((text) => text.includes(KEY))).toBe(false);
  });
});

describe("the pairing host calls", () => {
  const ports = (phone: HostPorts["phone"]): HostPorts => ({ watch: vi.fn(), unwatch: vi.fn(), reveal: vi.fn(), ...(phone === undefined ? {} : { phone }) });

  it("reach the server's phone methods, with the workspace and the plugin", async () => {
    const phone = vi.fn<NonNullable<HostPorts["phone"]>>((method) => Promise.resolve({ method }));
    const calls = new HostCalls(ports(phone), "ws", "pairer");
    expect(HostCalls.handles("papote:phone.pairing")).toBe(true);
    await expect(calls.call("papote:phone.pairing", {})).resolves.toEqual({ method: "phone.pairing" });
    await expect(calls.call("papote:phone.enable", {})).resolves.toEqual({ method: "phone.enable" });
    await expect(calls.call("papote:phone.disable", {})).resolves.toEqual({ method: "phone.disable" });
    expect(phone.mock.calls.map((c) => c[0])).toEqual(["phone.pairing", "phone.enable", "phone.disable"]);
    for (const call of phone.mock.calls) expect(call[1]).toEqual({ workspace: "ws", plugin: "pairer" });
  });

  it("take no params from the view: the shell names the workspace and the plugin itself", async () => {
    const phone = vi.fn<NonNullable<HostPorts["phone"]>>(() => Promise.resolve({}));
    await new HostCalls(ports(phone), "ws", "pairer").call("papote:phone.pairing", { workspace: "other", plugin: "other" });
    expect(phone).toHaveBeenCalledExactlyOnceWith("phone.pairing", { workspace: "ws", plugin: "pairer" });
  });

  it("are refused where the shell gave no port", async () => {
    await expect(new HostCalls(ports(undefined), "ws", "pairer").call("papote:phone.pairing", {})).rejects.toThrow(/not available here/);
  });

  it("pass the server's refusal back to the view", async () => {
    const calls = new HostCalls(ports(() => Promise.reject(new Error("the plugin has no `pairing` grant"))), "ws", "evil");
    for (const method of ["pairing", "enable", "disable"]) {
      await expect(calls.call(`papote:phone.${method}`, {})).rejects.toThrow("the plugin has no `pairing` grant");
    }
  });
});
