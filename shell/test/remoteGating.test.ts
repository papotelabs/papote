// Actions that would mix the person's machine with the server's (state/remoteServer.ts): with a
// remote server a loopback link a server process printed is not opened here, `papote:reveal` is
// refused, and the install picker no longer uses the native dialog; nothing throws without the app.

import { afterEach, describe, expect, it, vi, type Mock } from "vitest";
import { getLaunch, takeLaunchSeam } from "../src/api/launch";
import { openLogUrl } from "../src/log/open";
import { HostCalls, type HostPorts } from "../src/plugins/hostCalls";
import { openBuildLog } from "../src/state/devLoopStart";
import { serverIsRemote } from "../src/state/remoteServer";

const TOKEN = ["01234567", "89abcdef"].join("").repeat(2);

/** The app's hook answers `url`; getLaunch has then recorded the server's host. */
async function launchedOn(url: string) {
  vi.stubGlobal("window", { __PAPOTE_LAUNCH__: () => Promise.resolve({ url, token: TOKEN }) });
  takeLaunchSeam();
  await getLaunch();
}

afterEach(() => {
  vi.unstubAllGlobals();
});

describe("serverIsRemote", () => {
  it("is false for a sidecar or any loopback address, true for another host", async () => {
    await launchedOn("ws://127.0.0.1:7420");
    expect(serverIsRemote()).toBe(false);
    await launchedOn("wss://papote.example.com");
    expect(serverIsRemote()).toBe(true);
    await launchedOn("wss://localhost:8443");
    expect(serverIsRemote()).toBe(false);
    await launchedOn("wss://10.1.2.3:8443");
    expect(serverIsRemote()).toBe(true);
  });
});

describe("a log's loopback link", () => {
  it("is refused with a remote server (it would reach this computer's own port), https stays", async () => {
    await launchedOn("wss://papote.example.com");
    expect(await openLogUrl("http://localhost:5173/")).toBe("refused");
    expect(await openLogUrl("http://127.0.0.1:3000/x")).toBe("refused");
    const open = vi.fn();
    vi.stubGlobal("open", open);
    vi.stubGlobal("window", { open });
    expect(await openLogUrl("https://example.com/docs")).toBe("browser");
    expect(open).toHaveBeenCalledOnce();
  });

  it("opens a loopback link with a local server", async () => {
    await launchedOn("ws://127.0.0.1:7420");
    const open = vi.fn();
    vi.stubGlobal("window", { open });
    expect(await openLogUrl("http://localhost:5173/")).toBe("browser");
    expect(open).toHaveBeenCalledOnce();
  });
});

describe("papote:reveal", () => {
  const ports = (reveal: Mock<HostPorts["reveal"]>, remote?: () => boolean): HostPorts => ({
    watch: () => Promise.resolve({}),
    unwatch: () => Promise.resolve({}),
    reveal,
    ...(remote ? { remote } : {}),
  });
  const revealer = () => vi.fn<HostPorts["reveal"]>(() => Promise.resolve({ opened: "/x" }));

  it("is refused when the server is remote, and not sent", async () => {
    const reveal = revealer();
    await expect(new HostCalls(ports(reveal, () => true), "ws", "files").call("papote:reveal", { path: "/srv/x" })).rejects.toThrow(/another machine/);
    expect(reveal).not.toHaveBeenCalled();
  });

  it("goes to the server when it is local, or nothing says otherwise", async () => {
    for (const remote of [() => false, undefined]) {
      const reveal = revealer();
      await expect(new HostCalls(ports(reveal, remote), "ws", "files").call("papote:reveal", { path: "/srv/x" })).resolves.toEqual({ opened: "/x" });
      expect(reveal).toHaveBeenCalledOnce();
    }
  });
});

describe("without the desktop app", () => {
  it("opens no build log and throws nothing", async () => {
    await expect(openBuildLog()).resolves.toBeUndefined();
  });
});
