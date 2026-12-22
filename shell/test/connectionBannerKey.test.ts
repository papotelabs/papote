// @vitest-environment jsdom
// The desktop app at a remote backend that refuses its key: the banner says so in the connection's
// own words and offers the Remote backend setting in a dialog (Settings needs the backend that is
// out of reach). Other failures keep their wording.

import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import type { ConnectionStatus } from "../src/api/connection";
import { cnt } from "../src/api/connectionStrings";

const current = vi.hoisted((): { status: ConnectionStatus } => ({ status: { kind: "connecting" } }));
// The real client (its connection is never started here), with the status the test sets.
vi.mock("../src/state/client", async (importOriginal) => {
  const real = await importOriginal<typeof import("../src/state/client")>();
  Object.defineProperty(real.connection, "status", { value: () => current.status });
  return real;
});
const invoke = vi.hoisted(() => vi.fn(() => Promise.resolve({ address: "https://h.example", keySet: true, active: "saved", activeAddress: "https://h.example", problem: null, restartRequired: false })));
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

const refused: ConnectionStatus = { kind: "reconnecting", attempt: 4, reason: cnt("key.refused"), fix: "remote-backend" };

describe("connectionBanner", () => {
  it("gives a refusing remote backend's reason as it is, with the setting that may mend it", () => {
    expect(connectionBanner(refused)).toEqual({ kind: "reconnecting", text: cnt("key.refused"), role: "alert", bad: true, fix: "remote-backend" });
    expect(cnt("key.refused")).toBe("The remote backend did not accept the connection: it may be down, or the access key was refused");
  });

  it("keeps 'cannot be reached' and no setting for other failures", () => {
    const banner = connectionBanner({ kind: "failed", reason: "The backend refused the session." });
    expect(banner?.text).toBe("Papote's backend cannot be reached. The backend refused the session.");
    expect(banner?.fix).toBeUndefined();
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
    expect(host.querySelector("[data-connection=reconnecting]")?.textContent).toContain(cnt("key.refused"));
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

  it("offers no button for another failure", () => {
    current.status = { kind: "failed", reason: "x" };
    const host = mount();
    expect(host.querySelector("[data-connection=failed]")).not.toBeNull();
    expect(host.querySelector("[data-action=open-remote-backend]")).toBeNull();
    expect(host.querySelector("[data-action=retry-connection]")).toBeNull();
    expect(host.querySelector("dialog")).toBeNull();
  });
});
