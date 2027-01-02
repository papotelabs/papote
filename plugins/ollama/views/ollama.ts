// The Ollama tab (`shell.tab` `ollama`, mockups 1 to 5 in .papote/mockups/ollama): whether the
// Ollama server on this computer runs and who started it, Start and Stop, the download under way,
// the models with Load, Unload, Update and Delete, and Add model. One read of the backend's
// `state.read` draws the page; it comes again every 30 s while the tab is shown, at once on
// Refresh and after each action, and when the backend's timer says something changed (the
// `changed`, `download` and `failed` events). Bundled into dist/views/ollama.js.

import { askedAgain, section, sentence } from "@papote/plugin/provider";
import { LiveProp, ROOT_ID, el, fail, insert, onEnvironmentChange, onInit, onViewEvent, remove, send, type ElementNode, type MutationRecord, type Poller, type ToolbarItem } from "@papote/plugin/view";
import { downloadOf, isFailedEvent, type Download, type LocalModel, type OllamaState } from "../shared/types.ts";
import { Actions } from "./actions.ts";
import { AddModel } from "./addModel.ts";
import { Region, failedPart, loading, partPlace, readPart, readState, serverProblem, small, startReading, type Part, type Source } from "./draw.ts";
import { rowState, totalBytes } from "./model.ts";
import { deleteConfirm, modelsTable, rowMenu } from "./models.ts";
import { downloadPanel, notRunning, outsideNotice } from "./places.ts";
import { strings, type Strings } from "./strings.ts";

let s: Strings = strings("en");
let source: Source = { state: "loading" };
let refreshing = false;
let poll: Poller | null = null;
let page: ReturnType<typeof build> | null = null;
/** The download as the backend's events last told it, fresher than the last read. */
let download: Download | null = null;
/** How many times the download was told: a read sent before the last telling is older than it. */
let toldTurn = 0;
/** The telling each read was sent after. */
const readTurns = new WeakMap<Source, number>();
/** The ended download the person dismissed. */
let dismissed: string | null = null;
/** Which overlay shows now: a close sent by an older one does not close a newer one. */
let overlayTurn = 0;
/** The Add model dialog while it is open: its Download follows the download's state. */
let addDialog: AddModel | null = null;

const acts = new Actions({
  strings: () => s,
  redraw: () => { send(...drawSource()); },
  refresh: () => { void poll?.now(); },
  downloaded: (d) => { told(d); },
});

const ok = (): OllamaState | null => (source.state === "ok" ? source.value : null);

function build() {
  const toolbar = el("ui-page-toolbar", { label: s.t("actions"), overflowLabel: s.t("moreActions"), items: [] }, [], { press: ({ key }) => { pressed(key); } });
  const header = el("ui-page-header", { title: s.t("title"), icon: "cpu" }, [toolbar]);
  const notice = new Region({});
  const downloadBox = new Region({});
  const body = new Region({ gap: 3 });
  const overlay = new Region({});
  const root = el("ui-stack", { gap: 0 }, [header, el("ui-stack", { gap: 3, pad: 3 }, [notice.node, downloadBox.node, body.node]), overlay.node]);
  return { root, notice, downloadBox, body, overlay, badge: new LiveProp(header, "badge"), meta: new LiveProp(header, "meta"), items: new LiveProp(toolbar, "items") };
}

function pressed(key: string): void {
  if (key === "refresh") void refreshNow();
  else if (key === "stop") void acts.stop();
  else if (key === "add") openAdd();
}

/** The header's badge: Running, Starting, Not running, Blocked, Not Ollama. */
function badgeOf(st: OllamaState) {
  if (st.server === "up") return { label: s.t("up"), tone: "success" as const };
  if (st.starting) return { label: s.t("starting"), tone: "primary" as const };
  if (st.server === "down") return { label: s.t("down") };
  if (st.server === "refused") return { label: s.t("refused"), tone: "danger" as const };
  return { label: s.t("notOllama"), tone: "warning" as const };
}

/** `http://127.0.0.1:11434 · version 0.5.7 · started from this workspace at 09:12 · updated 09:41`. */
function metaOf(st: OllamaState): string {
  const parts = [st.server === "up" ? s.t("metaUp", { url: st.url, version: st.version ?? s.t("unknown") }) : st.server === "down" ? s.t("metaDown", { url: st.url }) : s.t("metaOther", { url: st.url })];
  if (st.origin === "papote" && st.startedAt !== null) parts.push(s.t("byPapote", { time: s.time(st.startedAt) }));
  else if (st.origin === "outside" && st.server === "up") parts.push(s.t("outside"));
  parts.push(s.t("updated", { time: s.time(st.readAt) }));
  return parts.join(" · ");
}

function itemsOf(st: OllamaState | null): ToolbarItem[] {
  const up = st?.server === "up";
  const items: ToolbarItem[] = [{ key: "refresh", label: s.t("refresh"), icon: "refresh-cw", ...(refreshing ? { disabled: true } : {}) }];
  // Stop only for the Ollama this workspace started: runs are per workspace, and one started
  // elsewhere (another workspace included) is not stopped from here.
  if (up && st.origin === "papote") items.push({ key: "stop", label: s.t(acts.isBusy("stop") ? "stopping" : "stop"), icon: "square", ...(acts.isBusy("stop") ? { disabled: true } : {}) });
  items.push({ key: "add", label: s.t("addModel"), icon: "plus", tone: "primary", ...(up ? {} : { disabled: true }) });
  return items;
}

/** Where the read of `part` is told; Retry reads Ollama again. */
const place = (part: Part) => partPlace(s, part, () => { void poll?.now(); });

/** The download to show: under way, or done or cancelled and not dismissed. */
function shownDownload(): Download | null {
  const d = download ?? ok()?.download ?? null;
  if (!d) return null;
  if (d.state === "running") return d;
  // A failure was told in the bell; one done or cancelled stays until dismissed.
  return d.state !== "failed" && dismissed !== endKey(d) ? d : null;
}

const endKey = (d: Download) => `${d.model}:${String(d.update)}:${d.state}`;

function drawDownload(): MutationRecord[] {
  if (!page) return [];
  const d = shownDownload();
  if (!d) return page.downloadBox.fill(null);
  const dismiss = () => {
    dismissed = endKey(d);
    send(...drawDownload());
  };
  return page.downloadBox.showDrawn([d.model, d.state], downloadPanel(s, acts, dismiss), d);
}

const menus = {
  open: (m: LocalModel, anchor: ElementNode) => {
    const turn = ++overlayTurn;
    const close = () => { if (turn === overlayTurn) closeOverlay(); };
    const st = ok();
    send(...(page?.overlay.fill(rowMenu(m, anchor, s, {
      downloading: shownDownload()?.state === "running",
      update: () => { closeOverlay(); void acts.download(m.name, true); },
      remove: () => { if (st) confirmDelete(m, st); },
      close,
    })) ?? []));
  },
};

function closeOverlay(): void {
  overlayTurn += 1;
  addDialog = null;
  send(...(page?.overlay.fill(null) ?? []));
}

function confirmDelete(m: LocalModel, st: OllamaState): void {
  const turn = ++overlayTurn;
  const loaded = rowState(m.name, st).state === "loaded";
  send(...(page?.overlay.fill(deleteConfirm(m, loaded, s, {
    busy: false,
    confirm: () => { closeOverlay(); void acts.remove(m.name); },
    close: () => { if (turn === overlayTurn) closeOverlay(); },
  })) ?? []));
}

function openAdd(): void {
  const st = ok();
  if (!page || st?.server !== "up") return;
  const turn = ++overlayTurn;
  const dialog = new AddModel({
    s, local: st.models ?? [], acts,
    downloading: () => shownDownload()?.state === "running",
    close: () => { if (turn === overlayTurn) closeOverlay(); },
  });
  addDialog = dialog;
  send(...page.overlay.fill(dialog.node), ...dialog.first());
}

/** The open dialog's Download, held or not as the download now stands. */
const dialogSummary = (): MutationRecord[] => addDialog?.drawSummary() ?? [];

/** The models, or what stands in their place. */
function drawModels(st: OllamaState): ElementNode {
  if (st.models === null) return failedPart(place("models"), s.t("modelsFailed", { reason: st.modelsError ?? s.t("unknown") }));
  readPart(place("models"));
  const parts: ElementNode[] = [];
  if (st.running === null) parts.push(failedPart(place("running"), s.t("runningFailed", { reason: st.runningError ?? s.t("unknown") })));
  else readPart(place("running"));
  if (st.models.length === 0) {
    parts.push(el("ui-empty", { title: s.t("noModels"), text: s.t("noModelsText"), icon: "package", compact: true }, [
      el("ui-button", { icon: "plus" }, [s.t("addModel")], { press: openAdd }),
    ]));
  } else {
    parts.push(modelsTable(st, st.models, s, acts, menus, Date.now()), small(s.t("footNote")));
  }
  const count = small(s.t("modelsTotal", { count: s.plural("modelCount", st.models.length), size: s.bytes(totalBytes(st.models)) }));
  return section(s.t("modelsHeading"), [count], el("ui-stack", { gap: 3 }, parts));
}

function drawBody(st: OllamaState): ElementNode {
  if (st.server === "up") return drawModels(st);
  if (st.server === "down") return notRunning(st, s, acts);
  return el("ui-stack", { gap: 3 }, serverProblem(st, s, { short: false }));
}

/** The page's places for the source. */
function drawSource(): MutationRecord[] {
  if (!page) return [];
  const p = page;
  const out = [...p.items.set(itemsOf(ok()))];
  if (source.state === "loading") return [...out, ...p.body.fill(loading(s, "readingServer"))];
  if (source.state === "failed") {
    const failed = failedPart(place("state"), s.t("failed", { reason: source.reason }), source.reason);
    return [...out, ...p.body.fill(failed), ...p.notice.fill(null), ...p.downloadBox.fill(null)];
  }
  readPart(place("state"));
  const st = source.value;
  out.push(...p.badge.set(badgeOf(st)), ...p.meta.set(metaOf(st)));
  out.push(...p.notice.show([st.server === "up" && st.origin === "outside"], () => (st.server === "up" && st.origin === "outside" ? outsideNotice(s) : null)));
  out.push(...drawDownload());
  // Drawn again only when what it shows changed, so a button keeps the focus across reads.
  const key = JSON.stringify([st.server, st.reason, st.models, st.running, st.modelsError, st.runningError, st.loading, st.removing, st.starting, st.programMissing, acts.busyKey()]);
  out.push(...p.body.show([key], () => drawBody(st)));
  return out;
}

function drawPage(): MutationRecord[] {
  const out: MutationRecord[] = page ? [remove(ROOT_ID, 0)] : [];
  page = build();
  out.push(insert(ROOT_ID, 0, page.root), ...drawSource());
  return out;
}

/** `state.read`, marked with the telling of the download it was sent after. */
async function readMarked(): Promise<Source> {
  const turn = toldTurn;
  const next = await readState();
  readTurns.set(next, turn);
  return next;
}

/** A new read. */
function take(next: Source): void {
  source = next;
  // What a read says of the download stands, unless an event told it since the read was sent.
  if (next.state === "ok" && (readTurns.get(next) ?? toldTurn) === toldTurn) download = next.value.download;
  send(...drawSource(), ...dialogSummary());
}

/** A download's news, from an event or the answer that started it. */
function told(d: Download): void {
  download = d;
  toldTurn += 1;
  // A new download: its end is shown, whatever was dismissed before.
  if (d.state === "running") dismissed = null;
  send(...drawDownload(), ...dialogSummary());
}

/** Refresh: reads again now, the button disabled until the answer comes. */
async function refreshNow(): Promise<void> {
  if (refreshing || !page || !poll) return;
  refreshing = true;
  // Asked by the person: a failure that stays is told again.
  askedAgain();
  send(...page.items.set(itemsOf(ok())));
  try {
    await poll.now();
  } finally {
    refreshing = false;
    if (page) send(...page.items.set(itemsOf(ok())));
  }
}

onViewEvent("download", (data) => {
  const d = downloadOf(data);
  if (!d) return;
  told(d);
  if (d.state !== "running") void poll?.now();
});

onViewEvent("changed", () => { void poll?.now(); });

onViewEvent("failed", (data) => {
  if (!isFailedEvent(data)) return;
  const retry = data.what === "start" ? { action: { label: s.t("retry"), run: () => void acts.start() } } : {};
  const text = data.what === "start" ? s.t("startFailed", { reason: data.reason }) : data.reason;
  fail(sentence(text), { id: `ollama:failed:${data.what}`, ...retry });
});

onEnvironmentChange(({ locale }, changed) => {
  if (!changed.includes("locale")) return;
  s = strings(locale);
  // The dialog goes with the page it is drawn in: its timers and late answers with it.
  addDialog?.close();
  overlayTurn += 1;
  send(...drawPage());
});

onInit((_context, init) => {
  s = strings(init.locale);
  send(...drawPage());
  poll ??= startReading(take, readMarked);
});
