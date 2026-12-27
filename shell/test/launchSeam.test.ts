// The app's launch seam (api/launch.ts): a function with three members that change the remote
// backend, all taken off `window` once and never read from it again; and what its launch rejects with.

import { afterEach, describe, expect, it, vi } from "vitest";
import { getLaunch, seamRemoteClear, seamRemoteRestart, seamRemoteSet, takeLaunchSeam, type LaunchSeam } from "../src/api/launch";
import { LaunchRefused } from "../src/api/launchError";
import { lnt } from "../src/api/launchStrings";

const TOKEN = ["01234567", "89abcdef"].join("").repeat(2);
const ANSWER = { url: "wss://papote.example.com", token: TOKEN, remote: true };

// eslint-disable-next-line @typescript-eslint/prefer-promise-reject-errors
const rejectWith = (reason: unknown): Promise<never> => Promise.reject(reason);

afterEach(() => {
  vi.unstubAllGlobals();
});

/** A seam as the app makes it: the launch function with its members. */
function seamWith(members: Pick<LaunchSeam, "remoteBackendSet" | "remoteBackendClear" | "remoteBackendRestart">, launch: LaunchSeam = vi.fn(() => Promise.resolve(ANSWER))): LaunchSeam {
  return Object.assign(launch, members);
}

function take(seam: unknown): { window: { __PAPOTE_LAUNCH__?: unknown } } {
  const fake: { __PAPOTE_LAUNCH__?: unknown } = { __PAPOTE_LAUNCH__: seam };
  vi.stubGlobal("window", fake);
  takeLaunchSeam();
  return { window: fake };
}

describe("the three members", () => {
  it("are kept at boot and called with their arguments, the access key only as an argument", async () => {
    const set = vi.fn(() => Promise.resolve("set"));
    const clear = vi.fn(() => Promise.resolve("clear"));
    const restart = vi.fn(() => Promise.resolve("restart"));
    const { window } = take(seamWith({ remoteBackendSet: set, remoteBackendClear: clear, remoteBackendRestart: restart }));
    expect("__PAPOTE_LAUNCH__" in window).toBe(false);
    await expect(seamRemoteSet("https://h.example", "k")).resolves.toBe("set");
    expect(set).toHaveBeenLastCalledWith("https://h.example", "k");
    await seamRemoteSet("https://h.example");
    expect(set).toHaveBeenLastCalledWith("https://h.example", null);
    await expect(seamRemoteClear()).resolves.toBe("clear");
    await expect(seamRemoteRestart()).resolves.toBe("restart");
  });

  it("are never read from window again: page code that puts others there changes nothing", async () => {
    const set = vi.fn(() => Promise.resolve("real"));
    const { window } = take(seamWith({ remoteBackendSet: set, remoteBackendClear: vi.fn(), remoteBackendRestart: vi.fn() }));
    const fake = vi.fn(() => Promise.resolve("fake"));
    window.__PAPOTE_LAUNCH__ = seamWith({ remoteBackendSet: fake, remoteBackendClear: fake, remoteBackendRestart: fake });
    await expect(seamRemoteSet("https://h.example")).resolves.toBe("real");
    expect(fake).not.toHaveBeenCalled();
  });

  it("answer an older app's missing members with a string, not a throw", async () => {
    take(vi.fn(() => Promise.resolve(ANSWER)));
    const refusals: unknown[] = [];
    for (const call of [() => seamRemoteSet("https://h.example", "k"), () => seamRemoteClear(), () => seamRemoteRestart()]) {
      try {
        await call();
      } catch (error: unknown) {
        refusals.push(error);
      }
    }
    expect(refusals).toEqual([lnt("app.noSeam"), lnt("app.noSeam"), lnt("app.noSeam")]);
  });

  it("ignore a member that is not a function", async () => {
    take(seamWith({ remoteBackendSet: "no" as never, remoteBackendClear: undefined, remoteBackendRestart: undefined }));
    await expect(seamRemoteSet("https://h.example")).rejects.toBe(lnt("app.noSeam"));
  });
});

describe("getLaunch through the seam", () => {
  it("asks plainly, and with retry only when told", async () => {
    const launch = vi.fn(() => Promise.resolve(ANSWER));
    take(seamWith({}, launch));
    await getLaunch();
    expect(launch).toHaveBeenLastCalledWith();
    await getLaunch(true);
    expect(launch).toHaveBeenLastCalledWith(true);
  });

  it("turns a refusal object into LaunchRefused, and leaves any other rejection as it is", async () => {
    const answers: unknown[] = [{ kind: "too-many", message: "Wait.", retryAfterS: 9 }, "The backend is restarting.", { kind: "weird", message: "x" }];
    take(seamWith({}, () => rejectWith(answers.shift())));
    const first: unknown = await getLaunch().catch((e: unknown) => e);
    expect(first).toBeInstanceOf(LaunchRefused);
    expect(first).toMatchObject({ kind: "too-many", message: "Wait.", retryAfterS: 9 });
    await expect(getLaunch()).rejects.toBe("The backend is restarting.");
    await expect(getLaunch()).rejects.toEqual({ kind: "weird", message: "x" });
  });

  it("keeps remote: true in the answer", async () => {
    take(seamWith({}));
    await expect(getLaunch()).resolves.toEqual(ANSWER);
  });
});
