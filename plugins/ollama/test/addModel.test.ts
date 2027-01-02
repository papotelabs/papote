// The Add model dialog against a stand-in shell and backend, in its two steps: the search (the
// exact name and its Download under the field, the results with none chosen, a search with none,
// a catalogue that could not be read) and the model chosen (its sizes, a tag on this computer
// marked, the registry's size, Download, Back to results).

import { describe, expect, it, vi } from "vitest";
import type { FakeShell, Handler, Node } from "./fakeShell.ts";
import { UP, acts, nbsp, start } from "./fixtures.ts";
import "./loadViews.ts";

let shell: FakeShell;
const text = () => nbsp(shell.text());

const QWEN = { name: "qwen3", community: false, description: "The latest Qwen models", sizes: ["0.6b", "3.2b", "8b"], capabilities: ["tools"], downloads: 14_200_000, updated: null };
const COMMUNITY = { name: "huihui_ai/qwen3-abliterated", community: true, description: null, sizes: [], capabilities: [], downloads: 88_000, updated: null };
const RESULTS = { state: "results", results: [QWEN, COMMUNITY], reason: null };
const sized = (args: Record<string, unknown>) => ({ name: String(args.name), found: args.name !== "qwen3:9b", size: 5_616_000_000, page: "https://ollama.com/library/qwen3" });
const started = (a: Record<string, unknown>) => ({ model: a.name, update: false, state: "running", completed: 0, total: null });

/** The tab with Ollama up, a local model `qwen3:0.6b`, and the dialog open. */
async function open(more: Record<string, Handler>): Promise<void> {
  const local = { name: "qwen3:0.6b", size: 522_000_000, modifiedAt: null, parameterSize: "0.6B", quantization: "Q4_K_M", family: null, format: null };
  shell = await start("ollama", { "state.read": () => ({ ...UP, models: [...UP.models, local] }), "model.size": sized, ...more });
  shell.event(shell.one("ui-page-toolbar"), "press", { key: "add" });
  await shell.settle();
}

const field = (label: string): Node => shell.find("ui-text-field", (f) => f.props.label === label);
const download = (): Node => shell.find("ui-button", (b) => b.props.tone === "primary" && b.props.icon === "download");
/** Where each word first stands in the dialog's text: their order on screen. */
const at = (...words: string[]) => words.map((w) => text().indexOf(w));

async function search(query: string): Promise<void> {
  shell.event(field("Search models on ollama.com"), "submit", { value: query });
  await shell.settle();
}

async function choose(name: string): Promise<void> {
  shell.event(shell.one("ui-listbox"), "change", { value: name });
  await shell.settle();
}

describe("Add model, the search", () => {
  it("lists the results with none chosen, under the exact name and its buttons", async () => {
    await open({ "catalogue.search": () => RESULTS });
    expect(shell.one("ui-dialog").props).toMatchObject({ title: "Add model", open: true, size: "regular" });
    expect(download().props.disabled).toBe(true);
    await search("qwen3");
    expect(acts(shell)).toEqual([{ handler: "catalogue.search", args: { query: "qwen3" } }]);
    const list = shell.one("ui-listbox");
    expect(list.props.value).toBeUndefined();
    expect(list.props.options).toEqual([
      { value: "qwen3", label: "qwen3", detail: "The latest Qwen models. 0.6b, 3.2b, 8b · 14.2M downloads" },
      { value: "huihui_ai/qwen3-abliterated", label: "huihui_ai/qwen3-abliterated", detail: "No description. 88K downloads", badge: "Community" },
    ]);
    const [cancel, results] = at("Cancel", "2 results from ollama.com");
    expect(cancel).toBeLessThan(results!);
    expect(shell.all("ui-chip")).toEqual([]);
  });

  it("shows an exact name's size and Download under its field, above the results, and downloads it", async () => {
    await open({ "catalogue.search": () => RESULTS, "download.start": started });
    await search("qwen3");
    shell.event(field("Or type an exact name"), "submit", { value: "qwen3:8b" });
    await shell.settle();
    expect(text()).toContain("qwen3:8b 5.23 GB to download Found on registry.ollama.ai");
    const [size, results] = at("5.23 GB to download", "2 results from ollama.com");
    expect(size).toBeLessThan(results!);
    expect(shell.textOf(download())).toBe("Download qwen3:8b");
    // Set back to none: the fake shell keeps the prop as null.
    expect(download().props.disabled ?? null).toBeNull();
    shell.event(download(), "press");
    await shell.settle();
    expect(acts(shell).at(-1)).toEqual({ handler: "download.start", args: { name: "qwen3:8b" } });
    expect(shell.all("ui-dialog")).toEqual([]);
  });

  it("says a search found nothing, apart from a catalogue it could not read", async () => {
    await open({ "catalogue.search": () => ({ state: "none", results: [], reason: null }) });
    await search("zzzz");
    expect(shell.one("ui-empty").props).toMatchObject({ title: "No model found", compact: true });
    expect(field("Or type an exact name")).toBeDefined();
  });

  it("says the catalogue could not be read, with Retry and the search in the browser, and the exact name still works", async () => {
    let page: unknown = { state: "unreadable", results: [], reason: "ollama.com answered a page this plugin could not read" };
    await open({ "catalogue.search": () => page });
    await search("qwen 3");
    const empty = shell.one("ui-empty");
    expect(empty.props).toMatchObject({ title: "Catalogue not loaded", icon: "triangle-alert" });
    expect(empty.props.text).toBe("ollama.com answered a page this plugin could not read. Type the exact name of a model above: downloading still works.");
    expect(shell.byText("ui-link", "Search on ollama.com in the browser").props.href).toBe("https://ollama.com/search?q=qwen%203");
    shell.event(field("Exact name"), "submit", { value: "qwen3:8b" });
    await shell.settle();
    expect(text()).toContain("qwen3:8b 5.23 GB to download Found on registry.ollama.ai");
    page = { ...RESULTS };
    shell.event(shell.byText("ui-button", "Retry"), "press");
    await shell.settle();
    expect(shell.all("ui-listbox")).toHaveLength(1);
    expect(field("Or type an exact name")).toBeDefined();
  });

  it("says when the backend could not search, as a catalogue not loaded", async () => {
    await open({ "catalogue.search": () => { throw new Error("the plugin stopped"); } });
    await search("qwen3");
    expect(shell.one("ui-empty").props.text).toContain("the plugin stopped");
  });

  it("holds Download for a name the registry does not know, one that is no name, and one already here", async () => {
    await open({});
    shell.event(field("Or type an exact name"), "submit", { value: "qwen3:9b" });
    await shell.settle();
    expect(text()).toContain("No model qwen3:9b on registry.ollama.ai");
    expect(download().props.disabled).toBe(true);
    shell.event(field("Or type an exact name"), "submit", { value: "qwen3:8b; rm -rf" });
    await shell.settle();
    expect(field("Or type an exact name").props.error).toBe("A name is letters, digits, dots, dashes and underscores, as model:tag or user/model:tag");
    expect(download().props.disabled).toBe(true);
    shell.event(field("Or type an exact name"), "submit", { value: "qwen3:0.6b" });
    await shell.settle();
    expect(field("Or type an exact name").props.error ?? null).toBeNull();
    expect(text()).toContain("qwen3:0.6b is already on this computer: Update in its menu downloads it again.");
    expect(download().props.disabled).toBe(true);
  });

  it("searches and reads a size once typing rests", async () => {
    await open({ "catalogue.search": () => RESULTS });
    shell.event(field("Search models on ollama.com"), "input", { value: "qwe" });
    shell.event(field("Search models on ollama.com"), "input", { value: "qwen3" });
    await vi.waitFor(() => expect(acts(shell).filter((c) => c.handler === "catalogue.search")).toEqual([{ handler: "catalogue.search", args: { query: "qwen3" } }]));
    shell.event(field("Or type an exact name"), "input", { value: "qwen3:8b" });
    await vi.waitFor(() => expect(acts(shell).at(-1)).toEqual({ handler: "model.size", args: { name: "qwen3:8b" } }));
    // Its answer drawn here, not in the next test's shell.
    await vi.waitFor(() => expect(text()).toContain("qwen3:8b 5.23 GB to download"));
    await shell.settle();
  });

  it("closes on Cancel, and a late answer draws nothing", async () => {
    let answer: (v: unknown) => void = () => undefined;
    await open({ "catalogue.search": () => new Promise((done) => { answer = done; }) });
    shell.event(field("Search models on ollama.com"), "submit", { value: "qwen3" });
    await vi.waitFor(() => expect(shell.all("ui-spinner").map((n) => n.props.label)).toContain("Searching ollama.com…"));
    shell.event(shell.byText("ui-button", "Cancel"), "press");
    // The search is still unanswered: `settle` would wait for it.
    await vi.waitFor(() => expect(shell.all("ui-dialog")).toEqual([]));
    answer(RESULTS);
    await shell.settle();
    expect(shell.refused).toEqual([]);
    expect(shell.all("ui-listbox")).toEqual([]);
  });
});

describe("Add model, the model chosen", () => {
  it("shows the model, its sizes with the first not on this computer taken, the registry's size and Download", async () => {
    await open({ "catalogue.search": () => RESULTS });
    await search("qwen3");
    await choose("qwen3");
    expect(shell.all("ui-listbox")).toEqual([]);
    expect(shell.one("ui-icon-button", { label: "Back to results" }).props).toMatchObject({ icon: "arrow-left", autoFocus: true });
    expect(text()).toContain("qwen3 The latest Qwen models. ollama.com/library/qwen3");
    expect(shell.byText("ui-link", "ollama.com/library/qwen3").props.href).toBe("https://ollama.com/library/qwen3");
    expect(shell.all("ui-chip").map((c) => [c.props.label, c.props.selected, c.props.icon ?? null])).toEqual([
      ["0.6b · on disk", false, "check"], ["3.2b", true, null], ["8b", false, null],
    ]);
    expect(acts(shell).at(-1)).toEqual({ handler: "model.size", args: { name: "qwen3:3.2b" } });
    expect(text()).toContain("qwen3:3.2b 5.23 GB to download Size read from registry.ollama.ai for this tag.");
    const [size, cancel] = at("5.23 GB to download", "Cancel");
    expect(size).toBeLessThan(cancel!);
    expect(shell.textOf(download())).toBe("Download qwen3:3.2b");
    shell.event(shell.find("ui-chip", (c) => c.props.label === "8b"), "press");
    await shell.settle();
    expect(shell.find("ui-chip", (c) => c.props.label === "8b").props.selected).toBe(true);
    expect(shell.textOf(download())).toBe("Download qwen3:8b");
  });

  it("goes back to the results with the query and the choice kept, and the size chosen kept for it", async () => {
    await open({ "catalogue.search": () => RESULTS });
    await search("qwen3");
    await choose("qwen3");
    shell.event(shell.find("ui-chip", (c) => c.props.label === "8b"), "press");
    await shell.settle();
    shell.event(shell.one("ui-icon-button", { label: "Back to results" }), "press");
    await shell.settle();
    expect(field("Search models on ollama.com").props).toMatchObject({ value: "qwen3", autoFocus: true });
    expect(shell.one("ui-listbox").props.value).toBe("qwen3");
    expect(shell.textOf(download())).toBe("Download");
    expect(acts(shell).filter((c) => c.handler === "catalogue.search")).toHaveLength(1);
    await choose("qwen3");
    expect(shell.find("ui-chip", (c) => c.props.label === "8b").props.selected).toBe(true);
  });

  it("downloads a community model with no size listed, by its name with Ollama's tag", async () => {
    await open({ "catalogue.search": () => RESULTS, "download.start": started });
    await search("qwen3");
    await choose("huihui_ai/qwen3-abliterated");
    expect(shell.all("ui-chip")).toEqual([]);
    expect(shell.byText("ui-badge", "Community")).toBeDefined();
    expect(shell.byText("ui-link", "ollama.com/huihui_ai/qwen3-abliterated").props.href).toBe("https://ollama.com/huihui_ai/qwen3-abliterated");
    expect(shell.textOf(download())).toBe("Download huihui_ai/qwen3-abliterated:latest");
    shell.event(download(), "press");
    await shell.settle();
    expect(acts(shell).at(-1)).toEqual({ handler: "download.start", args: { name: "huihui_ai/qwen3-abliterated:latest" } });
    expect(shell.all("ui-dialog")).toEqual([]);
  });

  it("sees a model with no size listed as already here when Ollama has its latest", async () => {
    const here = { name: "huihui_ai/qwen3-abliterated:latest", size: 1, modifiedAt: null, parameterSize: null, quantization: null, family: null, format: null };
    await open({ "catalogue.search": () => RESULTS, "state.read": () => ({ ...UP, models: [...UP.models, here] }) });
    await search("qwen3");
    await choose("huihui_ai/qwen3-abliterated");
    expect(text()).toContain("huihui_ai/qwen3-abliterated:latest is already on this computer");
    expect(download().props.disabled).toBe(true);
  });
});

describe("Add model, with the tab around it", () => {
  it("lets Download go once the download under way ends", async () => {
    const under = { model: "llama3.2:latest", update: true, state: "running", completed: 1, total: 2, rate: null, remainingMs: null, reason: null };
    let reads = 0;
    // Only the first read answers: the event alone must let Download go.
    await open({ "state.read": () => (++reads === 1 ? { ...UP, download: under } : new Promise(() => undefined)) });
    shell.event(field("Or type an exact name"), "submit", { value: "qwen3:8b" });
    await vi.waitFor(() => expect(text()).toContain("5.23 GB to download"));
    expect(download().props.disabled).toBe(true);
    shell.viewEvent("download", { ...under, state: "done", completed: 2 });
    await vi.waitFor(() => expect(download().props.disabled ?? null).toBeNull());
  });

  it("closes with the page it is drawn in when the locale changes, and draws nothing after", async () => {
    await open({});
    shell.event(field("Or type an exact name"), "submit", { value: "qwen3:8b" });
    await shell.settle();
    shell.init("shell.tab", {}, "regular", "fr-FR");
    await shell.settle();
    expect(shell.all("ui-dialog")).toEqual([]);
    // A download told now draws in the new page only, never in the dialog that went.
    shell.viewEvent("download", { model: "qwen3:8b", update: false, state: "running", completed: 1, total: 2, rate: null, remainingMs: null, reason: null });
    await shell.settle();
    expect(shell.refused).toEqual([]);
    expect(shell.all("ui-progress")).toHaveLength(1);
  });
});
