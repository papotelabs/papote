// Mounting the editor's widgets in jsdom, as a plugin view places them: a node of a store, a fake
// runtime (the backend answering from a table, the events recorded, the commands registered) and
// the stubs CodeMirror needs where jsdom lays nothing out. Used by the editor's render tests.

import { EditorView } from "@codemirror/view";
import { createComponent } from "solid-js";
import { createStore } from "solid-js/store";
import { render } from "solid-js/web";
import { vi } from "vitest";
import type { EditorDocument } from "../src/editor/document";
import { closeDocument, docKey, findDocument } from "../src/editor/session";
import type { ElementNode } from "../src/plugins/tree";
import type { Ctx, Part } from "../src/ui/plugins/remoteCtx";

export type Answer = (args: Record<string, unknown>) => unknown;

/** CodeMirror measures through Range rects and observes sizes, which jsdom lacks. */
export function stubLayout(): void {
  Range.prototype.getClientRects = () => [] as unknown as DOMRectList;
  Range.prototype.getBoundingClientRect = () => new DOMRect(0, 0, 0, 0);
  vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } unobserve(): void { /* none */ } disconnect(): void { /* none */ } });
}

/** Lets promises and zero timers run. */
export const flush = async (): Promise<void> => { for (let i = 0; i < 8; i++) await new Promise((r) => setTimeout(r, 0)); };

export interface Mounted {
  host: HTMLElement;
  /** The events the widget sent, by name and payload. */
  events: [string, unknown][];
  command: (name: string, args?: Record<string, unknown>) => void;
  /** Takes the node away (its tab closed); its documents stay in the store. */
  unmount: () => void;
}

const unmounts: (() => void)[] = [];
const keys = new Set<string>();

/** Unmounts every node and drops every document the mounts named: call after each test. */
export function cleanMounts(): void {
  for (const u of unmounts.splice(0)) u();
  for (const k of keys) closeDocument(k);
  keys.clear();
  document.body.innerHTML = "";
}

/** Draws `part` for an element node `tag` with `props`, the backend answering from `answers`. */
export function mountPart(part: Part, tag: string, props: Record<string, unknown>, answers: Record<string, Answer>, root?: HTMLElement): Mounted {
  const host = document.createElement("div");
  (root ?? document.body).append(host);
  const events: [string, unknown][] = [];
  let target: ((name: string, args: Record<string, unknown>) => boolean) | null = null;
  const [node] = createStore<ElementNode>({ id: "n1", kind: "element", tag, props, events: [], children: [] });
  const rt = {
    event: (_node: string, name: string, payload: unknown) => { events.push([name, payload]); },
    callBackend: (handler: string, args: Record<string, unknown>) => {
      const answer = answers[handler];
      return answer ? Promise.resolve(answer(args)) : Promise.reject(new Error(`no ${handler}`));
    },
    registerTarget: (_id: string, fn: (name: string, args: Record<string, unknown>) => boolean) => { target = fn; return () => { target = null; }; },
    tree: { listens: () => false },
  };
  const ctx = { rt, root: () => root ?? host, workspace: "w", plugin: "p", headingOffset: 0, el: () => undefined, setEl: () => undefined, domId: "x", view: "v" } as unknown as Ctx;
  let dispose: (() => void) | null = render(() => createComponent(part, { node, ctx }), host);
  const unmount = () => { dispose?.(); dispose = null; };
  unmounts.push(unmount);
  return { host, events, command: (name, args = {}) => { target?.(name, args); }, unmount };
}

/** A document of the store by the `doc` id a node names (workspace `w`, plugin `p`); kept until cleanMounts. */
export function storedDoc(docId: string): EditorDocument {
  const key = docKey("w", "p", docId);
  keys.add(key);
  const d = findDocument(key);
  if (!d) throw new Error(`no document ${docId}`);
  return d;
}

/** Notes a document id the test opens, so cleanMounts drops it. */
export function keepTrack(docId: string): void {
  keys.add(docKey("w", "p", docId));
}

/** The CodeMirror views drawn under `host`, in order. */
export function viewsIn(host: HTMLElement): EditorView[] {
  return Array.from(host.querySelectorAll(".cm-editor")).flatMap((el) => {
    const v = el instanceof HTMLElement ? EditorView.findFromDOM(el) : null;
    return v ? [v] : [];
  });
}

/** The one CodeMirror view under `host`. */
export function viewIn(host: HTMLElement): EditorView {
  const v = viewsIn(host)[0];
  if (!v) throw new Error("no view");
  return v;
}

/** The names of the events sent. */
export const names = (events: [string, unknown][]): string[] => events.map(([n]) => n);
