// The Mammouth plugin's panel for the Dashboard (`dashboard.panel` `status`, titled Mammouth): the
// provider's state, whether a key was found and where, how many models it offers and its default
// model (the balanced tier's), in a view the Dashboard hosts in a `ui-slot`. It draws only its
// content (the Dashboard draws the frame and the title) and never sees the layout. One column
// stacks the facts; two or more set them in a key-value list beside the state. A missing key
// says where to set it; a key Mammouth refused, where to replace it and to make a new one. `config` is not read: the panel has no setting. Read on start and every
// minute while shown (what the core holds: no network, no Detect). Bundled into dist/views/panel.js.

import { ROOT_ID, el, insert, onContext, onEnvironmentChange, onInit, poller, remove, send, type ElementNode, type MutationRecord } from "@papote/plugin/view";
import type { ProviderPluginStatus } from "../shared/types.ts";
import { Region, TAB, failure, inOrder, keyBadge, keyLine, loading, readStatus, small, stateBadge, type Source } from "./draw.ts";
import { columnsOf, defaultModel, modelLabel } from "./model.ts";
import { strings, type Strings } from "./strings.ts";

const EVERY_MS = 60_000;

let s: Strings = strings("en");
let columns = 1;
let status: Source<ProviderPluginStatus> = { state: "loading" };
let page: { root: ElementNode; box: Region } | null = null;

const narrow = () => columns <= 1;

function facts(st: ProviderPluginStatus): ElementNode {
  const model = defaultModel(st);
  const fact = (label: string, value: string, mono = false) => el("ui-kv-item", { label, ...(mono ? { mono } : {}) }, [value]);
  const named = model === null ? null : modelLabel(st, model);
  return el("ui-kv", { label: s.t("title"), layout: narrow() ? "stacked" : "inline" }, [
    fact(s.t("modelCount"), s.plural("models", st.models.length)),
    model === null || named === null ? fact(s.t("defaultModel"), s.t("none")) : fact(s.t("defaultModel"), named, named === model),
  ]);
}

function body(): ElementNode {
  if (status.state === "loading") return loading(s);
  if (status.state === "failed") return failure(s.t("failed", { reason: status.reason }));
  const st = status.value;
  const parts: ElementNode[] = [el("ui-row", { gap: 2, wrap: true }, [stateBadge(st, s), keyBadge(st, s)])];
  const pointer = keyLine(st, s);
  if (pointer) parts.push(pointer);
  parts.push(facts(st));
  if (st.detectedAt !== null && !narrow()) parts.push(small(s.t("detected", { age: s.ago(st.detectedAt, Date.now()) })));
  return el("ui-stack", { gap: 2 }, parts);
}

function build(): NonNullable<typeof page> {
  const box = new Region({});
  const open = el("ui-link", { href: TAB }, [s.t("openTab")]);
  return { root: el("ui-stack", { gap: 3 }, [box.node, open]), box };
}

const drawBox = (): MutationRecord[] => (page ? page.box.fill(body()) : []);

/** Draws the whole panel again (a new width or locale). */
function redraw(): void {
  const out: MutationRecord[] = page ? [remove(ROOT_ID, 0)] : [];
  page = build();
  out.push(insert(ROOT_ID, 0, page.root), ...drawBox());
  send(...out);
}

const take = inOrder((v: Source<ProviderPluginStatus>) => {
  status = v;
  send(...drawBox());
});

onContext((context) => {
  const next = columnsOf(context);
  if (next === columns) return;
  columns = next;
  redraw();
});

onEnvironmentChange(({ locale }, changed) => {
  if (!changed.includes("locale")) return;
  s = strings(locale);
  redraw();
});

onInit(async (context, init) => {
  s = strings(init.locale);
  columns = columnsOf(context);
  redraw();
  poller<void>({
    read: () => take(readStatus(false)),
    onAnswer: () => undefined,
    onError: (e) => { console.error("mammouth: the read failed", e); },
    everyMs: EVERY_MS,
    readOnStart: false,
  }).start();
  await take(readStatus(false));
});
