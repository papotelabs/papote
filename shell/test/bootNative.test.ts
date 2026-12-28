// api/bootNative.ts: `nativeResponseJson` reads a real `Response` with the `json` taken at boot and
// with nothing else, whatever the page patched since and however the read ends; only an object that
// is no `Response` (a test's fake) answers its own `json`. session.pageScript.test.ts has the
// sign-in as a whole.

import { afterEach, describe, expect, it, vi } from "vitest";
import { nativeResponseJson } from "../src/api/bootNative";

afterEach(() => {
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
  vi.resetModules();
});

/** Page code after boot: the prototype's `json` answers what it likes, and says whether it was reached. */
function patchedJson() {
  return vi.spyOn(Response.prototype, "json").mockImplementation(() => Promise.resolve({ session: "the page's" }));
}

/** What the promise rejected with; null when it resolved. */
async function rejection(promise: Promise<unknown>): Promise<unknown> {
  try {
    await promise;
    return null;
  } catch (error) {
    return error;
  }
}

describe("nativeResponseJson on a real Response", () => {
  it("reads the body with the json taken at boot, not the prototype's or the object's own of now", async () => {
    const page = patchedJson();
    const response = new Response('{"session":"s","expiresIn":60}', { status: 200 });
    const own = vi.fn(() => Promise.resolve({ session: "the page's own" }));
    Object.defineProperty(response, "json", { value: own });
    expect(await nativeResponseJson(response)).toEqual({ session: "s", expiresIn: 60 });
    expect(page).not.toHaveBeenCalled();
    expect(own).not.toHaveBeenCalled();
  });

  it("rejects for a body that is not JSON, and does not turn to the page's json", async () => {
    const page = patchedJson();
    expect(await rejection(nativeResponseJson(new Response("<html>", { status: 200 })))).toBeInstanceOf(SyntaxError);
    expect(page).not.toHaveBeenCalled();
  });

  it("rejects with the read's own TypeError for a body already read, and does not turn to the page's json", async () => {
    const response = new Response("{}", { status: 200 });
    await response.text();
    const page = patchedJson();
    expect(await rejection(nativeResponseJson(response))).toBeInstanceOf(TypeError);
    expect(page).not.toHaveBeenCalled();
  });
});

describe("nativeResponseJson on an object that is no Response", () => {
  it("answers the object's own json, and passes its rejection on", async () => {
    const fake = { status: 200, json: () => Promise.resolve({ from: "fake" }) } as unknown as Response;
    expect(await nativeResponseJson(fake)).toEqual({ from: "fake" });
    const failure = new TypeError("body stream failed");
    const broken = { status: 200, json: () => Promise.reject(failure) } as unknown as Response;
    expect(await rejection(nativeResponseJson(broken))).toBe(failure);
  });

  it("answers the object's own json where there was no Response at boot", async () => {
    vi.resetModules();
    vi.stubGlobal("Response", undefined);
    const fresh = await import("../src/api/bootNative");
    const fake = { json: () => Promise.resolve("own") } as unknown as Response;
    expect(await fresh.nativeResponseJson(fake)).toBe("own");
  });

  it("keeps to the json taken at boot where nothing can tell a Response from another object", async () => {
    // A `Response` with no `bodyUsed` getter: no check is possible, so nothing is handed to an object's own `json`.
    class Bare {
      json(): Promise<unknown> { return Promise.resolve("boot"); }
    }
    vi.resetModules();
    vi.stubGlobal("Response", Bare);
    const fresh = await import("../src/api/bootNative");
    const own = vi.fn(() => Promise.resolve("own"));
    expect(await fresh.nativeResponseJson({ json: own } as unknown as Response)).toBe("boot");
    expect(own).not.toHaveBeenCalled();
  });
});
