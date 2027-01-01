// @vitest-environment jsdom
// Marketplace › Advanced's source forms and the avatar maker, left open (sourceAddKept.ts,
// avatarMakerKept.ts): Add a source comes back as typed, its address read again, until cancelled;
// a source's Edit dialog keeps what was typed for that source only; the maker comes back open on
// the figure left in it and forgets it when cancelled; a kept figure is read back only when valid.

import type { SourceView } from "@bindings/SourceView";
import type { Workspace } from "@bindings/Workspace";
import { createComponent, type JSX } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";

type Handler = (params: Record<string, unknown>) => unknown;
const handlers = vi.hoisted(() => new Map<string, Handler>());
const request = vi.hoisted(() => vi.fn((method: string, params: Record<string, unknown>) => {
  const h = handlers.get(method);
  return h ? Promise.resolve().then(() => h(params)) : new Promise(() => undefined);
}));
vi.mock("../src/state/client", async (importOriginal) => {
  const real = await importOriginal<typeof import("../src/state/client")>();
  Object.assign(real.connection, { request });
  return real;
});
vi.mock("../src/state/experimental", async (importOriginal) => ({ ...(await importOriginal<object>()), remoteOn: () => true }));
vi.mock("../src/ui/InvestigateButton", () => ({ InvestigateError: () => null }));

import { flushPending } from "../src/state/keptCells";
import { resetHeldFields } from "../src/ui/settings/formDrafts";
import { AvatarCard } from "../src/ui/settings/AvatarCard";
import { makerDrafts, readMakerDraft } from "../src/ui/settings/avatarMakerKept";
import { SourceAddForm } from "../src/ui/settings/SourceAddForm";
import { sourceAddDraft, sourceEditDraft } from "../src/ui/settings/sourceAddKept";
import { SourceEditDialog } from "../src/ui/settings/SourceEditDialog";
import { placesOfFigure } from "../src/ui/brand/avatarBoard";
import { resetKept } from "./keptReset";

let dispose: (() => void) | undefined;
beforeAll(() => {
  vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } disconnect(): void { /* none */ } });
  if (typeof HTMLDialogElement.prototype.showModal !== "function") {
    HTMLDialogElement.prototype.showModal = function showModal(this: HTMLDialogElement) { this.open = true; };
    HTMLDialogElement.prototype.close = function close(this: HTMLDialogElement) { this.open = false; };
  }
});
const unmount = () => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; };
afterEach(() => { unmount(); handlers.clear(); request.mockClear(); resetKept(); });

function mount(draw: () => JSX.Element): void {
  unmount();
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(draw, host);
}
// eslint-disable-next-line @typescript-eslint/no-unnecessary-type-parameters -- the caller names the element it expects
const el = <T extends HTMLElement>(sel: string) => document.querySelector<T>(sel);
function type(sel: string, value: string): void {
  const input = el<HTMLInputElement>(sel);
  if (input === null) throw new Error(`missing ${sel}`);
  input.value = value;
  input.dispatchEvent(new InputEvent("input", { bubbles: true }));
}

describe("Add a source", () => {
  it("comes back as typed, its root read again, until cancelled", () => {
    const onClose = vi.fn();
    mount(() => createComponent(SourceAddForm, { onClose, onAdded: () => undefined }));
    type('[data-field="source-address"]', "https://plugins.example/papote");
    type('[data-field="source-name"]', "Example plugins");
    mount(() => createComponent(SourceAddForm, { onClose, onAdded: () => undefined }));
    expect(el<HTMLInputElement>('[data-field="source-address"]')?.value).toBe("https://plugins.example/papote");
    expect(el<HTMLInputElement>('[data-field="source-name"]')?.value).toBe("Example plugins");
    expect(request.mock.calls.some(([m]) => m === "plugin.sourceProbe")).toBe(true);
    sourceAddDraft.clear();
    mount(() => createComponent(SourceAddForm, { onClose, onAdded: () => undefined }));
    expect(el<HTMLInputElement>('[data-field="source-name"]')?.value).toBe("");
  });

  it("never keeps an address with a password or a query in it, nor the one kept before it", () => {
    const stored = (text: string) => Object.entries(localStorage).some(([k, v]) => k.includes(text) || String(v).includes(text));
    const draw = () => { mount(() => createComponent(SourceAddForm, { onClose: () => undefined, onAdded: () => undefined })); };
    draw();
    type('[data-field="source-name"]', "Example plugins");
    type('[data-field="source-address"]', "https://plugins.example/papote");
    flushPending();
    expect(stored("plugins.example")).toBe(true);
    for (const parts of [["https://me:", "@plugins.example/papote"], ["https://plugins.example/papote?token=", ""]]) {
      const marker = ["kept", "marker", String(Math.random()).slice(2)].join("-");
      type('[data-field="source-address"]', [parts[0], marker, parts[1]].join(""));
      flushPending();
      expect(stored(marker)).toBe(false);
      expect(stored("plugins.example")).toBe(false);
    }
    resetHeldFields();
    draw();
    expect(el<HTMLInputElement>('[data-field="source-name"]')?.value).toBe("Example plugins");
    expect(el<HTMLInputElement>('[data-field="source-address"]')?.value).toBe("");
  });
});

describe("a source's Edit dialog", () => {
  const view = (id: string, name: string) => ({ id, name, kind: "company-copy", badge: null, rootFingerprint: null }) as unknown as SourceView;
  it("keeps what was typed for its source only, and forgets it when closed", () => {
    mount(() => createComponent(SourceEditDialog, { view: view("acme", "Acme"), onClose: () => undefined }));
    type("#src-edit-name", "Acme, renamed");
    expect(sourceEditDraft.get("source")).toBe("acme");
    mount(() => createComponent(SourceEditDialog, { view: view("globex", "Globex"), onClose: () => undefined }));
    expect(el<HTMLInputElement>("#src-edit-name")?.value).toBe("Globex");
    mount(() => createComponent(SourceEditDialog, { view: view("acme", "Acme"), onClose: () => undefined }));
    expect(el<HTMLInputElement>("#src-edit-name")?.value).toBe("Acme, renamed");
    el('[data-action="source-edit-cancel"]')?.click();
    expect(sourceEditDraft.held()).toBe(false);
  });
});

describe("the avatar maker", () => {
  const workspace = { slug: "dev", name: "Dev", avatar: null } as unknown as Workspace;
  const figure = { places: placesOfFigure("square").map((p) => ({ ...p })), colouring: "papote" as const };
  it("comes back open on the figure left in it, and forgets it when cancelled", () => {
    makerDrafts.set("dev", figure);
    mount(() => createComponent(AvatarCard, { workspace }));
    expect(el<HTMLDialogElement>('[data-dialog="avatar-maker"]')?.open).toBe(true);
    el('[data-action="cancel-avatar-maker"]')?.click();
    expect(makerDrafts.get("dev")).toBeNull();
    expect(el<HTMLDialogElement>('[data-dialog="avatar-maker"]')?.open ?? false).toBe(false);
  });
  it("reads a figure back only when it is seven pieces in a colouring offered", () => {
    expect(readMakerDraft(figure)?.places).toHaveLength(7);
    expect(readMakerDraft({ ...figure, colouring: "nope" })).toBeUndefined();
    expect(readMakerDraft({ ...figure, places: figure.places.slice(1) })).toBeUndefined();
    expect(readMakerDraft({ ...figure, places: [...figure.places.slice(1), { x: Number.NaN, y: 0, angle: 0, mirrored: false }] })).toBeUndefined();
  });
});
