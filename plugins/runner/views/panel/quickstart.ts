// The Runner's Dashboard panel Quick start (`dashboard.panel` `quickstart`, `runner.quickstart`): a
// button for each script the person picked in the panel's settings, with its state (running, or how
// its last run ended) and Start, or Stop and Restart while it runs. The Dashboard hosts it in a
// `ui-slot`, in its own worker: it draws only its content, never a frame or a heading.
//
// - **Acts for the person.** Its manifest entry is `actsForPerson: true`, honoured because the
//   Runner holds `run.person`: its calls are the Runner tab's own (`scripts`, `start`, `stop`,
//   `restart`), with the tab's checks, and a run it starts is the person's, as from the tab.
// - **Never allows.** A script that needs the person's OK, or cannot run as written, shows that
//   state and a link to it in the Runner tab, where Allow and Edit are; never a Start. A script's
//   name opens it there too.
// - **Its settings** are the picked names, in the panel's `config` (`{ scripts }`), saved with
//   `saveConfig` on its dashboard and read back, untrusted, from the context (quickModel.ts). A
//   name the file no longer holds shows as missing, with Remove.
// - **Reads** `scripts` at the start, on the Runner's `scripts.changed`, `run.ended` and
//   `history.changed`, after each action, and on the tab's timer (`pollDelay`: 2 s while a run is
//   live, else 30 s), paused while hidden.
// - Of the context's size only `columns` is read: one column in a compact box draws icon buttons.
// Bundled into dist/panels/quickstart.js by `pnpm build`.

import {
  ROOT_ID, call, el, insert, onContext, onDispose, onEnvironmentChange, onInit, onViewEvent, poller, remove, saveConfig, send, workspaceLink,
  type ElementNode,
} from "@papote/plugin/view";
import { message, why } from "../errors.ts";
import { HISTORY_CHANGED, RUN_ENDED } from "../logModel.ts";
import { asListing, keyOf, pollDelay, type Listing } from "../model.ts";
import { stateBadge } from "../rows.ts";
import { strings, type Key, type Strings } from "../strings.ts";
import { MOST_PICKED, needsOk, pickable, pickedOf, quickItems, samePicks, scriptHref, toggled, type QuickItem } from "./quickModel.ts";
import { columnsOf, narrow } from "./runsModel.ts";

let w: Strings = strings("en");
let size = "regular";
let columns = 1;
/** The names the panel's config holds. */
let picked: string[] = [];
let listing: Listing | null = null;
let problem: string | null = null;
/** The picks being edited, while the picker is open. */
let draft: string[] | null = null;
let saving = false;
let saveError: string | null = null;
/** Why the last action failed. */
let banner: string | null = null;
/** The scripts with a call under way, by name folded. */
const busy = new Set<string>();
let drawn: string | null = null;

const small = () => narrow(columns, size);

/** Pick scripts: the panel's settings, the gear the URL check panel uses too (the shell has no `list-checks`). */
const PICK_ICON = "settings";

/** A button: its words beside its icon, or its icon alone in one compact column (its label says the script). */
function button(icon: string, words: Key, label: string, press: () => void, opts: { disabled?: boolean; primary?: boolean } = {}): ElementNode {
  const disabled = opts.disabled === true;
  if (small()) return el("ui-icon-button", { icon, size: "small", label, disabled, ...(opts.primary ? { tone: "primary" as const } : {}) }, [], { press });
  const look = opts.primary ? { tone: "primary" as const } : { emphasis: "low" as const };
  return el("ui-button", { size: "small", icon, label, disabled, ...look }, [w.t(words)], { press });
}

/** What an item offers: its buttons (Start; Stop and Restart; Remove) and, for a script to allow or to fix, the way to it in the Runner tab. */
function actionsOf(item: QuickItem): { buttons: ElementNode[]; link: ElementNode | null } {
  const { name } = item;
  const off = busy.has(keyOf(name));
  // `truncate` keeps the link's words on one line: it goes under the name rather than break (itemRow).
  const review = (): ElementNode => el("ui-link", { href: scriptHref(name), truncate: true }, [w.t(needsOk(item) ? "quick.allow" : "quick.fix")]);
  switch (item.kind) {
    case "idle":
      return { buttons: [button("play", "start", w.t("start.named", { name }), () => void act(name, "failed.start", () => call("start", { name })), { disabled: off, primary: true })], link: null };
    case "live": {
      const run = item.run ?? "";
      const stop = button("square", "stop", w.t("stop.named", { name }), () => void act(name, "failed.stop", () => call("stop", { run })), { disabled: off || item.stopping });
      const restart = item.restart
        ? [button("rotate-cw", "restart", w.t("quick.restartNamed", { name }), () => void act(name, "failed.restart", () => call("restart", { name })), { disabled: off || item.stopping })]
        : [];
      return { buttons: [stop, ...restart], link: needsOk(item) ? review() : null };
    }
    case "review":
      return { buttons: [], link: review() };
    case "missing":
      return { buttons: [button("x", "quick.remove", w.t("quick.removeNamed", { name }), () => void removePick(name), { disabled: saving })], link: null };
  }
}

/** One picked script: its name (a link to it in the Runner tab), its state, what it offers. */
function itemRow(item: QuickItem, now: number): ElementNode {
  const name = item.kind === "missing" ? el("ui-text", {}, [item.name]) : el("ui-link", { href: scriptHref(item.name) }, [item.name]);
  const state = item.entry ? stateBadge(item.entry, w, now) : el("ui-status", { state: "warning", icon: "circle-help" }, [w.t("quick.missing")]);
  const { buttons, link } = actionsOf(item);
  // The name and its state: the state goes under the name when they do not fit.
  const lead = el("ui-row", { gap: 2, align: "center", wrap: true }, [name, state]);
  // The link alone (a script to allow or to fix): at the end of the name's line when the name, the
  // state and the link fit on it, else on a line of its own under them, at the start.
  if (buttons.length === 0) return el("ui-row", { gap: 2, align: "center", justify: "between", wrap: true }, link === null ? [lead] : [lead, link]);
  // The buttons stay at the end of the name's line: this row never wraps.
  const line = el("ui-row", { gap: 2, align: "center", justify: "between" }, [lead, el("ui-row", { gap: 1, align: "center" }, buttons)]);
  // A link beside buttons (a running script that changed in the file) has its line under them, at the start too.
  return link === null ? line : el("ui-stack", { gap: 2 }, [line, el("ui-row", {}, [link])]);
}

function callout(text: string, tone: "danger" | "warning", close?: () => void): ElementNode {
  if (!close) return el("ui-callout", { tone }, [text]);
  return el("ui-callout", { tone, dismissible: true, dismissLabel: w.t("dismiss") }, [text], { dismiss: close });
}

/** The picker: a checkbox a script, then Cancel and Save at the end. */
function picker(chosen: string[]): ElementNode {
  const names = pickable(listing, chosen);
  const full = chosen.length >= MOST_PICKED;
  const boxes = names.map((name) => {
    const on = chosen.some((n) => keyOf(n) === keyOf(name));
    const gone = listing !== null && !listing.scripts.some((e) => e.name !== null && keyOf(e.name) === keyOf(name));
    return el("ui-checkbox", { label: name, checked: on, disabled: saving || (full && !on), ...(gone ? { detail: w.t("quick.missing") } : {}) }, [], {
      change: ({ checked }) => {
        draft = toggled(draft ?? [], name, checked);
        draw();
      },
    });
  });
  const none = names.length === 0 ? [el("ui-text", { emphasis: "low" }, [w.t("quick.pickNone")]), el("ui-link", { href: workspaceLink(["runner"]) }, [w.t("panel.open")])] : [];
  return el("ui-stack", { gap: 2 }, [
    el("ui-text", { size: "small", emphasis: "low" }, [w.plural("quick.pickNote", MOST_PICKED)]),
    ...boxes,
    ...none,
    ...(saveError ? [callout(saveError, "danger")] : []),
    el("ui-row", { gap: 2, justify: "end" }, [
      el("ui-button", { size: "small", emphasis: "low", disabled: saving }, [w.t("cancel")], { press: () => closePicker() }),
      el("ui-button", { tone: "primary", size: "small", disabled: saving || samePicks(chosen, picked) }, [w.t(saving ? "saving" : "save")], { press: () => void savePicks(chosen) }),
    ]),
  ]);
}

/** What the panel shows: the picker, the picked scripts, or why there are none. */
function body(now: number): ElementNode[] {
  if (draft !== null) return [picker(draft)];
  if (problem !== null && listing === null) {
    return [el("ui-error-state", { title: w.t("quick.problem", { reason: problem }), retryLabel: w.t("tryAgain") }, [], { retry: () => poll.refresh() })];
  }
  // The title says it: a spinner's label is visible text too, so it has none here.
  if (listing === null) return [el("ui-empty", { title: w.t("quick.reading") }, [el("ui-spinner", {})])];
  if (picked.length === 0) {
    return [el("ui-empty", { title: w.t("quick.emptyTitle"), text: w.t("quick.emptyText"), icon: "play" }, [
      el("ui-button", { tone: "primary", icon: PICK_ICON }, [w.t("quick.pick")], { press: () => openPicker() }),
    ])];
  }
  const notes: ElementNode[] = [];
  if (banner) notes.push(callout(banner, "danger", () => { banner = null; draw(); }));
  if (listing.file === "unreadable") notes.push(callout(w.t("quick.unreadable", { path: listing.path, problem: listing.problem ?? "" }), "warning"));
  else if (problem !== null) notes.push(el("ui-text", { size: "small", tone: "warning" }, [w.t("failed.reload", { reason: problem })]));
  if (listing.runsProblem) notes.push(el("ui-text", { size: "small", tone: "warning" }, [w.t("quick.runsProblem", { reason: listing.runsProblem })]));
  const pick = el("ui-row", { justify: "end" }, [el("ui-icon-button", { icon: PICK_ICON, size: "small", label: w.t("quick.pickLabel") }, [], { press: () => openPicker() })]);
  return [pick, ...notes, el("ui-stack", { gap: 2 }, quickItems(picked, listing).map((item) => itemRow(item, now)))];
}

/** Draws the panel again when what it shows changed. */
function draw(): void {
  const now = Date.now();
  const sig = JSON.stringify([w.locale, small(), picked, listing, problem, draft, saving, saveError, banner, [...busy], new Date(now).toDateString()]);
  if (sig === drawn) return;
  const records = drawn === null ? [] : [remove(ROOT_ID, 0)];
  drawn = sig;
  records.push(insert(ROOT_ID, 0, el("ui-stack", { gap: 2 }, body(now))));
  send(...records);
}

// ---- actions ---------------------------------------------------------------------------------

/** Runs one action of `name`'s, its buttons off meanwhile; a refusal says why, as the tab says it. */
async function act(name: string, failed: Key, work: () => Promise<unknown>): Promise<void> {
  busy.add(keyOf(name));
  banner = null;
  draw();
  try {
    await work();
  } catch (e) {
    banner = w.t(failed, { name, reason: why(e, w) });
  }
  busy.delete(keyOf(name));
  await poll.now();
  draw();
}

function openPicker(): void {
  draft = [...picked];
  saveError = null;
  draw();
}

function closePicker(): void {
  draft = null;
  saveError = null;
  draw();
}

/** Saves the picks as the panel's config; the dashboard sends them back in the context. */
async function savePicks(chosen: string[]): Promise<void> {
  saving = true;
  saveError = null;
  draw();
  try {
    await saveConfig({ scripts: chosen });
    picked = chosen;
    draft = null;
  } catch (e) {
    saveError = w.t("quick.saveFailed", { reason: message(e) });
  }
  saving = false;
  draw();
}

/** Takes a missing script off the panel. */
async function removePick(name: string): Promise<void> {
  const left = toggled(picked, name, false);
  saving = true;
  banner = null;
  draw();
  try {
    await saveConfig({ scripts: left });
    picked = left;
  } catch (e) {
    banner = w.t("quick.saveFailed", { reason: message(e) });
  }
  saving = false;
  draw();
}

// ---- the shell -------------------------------------------------------------------------------

const poll = poller<Listing>({
  read: async () => {
    const got = asListing(await call<unknown>("scripts"));
    if (!got) throw new Error(w.t("quick.badAnswer"));
    return got;
  },
  onAnswer: (got) => {
    listing = got;
    problem = null;
    draw();
  },
  onError: (e) => {
    problem = message(e);
    draw();
  },
  everyMs: () => pollDelay(listing),
});

function useContext(context: Record<string, unknown>): void {
  columns = columnsOf(context);
  picked = pickedOf(context.config);
}

onInit((context, init) => {
  w = strings(init.locale);
  size = init.size;
  useContext(context);
  draw();
  poll.start();
});

onContext((context) => {
  useContext(context);
  draw();
});

onEnvironmentChange((environment) => {
  w = strings(environment.locale);
  size = environment.size;
  draw();
});

for (const name of ["scripts.changed", HISTORY_CHANGED, RUN_ENDED]) {
  onViewEvent(name, () => {
    poll.refresh();
  });
}

onDispose(() => {
  poll.stop();
});
