// @vitest-environment jsdom
// The key over clear text, and the key through String and RegExp methods. A page that is not https
// (and not this machine) gets no form and no request (api/session.ts `signIn` is the second wall);
// the key is cleaned and checked without `trim`, `toLowerCase` or a RegExp (api/hexText.ts), which
// page code may have replaced (the same results as the methods give, so nothing changes for a person).

import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, describe, expect, it, vi } from "vitest";
import { isHexToken, trimmedLower } from "../src/api/hexText";
import { lnt } from "../src/api/launchStrings";
import { browserLaunch, pageMaySignIn, LaunchUnavailable } from "../src/api/launch";
import { signIn } from "../src/api/session";
import { signInError } from "../src/state/signIn";
import { SignInRefused } from "../src/ui/SignIn";

const KEY = "ab".repeat(32);
const SESSION = "cd".repeat(32);
const ok = () => Promise.resolve(new Response(JSON.stringify({ session: SESSION, expiresIn: 60 }), { status: 200 }));

afterEach(() => {
  document.body.replaceChildren();
});

describe("which pages may take the key", () => {
  it("is https, or http on this machine, and nothing else", () => {
    expect(pageMaySignIn({ protocol: "https:", hostname: "papote.example.com" })).toBe(true);
    for (const hostname of ["localhost", "127.0.0.1", "127.1.2.3", "[::1]"]) expect(pageMaySignIn({ protocol: "http:", hostname }), hostname).toBe(true);
    for (const hostname of ["papote.example.com", "10.0.0.5", "127.0.0.1.evil.com", "app.localhost", "0.0.0.0"]) expect(pageMaySignIn({ protocol: "http:", hostname }), hostname).toBe(false);
    for (const protocol of ["file:", "ftp:", "tauri:", ""]) expect(pageMaySignIn({ protocol, hostname: "localhost" }), protocol).toBe(false);
  });

  it("makes the launch of a page the same way: wss for https, ws on this machine, a refusal otherwise", () => {
    expect(browserLaunch(SESSION, { protocol: "https:", host: "papote.example.com", hostname: "papote.example.com" }).url).toBe("wss://papote.example.com");
    expect(browserLaunch(SESSION, { protocol: "http:", host: "localhost:7420", hostname: "localhost" }).url).toBe("ws://localhost:7420");
    expect(() => browserLaunch(SESSION, { protocol: "http:", host: "papote.example.com", hostname: "papote.example.com" })).toThrow(LaunchUnavailable);
  });
});

describe("signIn on a page that is not https", () => {
  it("sends no request and keeps nothing, whatever the key", async () => {
    const f = vi.fn(ok);
    for (const hostname of ["papote.example.com", "10.0.0.5", "127.0.0.1.evil.com"]) {
      expect(await signIn(KEY, { fetch: f, place: { protocol: "http:", hostname } }), hostname).toEqual({ kind: "not-https" });
    }
    expect(await signIn(KEY, { fetch: f, place: { protocol: "file:", hostname: "" } })).toEqual({ kind: "not-https" });
    expect(f).not.toHaveBeenCalled();
  });

  it("refuses before it looks at the key: a bad key on such a page is not-https, not wrong-key", async () => {
    const f = vi.fn(ok);
    expect(await signIn("nope", { fetch: f, place: { protocol: "http:", hostname: "papote.example.com" } })).toEqual({ kind: "not-https" });
    expect(f).not.toHaveBeenCalled();
  });

  it("signs in over https and on this machine over http", async () => {
    for (const place of [{ protocol: "https:", hostname: "papote.example.com" }, { protocol: "http:", hostname: "localhost" }]) {
      const f = vi.fn(ok);
      expect((await signIn(KEY, { fetch: f, place, store: null })).kind).toBe("ok");
      expect(f).toHaveBeenCalledOnce();
    }
  });

  it("says the same words as the launch's refusal", () => {
    expect(signInError({ kind: "not-https" })).toBe(lnt("browser.notHttps"));
  });

  it("is drawn as a refusal with no field and no form", () => {
    const host = document.createElement("div");
    document.body.append(host);
    const dispose = render(() => createComponent(SignInRefused, {}), host);
    expect(host.querySelector("input, form, button")).toBeNull();
    expect(host.querySelector("[data-sign-in-refused]")).not.toBeNull();
    expect(host.querySelector("[role=alert]")?.textContent).toBe(lnt("browser.notHttps"));
    dispose();
  });
});

describe("the key cleaned and checked without String or RegExp methods", () => {
  it("trims and lowercases as trim().toLowerCase() does for what a key can be", () => {
    for (const text of ["", " ", "  AB12  ", `\n\t${KEY.toUpperCase()}\r\n`, "\u00a0abc\u2003", "\ufeffABCDEF\u3000", "a b", "Z".repeat(64), "x".repeat(5000)]) {
      expect(trimmedLower(text), JSON.stringify(text.slice(0, 20))).toBe(text.trim().toLowerCase());
    }
    // A letter that is not ASCII is never part of a key: it stays out of the hex check either way.
    expect(isHexToken(trimmedLower(`${"a".repeat(31)}\u0130`))).toBe(false);
  });

  it("accepts 32 to 128 lowercase hex characters, and nothing else", () => {
    expect(isHexToken("a".repeat(31))).toBe(false);
    expect(isHexToken("a".repeat(32))).toBe(true);
    expect(isHexToken("0123456789abcdef".repeat(8))).toBe(true);
    expect(isHexToken("a".repeat(129))).toBe(false);
    expect(isHexToken(`${"a".repeat(31)}A`)).toBe(false);
    expect(isHexToken(`${"a".repeat(31)}g`)).toBe(false);
    expect(isHexToken(`${"a".repeat(31)}\n`)).toBe(false);
    expect(isHexToken(`${"a".repeat(31)} `)).toBe(false);
    expect(isHexToken("")).toBe(false);
  });
});
