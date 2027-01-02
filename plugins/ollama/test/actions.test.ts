// The tab's actions against a stand-in shell and backend: Load and Unload, the row's menu
// (Update, Delete… and nothing that does nothing), the Delete confirmation, the download told by
// the backend's events with Cancel, and failures told as toasts.

import { describe, expect, it, vi } from "vitest";
import type { FakeShell, Node } from "./fakeShell.ts";
import { RUNNING, UP, acts, backend, errors, failing, nbsp, start } from "./fixtures.ts";
import "./loadViews.ts";

let shell: FakeShell;
const text = () => nbsp(shell.text());
const button = (label: string): Node => shell.find("ui-button", (b) => b.props.label === label);
const running = { model: "qwen3:8b", update: false, state: "running", completed: 2_297_000_000, total: 5_616_000_000, rate: 39_845_888, remainingMs: 61_000, reason: null };

async function openMenu(name: string): Promise<Node> {
  shell.event(shell.find("ui-icon-button", (b) => b.props.label === `More actions for ${name}`), "press");
  await shell.settle();
  return shell.one("ui-menu");
}

describe("a model's actions", () => {
  it("loads a model on disk and unloads a loaded one, reading again after", async () => {
    shell = await start("ollama", backend(UP, { "model.load": () => ({ state: "loaded" }), "model.unload": () => ({ state: "unloaded" }) }));
    shell.event(button("Load nomic-embed-text:latest"), "press");
    await shell.settle();
    shell.event(button("Unload llama3.2:latest"), "press");
    await shell.settle();
    expect(acts(shell)).toEqual([
      { handler: "model.load", args: { name: "nomic-embed-text:latest" } },
      { handler: "model.unload", args: { name: "llama3.2:latest" } },
    ]);
    expect(shell.calls.filter((c) => c.handler === "state.read")).toHaveLength(3);
  });

  it("holds Load while a load runs, and draws a model being loaded as Loading", async () => {
    shell = await start("ollama", backend({ ...UP, loading: ["nomic-embed-text:latest"] }));
    expect(text()).toContain("nomic-embed-text:latest 137M · F16 Loading Loading");
    expect(button("Load nomic-embed-text:latest").props.disabled).toBe(true);
  });

  it("tells a failed action in a toast, with the model's name and the reason", async () => {
    shell = await start("ollama", backend(UP, { "model.load": failing("Ollama has no model nomic-embed-text:latest on this computer.") }));
    shell.event(button("Load nomic-embed-text:latest"), "press");
    await shell.settle();
    expect(errors(shell)).toBe("Could not load nomic-embed-text:latest: Ollama has no model nomic-embed-text:latest on this computer.");
  });

  it("offers Update and Delete… in the row's menu, nothing else", async () => {
    shell = await start("ollama", backend(UP));
    const menu = await openMenu("nomic-embed-text:latest");
    expect(menu.props).toMatchObject({ open: true, label: "Actions of nomic-embed-text:latest" });
    expect(shell.all("ui-menu-item").map((i) => i.props.label)).toEqual(["Update (download again)", "Delete…"]);
    expect(text()).not.toMatch(/New conversation|Details/);
    shell.event(menu, "close", { reason: "escape" });
    await shell.settle();
    expect(shell.all("ui-menu")).toEqual([]);
  });

  it("updates a model by downloading it again, the download shown at once", async () => {
    const update = { ...running, model: "nomic-embed-text:latest", update: true };
    let download: unknown = null;
    shell = await start("ollama", { "state.read": () => ({ ...UP, download }), "download.start": () => { download = update; return update; } });
    await openMenu("nomic-embed-text:latest");
    shell.event(shell.find("ui-menu-item", (i) => i.props.label === "Update (download again)"), "select");
    await shell.settle();
    expect(acts(shell)).toEqual([{ handler: "download.start", args: { name: "nomic-embed-text:latest", update: true } }]);
    expect(text()).toContain("Updating nomic-embed-text:latest");
    expect(shell.sent("toast").map((t) => t.text)).toContain("Updating nomic-embed-text:latest");
  });

  it("asks before it deletes, saying the space freed is at most the model's size", async () => {
    shell = await start("ollama", backend(UP, { "model.delete": () => ({ removing: "nomic-embed-text:latest" }) }));
    await openMenu("nomic-embed-text:latest");
    shell.event(shell.find("ui-menu-item", (i) => i.props.label === "Delete…"), "select");
    // The menu's own close comes after its item: it leaves the confirmation open.
    shell.event(shell.one("ui-menu"), "close", { reason: "select" });
    await shell.settle();
    const confirm = shell.one("ui-confirm");
    expect(confirm.props).toMatchObject({ title: "Delete nomic-embed-text:latest?", confirmLabel: "Delete model", tone: "danger" });
    expect(nbsp(String(confirm.props.text))).toBe("Its files leave this computer and up to 262 MB are freed: a part another model shares stays. Conversations that use it need another model; it can be downloaded again from Add model.");
    shell.event(confirm, "confirm");
    await shell.settle();
    expect(acts(shell)).toEqual([{ handler: "model.delete", args: { name: "nomic-embed-text:latest" } }]);
    expect(shell.all("ui-confirm")).toEqual([]);
  });

  it("says Unload and delete for a loaded model, and does nothing on Cancel", async () => {
    shell = await start("ollama", backend(UP));
    await openMenu("llama3.2:latest");
    shell.event(shell.find("ui-menu-item", (i) => i.props.label === "Delete…"), "select");
    await shell.settle();
    expect(shell.one("ui-confirm").props.confirmLabel).toBe("Unload and delete");
    shell.event(shell.one("ui-confirm"), "close", { reason: "button" });
    await shell.settle();
    expect(shell.all("ui-confirm")).toEqual([]);
    expect(acts(shell)).toEqual([]);
  });

  it("draws a model being deleted as Deleting, its actions held", async () => {
    shell = await start("ollama", backend({ ...UP, removing: "nomic-embed-text:latest" }));
    expect(text()).toContain("nomic-embed-text:latest 137M · F16 Deleting Deleting");
    expect(shell.find("ui-icon-button", (b) => b.props.label === "More actions for nomic-embed-text:latest").props.disabled).toBe(true);
    expect(RUNNING).toHaveLength(1);
  });
});

describe("a download", () => {
  it("is drawn from the backend's events, updated in place, with Cancel", async () => {
    shell = await start("ollama", backend(UP, { "download.cancel": () => ({ cancelled: true }) }));
    shell.viewEvent("download", running);
    await shell.settle();
    const bar = shell.one("ui-progress");
    expect(bar.props).toMatchObject({ label: "Downloading qwen3:8b", value: 41, max: 100 });
    expect(text()).toContain("Downloading qwen3:8b 2.14 GB of 5.23 GB · 38 MB/s · about 2 min left");
    shell.viewEvent("download", { ...running, completed: 2_808_000_000 });
    await shell.settle();
    expect(shell.one("ui-progress").id).toBe(bar.id);
    expect(shell.one("ui-progress").props.value).toBe(50);
    shell.event(shell.byText("ui-button", "Cancel"), "press");
    await shell.settle();
    expect(acts(shell)).toEqual([{ handler: "download.cancel", args: {} }]);
  });

  it("says when it is done, where conversations offer it, and goes on Dismiss", async () => {
    const done = { ...running, state: "done", completed: running.total };
    let download: unknown = running;
    shell = await start("ollama", { "state.read": () => ({ ...UP, download }) });
    download = done;
    shell.viewEvent("download", done);
    await shell.settle();
    expect(shell.all("ui-progress")).toEqual([]);
    expect(text()).toContain("qwen3:8b downloaded");
    expect(text()).toContain("Conversations offer a new model once the providers are detected again: press Detect in Settings › Agents & models › Providers.");
    expect(shell.byText("ui-link", "Settings › Agents & models › Providers").props.href).toContain("settings/agents/providers");
    // Its end reads Ollama again.
    expect(shell.calls.filter((c) => c.handler === "state.read").length).toBeGreaterThan(1);
    shell.event(shell.byText("ui-button", "Dismiss"), "press");
    await shell.settle();
    expect(text()).not.toContain("qwen3:8b downloaded");
  });

  it("is found again in the state when the tab opens while it runs", async () => {
    shell = await start("ollama", backend({ ...UP, download: running }));
    expect(shell.one("ui-progress").props.value).toBe(41);
  });

  it("says after Cancel what Ollama keeps, with Download again and Dismiss", async () => {
    shell = await start("ollama", backend({ ...UP, download: { ...running, state: "cancelled" } }, { "download.start": () => running }));
    expect(shell.all("ui-progress")).toEqual([]);
    expect(text()).toContain("Download of qwen3:8b cancelled");
    expect(text()).not.toContain("38 MB/s");
    expect(text()).toContain("Ollama keeps what it downloaded so far: downloading qwen3:8b again resumes from there, and Ollama deletes it the next time it starts, unless OLLAMA_NOPRUNE is set.");
    shell.event(shell.byText("ui-button", "Download again"), "press");
    await shell.settle();
    expect(acts(shell)).toEqual([{ handler: "download.start", args: { name: "qwen3:8b" } }]);
  });

  it("goes on Dismiss after Cancel", async () => {
    shell = await start("ollama", backend({ ...UP, download: { ...running, state: "cancelled" } }));
    shell.event(shell.byText("ui-button", "Dismiss"), "press");
    await shell.settle();
    expect(text()).not.toContain("cancelled");
  });

  it("shows nothing for one failed: the bell told it", async () => {
    shell = await start("ollama", backend({ ...UP, download: { ...running, state: "failed", reason: "no space" } }));
    expect(shell.all("ui-progress")).toEqual([]);
    expect(text()).not.toContain("qwen3:8b");
    shell.viewEvent("download", { nonsense: true });
    await shell.settle();
    expect(shell.refused).toEqual([]);
  });

  it("keeps what an event told over a read sent before it", async () => {
    let answer: (v: unknown) => void = () => undefined;
    let reads = 0;
    shell = await start("ollama", { "state.read": () => (++reads === 1 ? { ...UP, download: running } : new Promise((done) => { answer = done; })) });
    shell.event(shell.one("ui-page-toolbar"), "press", { key: "refresh" });
    await vi.waitFor(() => expect(reads).toBe(2));
    const done = { ...running, state: "done", completed: running.total };
    shell.viewEvent("download", done);
    await vi.waitFor(() => expect(text()).toContain("qwen3:8b downloaded"));
    // The read sent before the event answers with the download still running.
    answer({ ...UP, download: running });
    await vi.waitFor(() => expect(shell.calls.filter((c) => c.handler === "state.read").length).toBeGreaterThan(2));
    await vi.waitFor(() => expect(shell.all("ui-progress")).toEqual([]));
    expect(text()).toContain("qwen3:8b downloaded");
  });
});

describe("the actions' busy marks", () => {
  it("are one text in a stable order, whatever the case", async () => {
    shell = await start("ollama", backend(UP, { "model.load": () => new Promise(() => undefined) }));
    const { Actions } = await import("../views/actions.ts");
    const { strings } = await import("../views/strings.ts");
    const acts = new Actions({ strings: () => strings("en"), redraw: () => undefined, refresh: () => undefined, downloaded: () => undefined });
    void acts.load("Zeta:latest");
    void acts.load("alpha:latest");
    expect(acts.busyKey()).toBe("load:alpha:latest\nload:Zeta:latest");
  });
});

describe("what the backend's timer tells", () => {
  it("a start that failed, with Retry", async () => {
    shell = await start("ollama", backend(UP, { "server.start": () => ({ starting: true }) }));
    shell.viewEvent("failed", { what: "start", reason: "Ollama did not answer within 30 s, so Papote stopped it" });
    await shell.settle();
    const toast = shell.sent("toast").find((t) => t.tone === "danger")!;
    expect(toast.text).toBe("Ollama did not start: Ollama did not answer within 30 s, so Papote stopped it.");
    expect(toast.action).toEqual({ label: "Retry" });
    shell.post({ t: "toast-action", id: toast.id });
    await shell.settle();
    expect(acts(shell)).toEqual([{ handler: "server.start", args: {} }]);
  });

  it("a load or a delete that failed, in its own words; a change, by reading again", async () => {
    shell = await start("ollama", backend(UP));
    shell.viewEvent("failed", { what: "load", reason: "qwen3:4b did not load within 2 minutes" });
    shell.viewEvent("failed", { what: "delete" });
    shell.viewEvent("changed");
    await shell.settle();
    expect(errors(shell)).toBe("qwen3:4b did not load within 2 minutes.");
    expect(shell.calls.filter((c) => c.handler === "state.read")).toHaveLength(2);
  });
});
