// @vitest-environment jsdom
// The desktop app at a remote backend that refuses its key: the banner says so in the connection's
// own words and offers the Remote backend setting in a dialog (Settings needs the backend that is
// out of reach). Other failures keep their wording.

import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import type { ConnectionStatus } from "../src/api/connection";
import { cnt } from "../src/api/connectionStrings";

const current = vi.hoisted((): { status: ConnectionStatus; setRetryAt: (at: number) => void } => ({ status: { kind: "connecting" }, setRetryAt: () => undefined }));
// The real client (its connection is never started here), with the status the test sets and a
// "Retry now" time the test moves.
vi.mock("../src/state/client", async (importOriginal) => {
  const real = await importOriginal<typeof import("../src/state/client")>();
  const { createSignal } = await import("solid-js");
  const [retryAt, setRetryAt] = createSignal(0);
  current.setRetryAt = setRetryAt;
  Object.defineProperty(real.connection, "status", { value: () => current.status });
  Object.defineProperty(real.connection, "retryAt", { value: retryAt });
  return real;
});
const invoke = vi.hoisted(() => vi.fn(() => Promise.resolve({ address: "https://h.example", keySet: true, active: "saved", activeAddress: "https://h.example", problem: null, restartRequired: false, enabled: true })));
vi.mock("../src/state/tauriBridge", () => ({ tauriBridge: () => Promise.resolve({ invoke }) }));

import { connection } from "../src/state/client";
import { rbt } from "../src/state/remoteBackendStrings";
import { ConnectionBanner } from "../src/ui/frame/ConnectionBanner";
import { connectionBanner } from "../src/ui/frame/connectionText";

beforeAll(() => {
  HTMLDialogElement.prototype.showModal = function showModal(this: HTMLDialogElement) { this.open = true; };
  HTMLDialogElement.prototype.close = function close(this: HTMLDialogElement) { this.open = false; this.dispatchEvent(new Event("close")); };
});

let dispose: (() => void) | undefined;
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.replaceChildren();
  vi.unstubAllGlobals();
});

const refused: ConnectionStatus = { kind: "reconnecting", attempt: 4, reason: cnt("key.wrong"), fix: "remote-backend" };

describe("connectionBanner", () => {
  it("gives a refused key's reason as it is, with the setting that may mend it and Retry now", () => {
    expect(connectionBanner(refused)).toEqual({ kind: "reconnecting", text: cnt("key.wrong"), role: "alert", bad: true, fix: "remote-backend", retry: true });
    expect(cnt("key.wrong")).toContain("refused the access key");
  });

  it("counts down a blocked address's wait, with Retry now and no setting", () => {
    const status: ConnectionStatus = { kind: "reconnecting", attempt: 1, reason: cnt("key.tooMany"), until: 100_000 };
    expect(connectionBanner(status, 70_000)).toEqual({ kind: "reconnecting", text: cnt("wait.tooMany", { seconds: 30 }), role: "status", bad: false, retry: true });
    expect(connectionBanner(status, 70_000)?.text).toContain("30 s");
    expect(connectionBanner(status, 100_001)?.text).toContain("0 s");
  });

  it("keeps 'cannot be reached' and no setting for other failures", () => {
    const banner = connectionBanner({ kind: "failed", reason: "The backend refused the session." });
    expect(banner?.text).toBe("Papote's backend cannot be reached. The backend refused the session.");
    expect(banner?.fix).toBeUndefined();
    expect(banner?.retry).toBeUndefined();
  });
});

describe("the banner on screen", () => {
  function mount(): HTMLElement {
    const host = document.createElement("div");
    document.body.append(host);
    dispose = render(() => createComponent(ConnectionBanner, {}), host);
    return host;
  }

  it("opens the Remote backend setting from a refused key", async () => {
    vi.stubGlobal("isTauri", true);
    current.status = refused;
    const host = mount();
    expect(host.querySelector("[data-connection=reconnecting]")?.textContent).toContain(cnt("key.wrong"));
    const retry = host.querySelector<HTMLButtonElement>("[data-action=retry-connection]");
    expect(retry?.textContent).toBe("Retry now");
    const spy = vi.spyOn(connection, "retryNow").mockImplementation(() => undefined);
    retry?.click();
    expect(spy).toHaveBeenCalledOnce();
    const button = host.querySelector<HTMLButtonElement>("[data-action=open-remote-backend]");
    expect(button?.textContent).toBe(cnt("key.change"));
    button?.click();
    await vi.waitFor(() => { expect(host.querySelector<HTMLDialogElement>("dialog[data-dialog=remote-backend]")?.open).toBe(true); });
    await vi.waitFor(() => { expect(host.querySelector("[data-settings-section=remote-backend] [data-part=remote-now]")?.textContent).toBe(rbt("now.remote", { address: "https://h.example" })); });
  });

  it("keeps Retry now off while a wait runs, counts it down, and turns it on when it ends", () => {
    vi.useFakeTimers();
    try {
      const until = Date.now() + 3000;
      current.status = { kind: "reconnecting", attempt: 1, reason: cnt("key.tooMany"), until };
      current.setRetryAt(until);
      const host = mount();
      const retry = host.querySelector<HTMLButtonElement>("[data-action=retry-connection]");
      expect(retry?.disabled).toBe(true);
      expect(host.querySelector("[data-connection=reconnecting]")?.textContent).toContain(cnt("wait.tooMany", { seconds: 3 }));
      expect(host.querySelector("[data-action=open-remote-backend]")).toBeNull();
      vi.advanceTimersByTime(1000);
      expect(host.querySelector("[data-connection=reconnecting]")?.textContent).toContain(cnt("wait.tooMany", { seconds: 2 }));
      expect(retry?.disabled).toBe(true);
      vi.advanceTimersByTime(2000);
      expect(retry?.disabled).toBe(false);
    } finally {
      current.setRetryAt(0);
      vi.useRealTimers();
    }
  });

  it("offers no button for another failure", () => {
    current.status = { kind: "failed", reason: "x" };
    const host = mount();
    expect(host.querySelector("[data-connection=failed]")).not.toBeNull();
    expect(host.querySelector("[data-action=open-remote-backend]")).toBeNull();
    expect(host.querySelector("[data-action=retry-connection]")).toBeNull();
    expect(host.querySelector("dialog")).toBeNull();
  });
});
