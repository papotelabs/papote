// @vitest-environment jsdom
// Add a source, drawn (second half): a root.json file the publisher gave, and the folder kinds.
// The first half is sourceAddForm.test.ts; both share the same setup.


import type { PluginSourceProbeResult } from "@bindings/PluginSourceProbeResult";
import type { SourceView } from "@bindings/SourceView";
import { createComponent, type JSX } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";

type Handler = (params: Record<string, unknown>) => unknown;
const handlers = vi.hoisted(() => new Map<string, Handler>());
const request = vi.hoisted(() => vi.fn((method: string, params: Record<string, unknown>) => {
  const h = handlers.get(method);
  return h ? Promise.resolve().then(() => h(params)) : Promise.reject(new Error(`no ${method}`));
}));
vi.mock("../src/state/client", async (importOriginal) => {
  const real = await importOriginal<typeof import("../src/state/client")>();
  Object.assign(real.connection, { request });
  return real;
});

const remote = vi.hoisted(() => ({ on: true }));
vi.mock("../src/state/experimental", async (importOriginal) => {
  const real = await importOriginal<typeof import("../src/state/experimental")>();
  return { ...real, remoteOn: () => remote.on };
});

/** The files the system's picker will answer with, set by each test. */
const picked = vi.hoisted(() => ({ files: [] as File[] }));
vi.mock("../src/ui/lib/pickFiles", () => ({ pickFiles: () => Promise.resolve(picked.files) }));

vi.mock("../src/ui/InvestigateButton", () => ({ InvestigateError: () => null }));

import { sx } from "../src/state/sourceStrings";
import { SourceAddForm } from "../src/ui/settings/SourceAddForm";
import { resetKept } from "./keptReset";

const FP = "9d42 e1b7 0c55 31fa 6e08 1111 2222 e0b8";
const URL_ADDRESS = "https://plugins.globex.example/papote";

function probed(over: Partial<PluginSourceProbeResult> = {}): PluginSourceProbeResult {
  return {
    fingerprint: FP, rootVersion: 3, rootExpires: 1_800_000_000_000, fetched: true, suggestedName: "Globex plugins",
    badge: null, problem: null, message: null, pluginCount: 12, ...over,
  };
}
const added = { id: "globex", name: "Globex plugins" } as unknown as SourceView;

let dispose: (() => void) | undefined;
let onClose: ReturnType<typeof vi.fn<() => void>>;
let onAdded: ReturnType<typeof vi.fn<(view: SourceView) => void>>;

beforeAll(() => {
  vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } disconnect(): void { /* none */ } });
});
beforeEach(() => {
  remote.on = true;
  picked.files = [];
  onClose = vi.fn<() => void>();
  onAdded = vi.fn<(view: SourceView) => void>();
  handlers.set("plugin.sourceProbe", () => probed());
  handlers.set("plugin.sourceAdd", () => added);
  handlers.set("fs.stat", (p) => ({ path: p.path, kind: "folder", access: "write" }));
});
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
  handlers.clear();
  request.mockClear();
  resetKept();
});

function mount(draw: () => JSX.Element): HTMLElement {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(draw, host);
  return host;
}
const open = () => mount(() => createComponent(SourceAddForm, { onClose, onAdded }));

// eslint-disable-next-line @typescript-eslint/no-unnecessary-type-parameters -- the caller names the element it expects
function q<T extends HTMLElement = HTMLElement>(host: ParentNode, sel: string): T {
  const el = host.querySelector(sel);
  if (!(el instanceof HTMLElement)) throw new Error(`missing ${sel}`);
  return el as T;
}
const text = (host: ParentNode, sel: string) => q(host, sel).textContent;
const sent = (method: string) => request.mock.calls.filter(([m]) => m === method).map(([, p]) => p);

function type(host: ParentNode, sel: string, value: string): void {
  const input = q<HTMLInputElement>(host, sel);
  input.value = value;
  input.dispatchEvent(new InputEvent("input", { bubbles: true }));
}
function leave(host: ParentNode, sel: string): void {
  q(host, sel).dispatchEvent(new FocusEvent("blur"));
}
function choose(host: ParentNode, sel: string, value: string): void {
  const select = q<HTMLSelectElement>(host, sel);
  select.value = value;
  select.dispatchEvent(new Event("change", { bubbles: true }));
}
const submit = (host: ParentNode) => q<HTMLButtonElement>(host, '[data-action="source-add-submit"]');

/** Types the URL and leaves the field, then waits for the fingerprint. */
async function readRoot(host: HTMLElement, address = URL_ADDRESS): Promise<void> {
  type(host, '[data-field="source-address"]', address);
  leave(host, '[data-field="source-address"]');
  await vi.waitFor(() => { expect(q(host, '[data-part="fingerprint"]').dataset.probe).toBe("read"); });
}

describe("a root file the publisher gave", () => {
  const rootText = '{"signed":{}}';
  const file = (name: string, body: string, size?: number) => {
    const f = new File([body], name, { type: "application/json" });
    if (size !== undefined) Object.defineProperty(f, "size", { value: size });
    return f;
  };
  const useFile = (host: HTMLElement) => {
    q<HTMLInputElement>(host, '[data-field="source-root-from"] [data-value="file"] input').click();
    q(host, '[data-action="source-root-file"]').click();
  };

  it("waits for a file when it is the root's place, and says so", () => {
    const host = open();
    q<HTMLInputElement>(host, '[data-field="source-root-from"] [data-value="file"] input').click();
    expect(text(host, '[data-part="root-file"]')).toBe(sx("add.rootFileNone"));
    expect(text(host, '[data-part="fingerprint"]')).toBe(sx("add.fpIdleFile"));
  });

  it("reads the root from the file chosen and sends its text with Add", async () => {
    handlers.set("plugin.sourceProbe", () => probed({ fetched: false }));
    picked.files = [file("1.root.json", rootText)];
    const host = open();
    type(host, '[data-field="source-address"]', URL_ADDRESS);
    useFile(host);
    await vi.waitFor(() => { expect(q(host, '[data-part="fingerprint"]').dataset.probe).toBe("read"); });
    expect(text(host, '[data-part="root-file"]')).toBe("1.root.json");
    expect(sent("plugin.sourceProbe")).toEqual([{ kind: "company-copy", address: URL_ADDRESS, root: rootText }]);
    expect(text(host, '[data-part="fingerprint"]')).toContain("Read from 1.root.json");
  });

  it("sends the file's text when Add is pressed", async () => {
    handlers.set("plugin.sourceProbe", () => probed({ fetched: false }));
    picked.files = [file("1.root.json", rootText)];
    const host = open();
    type(host, '[data-field="source-address"]', URL_ADDRESS);
    useFile(host);
    await vi.waitFor(() => { expect(q(host, '[data-part="fingerprint"]').dataset.probe).toBe("read"); });
    submit(host).click();
    await vi.waitFor(() => { expect(onAdded).toHaveBeenCalledOnce(); });
    expect(sent("plugin.sourceAdd")[0]).toMatchObject({ root: rootText, rootFingerprint: FP });
  });

  it("changes nothing when the picker is closed", async () => {
    picked.files = [];
    const host = open();
    useFile(host);
    await Promise.resolve();
    expect(text(host, '[data-part="root-file"]')).toBe(sx("add.rootFileNone"));
    expect(host.querySelector('[data-error="root-file"]')).toBeNull();
  });

  it("refuses a file over 1 MB beside the choice and reads nothing", async () => {
    picked.files = [file("big.json", "{}", 2 * 1024 * 1024)];
    const host = open();
    type(host, '[data-field="source-address"]', URL_ADDRESS);
    useFile(host);
    await vi.waitFor(() => { expect(text(host, '[data-error="root-file"]')).toBe(sx("add.rootTooBig", { name: "big.json" })); });
    expect(sent("plugin.sourceProbe")).toHaveLength(0);
  });

  it("says a file that cannot be read", async () => {
    const broken = file("bad.json", "{}");
    Object.defineProperty(broken, "text", { value: () => Promise.reject(new Error("locked")) });
    picked.files = [broken];
    const host = open();
    useFile(host);
    await vi.waitFor(() => { expect(text(host, '[data-error="root-file"]')).toBe(sx("add.rootUnreadable", { name: "bad.json", message: "locked" })); });
  });

  it("reads the root from the address again on choosing Fetch it from the address", async () => {
    const host = open();
    type(host, '[data-field="source-address"]', URL_ADDRESS);
    q<HTMLInputElement>(host, '[data-field="source-root-from"] [data-value="file"] input').click();
    q<HTMLInputElement>(host, '[data-field="source-root-from"] [data-value="fetch"] input').click();
    await vi.waitFor(() => { expect(q(host, '[data-part="fingerprint"]').dataset.probe).toBe("read"); });
    expect(sent("plugin.sourceProbe")).toEqual([{ kind: "company-copy", address: URL_ADDRESS }]);
  });
});

describe("a folder kind", () => {
  it("has no badge and no channel: a local folder is added as it is, named after the folder", async () => {
    const host = open();
    choose(host, "#add-kind", "local-folder");
    expect(q(host, "form").dataset.kind).toBe("local-folder");
    expect(host.querySelector('[data-field="source-badge"]')).toBeNull();
    expect(host.querySelector('[data-field="source-channel"]')).toBeNull();
    expect(host.querySelector('[data-part="fingerprint"]')).toBeNull();
    expect(text(host, '[data-part="local-trust"]')).toContain(sx("trust.localBadge"));
    expect(submit(host).textContent).toBe(sx("add.submitFolder"));
    expect(text(host, "#add-addr-h")).toBe(sx("add.localHint"));

    type(host, '[data-field="source-address"]', "C:\\work\\my-plugin\\");
    leave(host, '[data-field="source-address"]');
    await vi.waitFor(() => { expect(q<HTMLInputElement>(host, '[data-field="source-name"]').value).toBe("my-plugin"); });
    await vi.waitFor(() => { expect(submit(host).disabled).toBe(false); });
    submit(host).click();
    await vi.waitFor(() => { expect(onAdded).toHaveBeenCalledWith(added); });
    expect(sent("plugin.sourceAdd")).toEqual([{ kind: "local-folder", name: "my-plugin", address: "C:\\work\\my-plugin\\" }]);
    expect(sent("plugin.sourceProbe")).toHaveLength(0);
  });

  it("reads the root of an offline export from the folder chosen", async () => {
    const host = open();
    choose(host, "#add-kind", "offline-export");
    expect(text(host, '[data-part="fingerprint"]')).toBe(sx("add.fpIdleFolder"));
    expect(text(host, "#add-addr-h")).toBe(sx("add.folderHint"));
    type(host, '[data-field="source-address"]', "D:\\export");
    leave(host, '[data-field="source-address"]');
    await vi.waitFor(() => { expect(q(host, '[data-part="fingerprint"]').dataset.probe).toBe("read"); });
    expect(sent("plugin.sourceProbe")).toEqual([{ kind: "offline-export", address: "D:\\export" }]);
    expect(text(host, '[data-part="fingerprint"]')).toContain("Read now from the folder");
  });

  it("empties the address when the kind changes between a URL and a folder", () => {
    const host = open();
    type(host, '[data-field="source-address"]', URL_ADDRESS);
    choose(host, "#add-kind", "local-folder");
    expect(q<HTMLInputElement>(host, '[data-field="source-address"]').value).toBe("");
    choose(host, "#add-kind", "community-registry");
    expect(q<HTMLInputElement>(host, '[data-field="source-address"]').value).toBe("");
  });

  it("keeps the address when the kind changes between two URL kinds, and reads it for the new kind", async () => {
    const host = open();
    await readRoot(host);
    choose(host, "#add-kind", "community-registry");
    expect(q<HTMLInputElement>(host, '[data-field="source-address"]').value).toBe(URL_ADDRESS);
    await vi.waitFor(() => { expect(sent("plugin.sourceProbe")).toHaveLength(2); });
    expect(sent("plugin.sourceProbe")[1]).toEqual({ kind: "community-registry", address: URL_ADDRESS });
  });

  it("ignores a kind it does not offer", () => {
    remote.on = false;
    const host = open();
    choose(host, "#add-kind", "company-copy");
    expect(q(host, "form").dataset.kind).toBe("local-folder");
  });

  it("goes back to the other kinds from a local folder", () => {
    const host = open();
    choose(host, "#add-kind", "local-folder");
    q(host, '[data-action="source-other-kinds"]').click();
    expect(q(host, "form").dataset.kind).toBe("company-copy");
    expect(host.querySelector('[data-action="source-other-kinds"]')).toBeNull();
  });

  it("commits a folder typed into the field once it checks out, and names the source after it", async () => {
    const host = open();
    choose(host, "#add-kind", "local-folder");
    type(host, '[data-field="source-address"]', "/home/me/plug");
    leave(host, '[data-field="source-address"]');
    await vi.waitFor(() => { expect(q<HTMLInputElement>(host, '[data-field="source-name"]').value).toBe("plug"); });
    expect(sent("fs.stat")).toEqual([{ path: "/home/me/plug" }]);
  });

  it("shows no name error until the name is touched, then refuses an empty one", () => {
    const host = open();
    expect(host.querySelector('[data-error="name"]')).toBeNull();
    type(host, '[data-field="source-name"]', "x");
    type(host, '[data-field="source-name"]', "");
    expect(host.querySelector('[data-error="name"]')).not.toBeNull();
  });
});



