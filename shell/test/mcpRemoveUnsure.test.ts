// @vitest-environment jsdom
// Remove… of an MCP link that ends with an error although the link is gone (the secrets' removal
// saved but maybe not synced: code -32603, "the change was saved, but it may not survive a power
// cut: …"). The dialog lives in the removed link's row, so the warning goes to a toast, whichever
// of the new list and the answer comes first; a removal refused with the link still listed is said
// in the dialog, as before, and raises no toast.

import type { McpLinkView } from "@bindings/McpLinkView";
import { For, createComponent, createSignal } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { MALFORMED } from "../src/api/incomingWire";
import { RpcFailure, codes } from "../src/api/rpc";

const calls = vi.hoisted(() => ({ removeLink: vi.fn<(link: string) => Promise<void>>() }));
vi.mock("../src/state/mcpLinks", async (importOriginal) => ({ ...(await importOriginal<object>()), ...calls }));

const { McpRemove } = await import("../src/ui/settings/mcp/McpRemove");
const { topics } = await import("../src/state/client");
const { toasts } = await import("../src/state/toasts");
const { currentAddress, navigate } = await import("../src/state/router");

const link = {
  id: "linear", name: "Linear", url: "https://mcp.linear.app/mcp", auth: "none", headerName: null, clientId: null, localAddress: null,
  callTimeoutSeconds: 60, secrets: { token: true, header: false, oauth: false }, tools: [], faults: [], on: [], status: { state: "connected" }, checkedAt: null, protocol: null,
} as unknown as McpLinkView;

/** The topic `mcpLinks` as the settings page holds it; `held` false: no view holds it (Settings left). */
const [links, setLinks] = createSignal<McpLinkView[]>([link]);
const [held, setHeld] = createSignal(true);
vi.spyOn(topics, "peek").mockImplementation((topic) => (topic === "mcpLinks" && held() ? { links: links() } : undefined));

const UNSURE = "the change was saved, but it may not survive a power cut: the folder could not be synced";
const unsure = () => new RpcFailure({ code: -32603, message: UNSURE });

beforeAll(() => {
  if (typeof HTMLDialogElement.prototype.showModal !== "function") {
    HTMLDialogElement.prototype.showModal = function showModal(this: HTMLDialogElement) { this.open = true; };
    HTMLDialogElement.prototype.close = function close(this: HTMLDialogElement) { this.open = false; };
  }
});

let dispose: (() => void) | undefined;
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
  for (const t of [...toasts.list]) toasts.dismiss(t.id);
  setLinks([link]);
  setHeld(true);
  calls.removeLink.mockReset();
});

/** Each listed link's Remove… dialog, open, as a row draws it: it goes with its link. */
function draw(): void {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(For, {
    get each() { return links(); },
    children: (l: McpLinkView) => createComponent(McpRemove, { open: true, link: l, onClose: () => undefined }),
  }), host);
}

/** The link's own page with its Remove… dialog open: the page shows the link while it is listed (McpDetail). */
function drawPage(onRemoved: () => void): void {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(For, {
    get each() { return links().filter((l) => l.id === link.id); },
    children: (l: McpLinkView) => createComponent(McpRemove, { open: true, link: l, onClose: () => undefined, onRemoved }),
  }), host);
}

/** Presses Remove Linear; answers how to end the call, and `settled`, met once the dialog has handled its end. */
function pressRemove(): ((error: unknown) => void) & { settled: () => Promise<void> } {
  let fail: (error: unknown) => void = () => undefined;
  let call: Promise<void> = Promise.resolve();
  calls.removeLink.mockImplementation(() => {
    call = new Promise<void>((_resolve, reject) => { fail = reject; });
    return call;
  });
  document.querySelector<HTMLButtonElement>("[data-action='mcp-remove-confirm']")?.click();
  expect(calls.removeLink).toHaveBeenCalledWith("linear");
  // The dialog awaited the call first, so its catch has run once this one's handler does.
  return Object.assign((error: unknown) => { fail(error); }, { settled: () => call.then(() => undefined, () => undefined) });
}

const toastTexts = () => toasts.list.flatMap((t) => (t.kind === "view" ? [`${t.view.tone}: ${t.view.text}`] : []));
const WARNING = `warning: Linear is removed: ${UNSURE}`;

describe("a removal saved but not sure to last", () => {
  it("says it in a toast when the new list comes before the answer", async () => {
    draw();
    const answer = pressRemove();
    setLinks([]);
    expect(document.querySelector("[data-dialog='mcp-remove']")).toBeNull();
    answer(unsure());
    await vi.waitFor(() => { expect(toastTexts()).toEqual([WARNING]); });
  });

  it("says it in a toast when the answer comes before the new list", async () => {
    draw();
    const answer = pressRemove();
    answer(unsure());
    await vi.waitFor(() => { expect(document.querySelector("[data-dialog='mcp-remove'] [role='alert']")?.textContent).toContain(UNSURE); });
    expect(toastTexts()).toEqual([]);
    setLinks([]);
    expect(document.querySelector("[data-dialog='mcp-remove']")).toBeNull();
    expect(toastTexts()).toEqual([WARNING]);
  });

  it("closes a dialog still shown once the link is gone, as after a removal", async () => {
    const onClose = vi.fn();
    const onRemoved = vi.fn();
    const host = document.createElement("div");
    document.body.append(host);
    dispose = render(() => createComponent(McpRemove, { open: true, link, onClose, onRemoved }), host);
    const answer = pressRemove();
    setLinks([]);
    answer(unsure());
    await vi.waitFor(() => { expect(toastTexts()).toEqual([WARNING]); });
    expect([onClose.mock.calls.length, onRemoved.mock.calls.length]).toEqual([1, 1]);
    expect(document.querySelector("[data-dialog='mcp-remove'] [role='alert']")).toBeNull();
  });
});

describe("a removal refused, the link still listed", () => {
  it("says it in the dialog, raises no toast, and none when the dialog goes", async () => {
    draw();
    const answer = pressRemove();
    answer(new RpcFailure({ code: -32603, message: "the secret store is busy" }));
    await vi.waitFor(() => { expect(document.querySelector("[data-dialog='mcp-remove'] [role='alert']")?.textContent).toContain("the secret store is busy"); });
    dispose?.();
    dispose = undefined;
    expect(toastTexts()).toEqual([]);
  });

  it("raises no toast when the link then goes, removed in another window", async () => {
    draw();
    const answer = pressRemove();
    answer(new RpcFailure({ code: codes.conflict, message: "the secret store is locked", data: { reason: "locked" } }));
    await vi.waitFor(() => { expect(document.querySelector("[data-dialog='mcp-remove'] [role='alert']")?.textContent).toContain("locked"); });
    setLinks([]);
    expect(document.querySelector("[data-dialog='mcp-remove']")).toBeNull();
    expect(toastTexts()).toEqual([]);
  });
});

describe("a removal that failed for another reason, the link gone meanwhile", () => {
  it.each([
    ["removed elsewhere first", new RpcFailure({ code: codes.notFound, message: "no MCP link linear", data: { reason: "unknown-mcp-link" } })],
    ["the connection lost", new RpcFailure({ code: codes.disconnected, message: "The connection to Papote was lost." })],
    ["an answer the shell could not read", new RpcFailure({ code: codes.internal, message: MALFORMED })],
  ])("raises no toast: %s", async (_case, failure) => {
    const onRemoved = vi.fn();
    drawPage(onRemoved);
    const answer = pressRemove();
    setLinks([]);
    answer(failure);
    await answer.settled();
    expect(toastTexts()).toEqual([]);
    expect(onRemoved).not.toHaveBeenCalled();
  });
});

describe("a removal saved but not sure to last, its view gone", () => {
  it("leaves the link's page as after a removal when the list comes first", async () => {
    const onRemoved = vi.fn();
    drawPage(onRemoved);
    const answer = pressRemove();
    setLinks([]);
    expect(document.querySelector("[data-dialog='mcp-remove']")).toBeNull();
    answer(unsure());
    await answer.settled();
    expect(toastTexts()).toEqual([WARNING]);
    expect(onRemoved).toHaveBeenCalledTimes(1);
  });

  it("keeps the words, without saying the link is removed, when the workspace is switched", async () => {
    const onRemoved = vi.fn();
    drawPage(onRemoved);
    const answer = pressRemove();
    const from = currentAddress();
    navigate("/w/other/settings", { exact: true });
    dispose?.();
    dispose = undefined;
    setHeld(false);
    answer(unsure());
    await answer.settled();
    expect(toastTexts()).toEqual([`warning: Removing Linear: ${UNSURE}`]);
    expect(onRemoved).not.toHaveBeenCalled();
    navigate(from, { exact: true });
  });
});
