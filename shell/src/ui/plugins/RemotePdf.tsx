// `ui-pdf` of a view (packages/plugin/src/pdf.ts): a PDF document that the shell reads itself in
// slices through the view's own plugin's handler `source` (`rt.callBackend`, the relay a view's
// `call` and `ui-image` use, so only its own plugin is reached; plugins/pdfData.ts checks each
// slice), again when `rev` changes. No bytes cross the worker. pdf.js (pdfEngine.ts, loaded on
// first use) opens the bytes and PdfPages.tsx draws the pages. A new `rev` of the same handler and
// args keeps the document shown until the new one is open; other args clear it at once. A quiet
// line while it comes; a short one in its place when it cannot be shown, and the view gets
// `error`; `load` carries the page count of each document opened.

import { pdfPropsProblem } from "@papote/plugin";
import { Match, Switch, batch, createEffect, createMemo, createSignal, on, onCleanup, untrack } from "solid-js";
import { textOf } from "../../plugins/components";
import { fetchPdf, type PdfCall } from "../../plugins/pdfData";
import type { PdfDocument } from "./pdfEngine";
import { PdfPages } from "./PdfPages";
import { PDF_BOX, PDF_NOTE, pdt } from "./pdfLook";
import { bind, keepOf, type Part } from "./remoteCtx";

type Failure = { code: string; message: string };

/** Marks a request key that is a props problem rather than a fetch. */
const PROBLEM = "!";

/** pdf.js, loaded when the first document comes. */
const loadEngine = () => import("./pdfEngine");

export const RemotePdf: Part = (props) => {
  const id = () => props.node.id;
  const emit = (name: string, payload: unknown) => { props.ctx.rt.event(id(), name, payload); };
  const label = () => textOf(props.node.props.label);

  // What to read, as one string: the handler, its args and `rev`, or why the props cannot. A view
  // that sets the same props again (or changes the label) reads nothing new.
  const request = createMemo(() => {
    const p = props.node.props;
    const problem = pdfPropsProblem(p);
    if (problem !== null) return PROBLEM + problem;
    return JSON.stringify([p.source, p.args ?? {}, p.rev ?? null]);
  });

  const [doc, setDoc] = createSignal<PdfDocument | null>(null);
  const [failure, setFailure] = createSignal<Failure | null>(null);
  const phase = () => {
    if (failure()) return "failed";
    return doc() ? "ready" : "loading";
  };
  /** The handler and args the document shown came from: a new `rev` of them keeps it until the next one is open. */
  let shownPlace: string | null = null;

  /** Shows `next` (or nothing), then ends the document it replaces. */
  const show = (next: PdfDocument | null) => {
    const old = untrack(doc);
    setDoc(next);
    if (old && old !== next) old.destroy();
  };
  const fail = (code: string, message: string) => {
    batch(() => {
      show(null);
      setFailure({ code, message });
    });
    shownPlace = null;
    emit("error", { code, message });
  };
  onCleanup(() => { show(null); });

  /** Reads, then opens, the document; nothing more once `signal` aborts (a new request, the view gone). */
  const open = async (call: PdfCall, source: string, args: Record<string, unknown>, signal: AbortSignal) => {
    const stopped = () => signal.aborted;
    const read = await fetchPdf(call, source, args, { signal });
    if (read === null || stopped()) return;
    if (!read.ok) {
      fail(read.code, read.message);
      return;
    }
    let engine: Awaited<ReturnType<typeof loadEngine>>;
    try {
      engine = await loadEngine();
    } catch {
      if (!stopped()) fail("decode", "The PDF reader could not be loaded.");
      return;
    }
    if (stopped()) return;
    const opened = await engine.openPdf(read.bytes);
    if (stopped()) {
      if (opened.ok) opened.doc.destroy();
    } else if (!opened.ok) {
      fail(opened.code, opened.message);
    } else {
      show(opened.doc);
      emit("load", { pages: opened.doc.pages });
    }
  };

  createEffect(on(request, (key) => {
    if (key.startsWith(PROBLEM)) {
      fail("bad-props", key.slice(PROBLEM.length));
      return;
    }
    const [source, args] = JSON.parse(key) as [string, Record<string, unknown>, unknown];
    const place = JSON.stringify([source, args]);
    setFailure(null);
    if (place !== shownPlace) {
      show(null);
      shownPlace = place;
    }
    const reading = new AbortController();
    onCleanup(() => { reading.abort(); });
    const rt = props.ctx.rt;
    void open((handler, a) => rt.callBackend(handler, a), source, args, reading.signal);
  }));

  return (
    <div ref={(el) => { bind(el, id(), props.ctx); }} class={PDF_BOX} data-node={id()} data-phase={phase()}>
      <Switch fallback={<output class={PDF_NOTE}>{pdt("loading")}</output>}>
        <Match when={failure()}>
          {(f) => <p class={PDF_NOTE} role="note">{pdt("failed", { label: label() || "The document", message: f().message })}</p>}
        </Match>
        <Match when={doc()}>{(d) => <PdfPages doc={d()} label={label()} keep={keepOf(props.node)} />}</Match>
      </Switch>
    </div>
  );
};
