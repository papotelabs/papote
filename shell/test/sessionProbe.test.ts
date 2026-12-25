// The probe the connection makes before it signs the person out (api/sessionProbe.ts).

import { afterEach, describe, expect, it, vi } from "vitest";
import { probeSession } from "../src/api/sessionProbe";

const LAUNCH = { url: "wss://papote.example.com", token: "ab".repeat(32) };

afterEach(() => {
  vi.unstubAllGlobals();
});

describe("probeSession", () => {
  it.each([[200, "valid"], [401, "refused"], [429, "unknown"], [502, "unknown"]] as const)("reads status %i as %s", async (status, verdict) => {
    const send = vi.fn<(input: string, init?: RequestInit) => Promise<Response>>(() => Promise.resolve(new Response(null, { status })));
    expect(await probeSession(LAUNCH, send)).toBe(verdict);
    const [path, init] = send.mock.calls[0] ?? [];
    expect(path).toBe("/papote/session");
    expect(init).toMatchObject({ method: "GET", credentials: "omit", cache: "no-store", redirect: "error", headers: { Authorization: `Bearer ${LAUNCH.token}` } });
  });

  it("reads a network error as unknown", async () => {
    expect(await probeSession(LAUNCH, () => Promise.reject(new TypeError("offline")))).toBe("unknown");
  });

  it("sends with the fetch taken at boot, never the global one a page script patched later", async () => {
    const patched = vi.fn(() => Promise.resolve(new Response(null, { status: 200 })));
    vi.stubGlobal("fetch", patched);
    // The boot fetch is the real one: a relative address cannot be fetched in this environment, which reads as unknown.
    expect(await probeSession(LAUNCH)).toBe("unknown");
    expect(patched).not.toHaveBeenCalled();
  });
});
