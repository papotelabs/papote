// @vitest-environment jsdom
// Settings â€º Marketplace â€º Advanced â€º Sources, Add a source, drawn: what the form shows for each
// kind and each state of the root's reading (idle, reading, failed, read), what it sends to
// `plugin.sourceProbe` and `plugin.sourceAdd`, and where each refusal of the server is shown.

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

import { codes, RpcFailure } from "../src/api/rpc";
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
const refused = (data: unknown) => new RpcFailure({ code: codes.conflict, message: "refused", data });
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

describe("the Add a source form, before anything is typed", () => {
  it("starts on the company copy with Add off and says what to give first", () => {
    const host = open();
    expect(q<HTMLSelectElement>(host, "#add-kind").value).toBe("company-copy");
    expect(host.querySelectorAll("#add-kind option")).toHaveLength(4);
    expect(text(host, '[data-part="fingerprint"]')).toBe(sx("add.fpIdleUrl"));
    expect(submit(host).disabled).toBe(true);
    expect(submit(host).title).toBe(sx("add.fixFirst"));
    expect(text(host, "#add-addr-h")).toBe(sx("add.urlHint"));
    expect(submit(host).textContent).toBe(sx("add.submit"));
  });

  it("focuses the kind select", () => {
    const host = open();
    expect(document.activeElement).toBe(q(host, "#add-kind"));
  });

  it("offers only the kinds on this computer, starting on a local folder, when remote sources are off", () => {
    remote.on = false;
    const host = open();
    const values = [...host.querySelectorAll<HTMLOptionElement>("#add-kind option")].map((o) => o.value);
    expect(values).toEqual(["offline-export", "local-folder"]);
    expect(q(host, "form").dataset.kind).toBe("local-folder");
    expect(host.querySelector('[data-action="source-other-kinds"]')).toBeNull();
  });

  it("closes without sending anything on Cancel", () => {
    const host = open();
    q(host, '[data-action="source-add-cancel"]').click();
    expect(onClose).toHaveBeenCalledOnce();
    expect(request).not.toHaveBeenCalled();
  });
});

describe("the address of a repository", () => {
  it("refuses plain http under the field once it is left, without reading the root", async () => {
    const host = open();
    type(host, '[data-field="source-address"]', "http://plugins.globex.example");
    leave(host, '[data-field="source-address"]');
    await vi.waitFor(() => { expect(text(host, '[data-error="address"]')).toBe(sx("add.http")); });
    expect(q(host, '[data-field="source-address"]').getAttribute("aria-invalid")).toBe("true");
    expect(host.querySelector("#add-addr-h")).toBeNull();
    expect(sent("plugin.sourceProbe")).toHaveLength(0);
  });

  it("asks for an address when it is left empty", async () => {
    const host = open();
    leave(host, '[data-field="source-address"]');
    await vi.waitFor(() => { expect(text(host, '[data-error="address"]')).toBe(sx("add.emptyUrl")); });
  });

  it("reads the root when the field is left, shows its fingerprint and fills the name", async () => {
    const host = open();
    await readRoot(host);
    expect(sent("plugin.sourceProbe")).toEqual([{ kind: "company-copy", address: URL_ADDRESS }]);
    expect(text(host, '[data-part="fingerprint-value"]')).toBe(FP);
    expect(text(host, '[data-part="fingerprint"]')).toContain("root version 3");
    expect(text(host, '[data-part="plugin-count"]')).toBe("It offers 12 plugins on the stable channel.");
    expect(q<HTMLInputElement>(host, '[data-field="source-name"]').value).toBe("Globex plugins");
    expect(submit(host).disabled).toBe(false);
  });

  it("reads the root once when Enter is pressed and the field is then left", async () => {
    const host = open();
    type(host, '[data-field="source-address"]', URL_ADDRESS);
    q(host, '[data-field="source-address"]').dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true }));
    leave(host, '[data-field="source-address"]');
    await vi.waitFor(() => { expect(q(host, '[data-part="fingerprint"]').dataset.probe).toBe("read"); });
    expect(sent("plugin.sourceProbe")).toHaveLength(1);
  });

  it("keeps the name the person typed over the root's suggestion", async () => {
    const host = open();
    type(host, '[data-field="source-name"]', "Our mirror");
    await readRoot(host);
    expect(q<HTMLInputElement>(host, '[data-field="source-name"]').value).toBe("Our mirror");
  });

  it("shows the reading under way, then drops a reading made stale by an edit of the address", async () => {
    let answer: ((r: PluginSourceProbeResult) => void) | undefined;
    handlers.set("plugin.sourceProbe", () => new Promise((resolve) => { answer = resolve; }));
    const host = open();
    type(host, '[data-field="source-address"]', URL_ADDRESS);
    leave(host, '[data-field="source-address"]');
    await vi.waitFor(() => { expect(q(host, '[data-part="fingerprint"]').dataset.probe).toBe("reading"); });
    expect(text(host, '[data-part="fingerprint"]')).toBe(sx("add.fpReading"));

    type(host, '[data-field="source-address"]', `${URL_ADDRESS}/other`);
    answer?.(probed());
    await vi.waitFor(() => { expect(q(host, '[data-part="fingerprint"]').dataset.probe).toBe("idle"); });
    expect(submit(host).disabled).toBe(true);
    expect(submit(host).title).toBe(sx("add.readFirst"));
  });

  it("says why the root could not be read and reads it again on Read it again", async () => {
    handlers.set("plugin.sourceProbe", () => { throw refused({ reason: "source-unreachable", message: "timed out" }); });
    const host = open();
    type(host, '[data-field="source-address"]', URL_ADDRESS);
    leave(host, '[data-field="source-address"]');
    await vi.waitFor(() => { expect(text(host, '[data-error="probe"]')).toBe(sx("add.fpFailed", { message: "timed out" })); });
    expect(submit(host).disabled).toBe(true);

    handlers.set("plugin.sourceProbe", () => probed());
    q(host, '[data-action="source-probe-retry"]').click();
    await vi.waitFor(() => { expect(q(host, '[data-part="fingerprint"]').dataset.probe).toBe("read"); });
    expect(sent("plugin.sourceProbe")).toHaveLength(2);
  });

  it.each(["unreachable", "expired", "untrusted"] as const)("shows a root with the problem %s and still lets it be added", async (problem) => {
    handlers.set("plugin.sourceProbe", () => probed({ problem, message: "why" }));
    const host = open();
    await readRoot(host);
    expect(text(host, '[data-part="probe-problem"]')).toBe(sx(`add.fpProblem.${problem}`, { message: "why" }));
    expect(host.querySelector('[data-part="plugin-count"]')).toBeNull();
    expect(submit(host).disabled).toBe(false);
  });

  it("locks the badge to the catalogue's when its root grants one", async () => {
    handlers.set("plugin.sourceProbe", () => probed({ badge: "Papote" }));
    const host = open();
    await readRoot(host);
    expect(text(host, '[data-part="badge-locked"]')).toContain("Papote");
    expect(host.querySelector('[data-field="source-badge"]')).toBeNull();
    expect(text(host, '[data-part="root-grants"]')).toContain("Papote");
    expect(host.querySelector("#add-badge-h")).toBeNull();
  });
});

describe("the badge and the channel", () => {
  it("previews a valid badge and refuses one with a control character under the field", async () => {
    const host = open();
    await readRoot(host);
    type(host, '[data-field="source-badge"]', "Globex");
    expect(text(host, '[data-part="badge-preview"]')).toContain("Globex");

    type(host, '[data-field="source-badge"]', "Glo\u0001bex");
    expect(host.querySelector('[data-part="badge-preview"]')).toBeNull();
    expect(text(host, '[data-error="badge"]')).toBe(sx("edit.control"));
    expect(submit(host).disabled).toBe(true);
    expect(submit(host).title).toBe(sx("add.fixFirst"));
  });

  it("sends the channel and the badge typed", async () => {
    const host = open();
    await readRoot(host);
    type(host, '[data-field="source-badge"]', " Globex ");
    choose(host, '[data-field="source-channel"]', "beta");
    submit(host).click();
    await vi.waitFor(() => { expect(onAdded).toHaveBeenCalledWith(added); });
    expect(sent("plugin.sourceAdd")).toEqual([{
      kind: "company-copy", name: "Globex plugins", address: URL_ADDRESS, rootFingerprint: FP, channel: "beta", badge: "Globex",
    }]);
  });
});

describe("pressing Add", () => {
  it("sends the root's fingerprint with the name and address and hands the new source on", async () => {
    const host = open();
    await readRoot(host);
    submit(host).click();
    await vi.waitFor(() => { expect(onAdded).toHaveBeenCalledWith(added); });
    expect(sent("plugin.sourceAdd")).toEqual([{
      kind: "company-copy", name: "Globex plugins", address: URL_ADDRESS, rootFingerprint: FP, channel: "stable",
    }]);
  });

  it("is on while Add is sent: the fields and buttons are off and the button says Addingâ€¦", async () => {
    let finish: ((v: SourceView) => void) | undefined;
    handlers.set("plugin.sourceAdd", () => new Promise((resolve) => { finish = resolve; }));
    const host = open();
    await readRoot(host);
    submit(host).click();
    await vi.waitFor(() => { expect(submit(host).textContent).toBe(sx("add.adding")); });
    expect(submit(host).getAttribute("aria-busy")).toBe("true");
    expect(q<HTMLButtonElement>(host, '[data-action="source-add-cancel"]').disabled).toBe(true);
    expect(q<HTMLInputElement>(host, '[data-field="source-address"]').disabled).toBe(true);
    // A second press while it is sent is ignored.
    q<HTMLFormElement>(host, "form").requestSubmit();
    expect(sent("plugin.sourceAdd")).toHaveLength(1);
    finish?.(added);
    await vi.waitFor(() => { expect(onAdded).toHaveBeenCalledOnce(); });
  });

  it("shows another failure at the foot of the form, and lets Add be pressed again", async () => {
    handlers.set("plugin.sourceAdd", () => { throw new Error("disk full"); });
    const host = open();
    await readRoot(host);
    submit(host).click();
    await vi.waitFor(() => { expect(text(host, '[data-error="form"]')).toBe(sx("add.failed", { message: "disk full" })); });
    expect(onAdded).not.toHaveBeenCalled();
    expect(submit(host).disabled).toBe(false);
  });

  it("names the source that already reads the address, under the address, until it is edited", async () => {
    handlers.set("plugin.sourceAdd", () => { throw refused({ reason: "duplicate", id: "acme" }); });
    const host = open();
    await readRoot(host);
    submit(host).click();
    await vi.waitFor(() => { expect(text(host, '[data-error="address"]')).toBe(sx("add.duplicate", { name: "acme" })); });
    expect(submit(host).disabled).toBe(true);

    type(host, '[data-field="source-address"]', `${URL_ADDRESS}/v2`);
    expect(host.querySelector('[data-error="address"]')).toBeNull();
  });

  it("shows a reserved name under the name", async () => {
    handlers.set("plugin.sourceAdd", () => { throw refused({ reason: "name-reserved", name: "Papote" }); });
    const host = open();
    await readRoot(host);
    submit(host).click();
    await vi.waitFor(() => { expect(text(host, '[data-error="name"]')).toBe(sx("edit.reserved", { name: "Papote" })); });
    expect(q(host, '[data-field="source-name"]').getAttribute("aria-invalid")).toBe("true");
  });

  it("shows a refused built-in source at the foot", async () => {
    handlers.set("plugin.sourceAdd", () => { throw refused({ reason: "built-in", id: "papote" }); });
    const host = open();
    await readRoot(host);
    submit(host).click();
    await vi.waitFor(() => { expect(text(host, '[data-error="form"]')).toBe(sx("err.built-in")); });
  });

  it("reads the root again and says it changed when the server saw another one", async () => {
    handlers.set("plugin.sourceAdd", () => { throw refused({ reason: "root-changed", fingerprint: "ffff" }); });
    const host = open();
    await readRoot(host);
    handlers.set("plugin.sourceProbe", () => probed({ fingerprint: "aaaa bbbb" }));
    submit(host).click();
    await vi.waitFor(() => { expect(text(host, '[data-error="root-changed"]')).toBe(sx("add.fpChanged")); });
    expect(text(host, '[data-part="fingerprint-value"]')).toBe("aaaa bbbb");
    expect(sent("plugin.sourceProbe")).toHaveLength(2);
  });
});

describe("the confirmation of a new badge", () => {
  async function confirmation(): Promise<HTMLElement> {
    handlers.set("plugin.sourceAdd", (p) => {
      if (p.confirmBadge === true) return added;
      throw refused({ reason: "badge-needs-confirmation", badge: "Globex" });
    });
    const host = open();
    await readRoot(host);
    type(host, '[data-field="source-badge"]', "Globex");
    submit(host).click();
    await vi.waitFor(() => { expect(host.querySelector('[data-part="badge-confirm"]')).not.toBeNull(); });
    return host;
  }

  it("asks before showing a badge, with the root's fingerprint, and moves the focus to Not now", async () => {
    const host = await confirmation();
    expect(text(host, "#src-confirm-h")).toContain("Globex");
    expect(text(host, "#src-confirm-d")).toContain("9d42");
    expect(document.activeElement).toBe(q(host, '[data-action="badge-not-now"]'));
    expect(q(host, '[data-action="badge-trust"]').textContent).toBe(sx("add.trustAdd"));
  });

  it("sends Add again with confirmBadge on Trust and add", async () => {
    const host = await confirmation();
    q(host, '[data-action="badge-trust"]').click();
    await vi.waitFor(() => { expect(onAdded).toHaveBeenCalledWith(added); });
    const calls = sent("plugin.sourceAdd");
    expect(calls).toHaveLength(2);
    expect(calls[0]).not.toHaveProperty("confirmBadge");
    expect(calls[1]).toMatchObject({ badge: "Globex", confirmBadge: true });
  });

  it("closes the box and gives the focus back to Add on Not now, sending nothing more", async () => {
    const host = await confirmation();
    q(host, '[data-action="badge-not-now"]').click();
    expect(host.querySelector('[data-part="badge-confirm"]')).toBeNull();
    expect(document.activeElement).toBe(submit(host));
    expect(sent("plugin.sourceAdd")).toHaveLength(1);
  });

  it("closes the box when the badge is edited", async () => {
    const host = await confirmation();
    type(host, '[data-field="source-badge"]', "Globex Inc");
    expect(host.querySelector('[data-part="badge-confirm"]')).toBeNull();
  });

  it("shows a badge the server refuses under the badge field", async () => {
    handlers.set("plugin.sourceAdd", () => { throw refused({ reason: "badge-not-allowed", badge: "Globex" }); });
    const host = open();
    await readRoot(host);
    type(host, '[data-field="source-badge"]', "Globex");
    submit(host).click();
    await vi.waitFor(() => { expect(text(host, '[data-error="badge"]')).toBe(sx("err.badge-not-allowed", { badge: "Globex" })); });
  });
});


