// The Browser plugin's Dashboard panel URL check (`dashboard.panel` `urlcheck`, `browser.urlcheck`):
// whether one address answers, checked by the core's `browser.check` in a throwaway page of no
// owner, never the person's page nor an agent's. The Dashboard hosts it in a `ui-slot`, in its own
// worker: it draws only its content, never a frame or a heading.
//
// - **Its settings** are the address and the interval (`{ url, minutes }`, 5 min by default, 1 at
//   least), in the panel's `config`, saved with `saveConfig` on its dashboard and read back,
//   untrusted, from the context (urlModel.ts). No address: an empty state with Set the URL.
// - **Checks** through the backend's `url.check` (check.rs) at once, then every interval, only
//   while the panel is shown (`onVisibilityChange`), plus Check now. A host neither local nor in
//   the plugin's `allowedHosts` is refused by the core at once: the panel says so, with the way to
//   the setting. "Another check runs now" (a second URL check panel) is tried again quietly.
// - **Shows** up or down, the HTTP status, the response time, the page's title, the problems the
//   page logged, when it was checked, and its thumbnail (`ui-image` fed by `url.thumbnail`), which
//   opens the address in the Browser tab's bar (`?open=`, the address `browser:` links use). In one
//   column the facts stack above the thumbnail; from two they sit beside it (`narrow`).
// - **A failed check** is Down and one message in plain words (checkFailure.ts), never the address
//   again; the core's words, without its method's name (urlModel.ts `failureOf`), behind Details:
//   the callout's own from two columns, a fold under it in one, so the message has the full width.
// - **Kept** (`keptState`, per panel instance, as every URL check panel of the workspace shares the
//   plugin's store): the settings form open with what was typed in it, until Save or Cancel, and
//   whether the one-column Details fold is open.
// Bundled into dist/views/panel/urlcheck.js by `pnpm build`.

import {
  ROOT_ID, call, el, insert, keptState, onContext, onDispose, onEnvironmentChange, onInit, onVisibilityChange, remove, saveConfig, send,
  visible, type ElementNode, type StatusState,
} from "@papote/plugin/view";
import { allowedHostsHref } from "../netError.ts";
import { holdsCredential } from "../typedAddress.ts";
import { said } from "./checkFailure.ts";
import {
  DEFAULT_MINUTES, MAX_MINUTES, MIN_MINUTES, MAX_URL, Schedule, addressOf, asChecked, failureOf, healthOf, minutesOf, openHref, problemTotal, readConfig, samePage,
  type Checked, type Failure, type Health, type Outcome, type Problems, type UrlConfig,
} from "./urlModel.ts";
import { words, type Words } from "./urlWords.ts";

let w: Words = words("en");
let columns = 1;
let config: UrlConfig = { url: "", minutes: DEFAULT_MINUTES };
/** The last answer, for `config.url`, and when it came. */
let last: { checked: Checked; at: number } | null = null;
/** The last check's failure (never "busy"), and when. */
let failure: { why: Failure; at: number } | null = null;
/** Whether the one-column Details fold is open, kept across the redraws of the next checks. */
let detailsOpen = false;
let checking = false;
/** Whether the panel is shown, as the shell last said. */
let shown = true;
/** The settings being edited, while the form is open. */
let draft: { url: string; minutes: number; error: string | null } | null = null;
let saving = false;
let saveError: string | null = null;
let drawn: string | null = null;
/** This panel's id on its dashboard (the context's `instance`): what is kept is kept under it; none, nothing is kept. */
let instance = "";

/**
 * The settings form as kept: what was typed, checked as it is read. An address that may carry a
 * credential (a user part, a query, a fragment) is not kept (`url` absent: the config's comes back).
 */
const readForm = (v: unknown): { url?: string; minutes: number } | undefined => {
  const f = typeof v === "object" && v !== null ? (v as { url?: unknown; minutes?: unknown }) : {};
  if (typeof f.minutes !== "number") return undefined;
  const url = typeof f.url === "string" && f.url.length <= MAX_URL && !holdsCredential(f.url) ? { url: f.url } : {};
  return { ...url, minutes: minutesOf(f.minutes) };
};
const kept = keptState();
/** Each panel's open form and what was typed in it: cleared on Save and Cancel. */
const forms = kept.map("urlcheck.form", readForm, { max: 20, typed: true });
/** The panels whose one-column Details fold is open. */
const folds = kept.map("urlcheck.details", (v) => (v === true ? true : undefined), { max: 20 });
const keepForm = (): void => {
  if (instance === "" || draft === null) return;
  forms.set(instance, { ...(holdsCredential(draft.url) ? {} : { url: draft.url }), minutes: draft.minutes });
};
const dropForm = (): void => { if (instance !== "") forms.delete(instance); };

/**
 * One column: the facts stacked, Check now an icon, the thumbnail below. From two, the wide layout,
 * decided on the dashboard's `columns` alone: a panel at Half or Three quarters width is a compact
 * box too (under 768 px), with room for the facts beside the thumbnail.
 */
const narrow = () => columns <= 1;

const schedule = new Schedule(() => check(), () => config.minutes * 60_000);

// ---- drawing ---------------------------------------------------------------------------------

const STATE: Record<Health, StatusState> = { up: "succeeded", down: "failed", unknown: "warning" };

/** Up, down or loaded with no code, in words: the code itself is said once, among the facts. */
function healthBadge(health: Health): ElementNode {
  return el("ui-status", { state: STATE[health] }, [w.t(health)]);
}

/** The settings form: the address and the interval, then Cancel and the primary Save at its end. */
function form(d: NonNullable<typeof draft>): ElementNode {
  const url = el("ui-text-field", { label: w.t("url"), value: d.url, placeholder: "http://localhost:5173", maxLength: MAX_URL, hint: w.t("urlHint"), ...(d.error ? { error: d.error } : {}), autoFocus: true }, [], {
    input: ({ value }) => { d.url = value; keepForm(); },
    submit: ({ value }) => { d.url = value; void save(); },
  });
  const minutes = el("ui-number-field", { label: w.t("minutes"), value: d.minutes, min: MIN_MINUTES, max: MAX_MINUTES, step: 1, unit: w.t("minutesUnit") }, [], {
    change: ({ value }) => { d.minutes = minutesOf(value); keepForm(); },
  });
  return el("ui-stack", { gap: 2 }, [
    url,
    minutes,
    ...(saveError ? [el("ui-callout", { tone: "danger" }, [saveError])] : []),
    el("ui-row", { gap: 2, justify: "end" }, [
      el("ui-button", { size: "small", emphasis: "low", disabled: saving }, [w.t("cancel")], { press: () => closeForm() }),
      el("ui-button", { tone: "primary", size: "small", disabled: saving }, [w.t(saving ? "saving" : "save")], { press: () => void save() }),
    ]),
  ]);
}

/** Check now, and the settings button. */
function tools(): ElementNode {
  const label = w.t(checking ? "checking" : "checkNow");
  const now = narrow()
    ? el("ui-icon-button", { icon: "refresh-cw", size: "small", label, disabled: checking }, [], { press: () => void schedule.now() })
    : el("ui-button", { icon: "refresh-cw", size: "small", emphasis: "low", label, disabled: checking }, [label], { press: () => void schedule.now() });
  return el("ui-row", { gap: 1, align: "center" }, [now, el("ui-icon-button", { icon: "settings", size: "small", label: w.t("settings") }, [], { press: () => openForm() })]);
}

function problemsText(p: Problems): string {
  if (problemTotal(p) === 0) return w.t("noProblems");
  const parts: string[] = [];
  if (p.consoleErrors > 0) parts.push(w.plural("consoleErrors", p.consoleErrors));
  if (p.exceptions > 0) parts.push(w.plural("exceptions", p.exceptions));
  if (p.failedRequests > 0) parts.push(w.plural("failedRequests", p.failedRequests));
  if (p.blockedRequests > 0) parts.push(w.plural("blockedRequests", p.blockedRequests));
  return parts.join(", ");
}

/** The facts of an answer, and when it came. */
function facts(c: Checked, at: number): ElementNode {
  const items = [
    ...(c.status === null ? [] : [el("ui-kv-item", { label: w.t("status") }, [String(c.status)])]),
    el("ui-kv-item", { label: w.t("time") }, [w.t("ms", { ms: c.elapsedMs })]),
    el("ui-kv-item", { label: w.t("title") }, [el("ui-text", { truncate: true }, [c.title.trim() === "" ? w.t("untitled") : c.title])]),
    ...(samePage(config.url, c.url) ? [] : [el("ui-kv-item", { label: w.t("landed") }, [el("ui-text", { truncate: true }, [c.url])])]),
    el("ui-kv-item", { label: w.t("problems") }, [el("ui-text", problemTotal(c.problems) > 0 ? { tone: "warning" } : {}, [problemsText(c.problems)])]),
    el("ui-kv-item", { label: w.t("checked") }, [el("ui-time", { at })]),
  ];
  return el("ui-kv", { label: config.url, layout: narrow() ? "stacked" : "inline" }, items);
}

/** The thumbnail, a link that puts the address in the Browser tab's bar. */
function picture(c: Checked): ElementNode[] {
  if (!c.thumbnail) return [];
  return [el("ui-link", { href: openHref(config.url) }, [
    el("ui-image", { label: w.t("thumbnail", { url: config.url }), source: "url.thumbnail", args: { url: config.url }, rev: c.thumbnail.rev, fit: "contain" }),
  ])];
}

/** The way to the setting that allows a host. */
const hostLink = (): ElementNode => el("ui-link", { href: allowedHostsHref() }, [w.t("hostLink")]);

/**
 * Why the last check failed: the host not allowed (never checked: no "last checked", and how to
 * allow it), or Down and one message in plain words (checkFailure.ts), the core's words behind Details.
 */
function failed(f: NonNullable<typeof failure>): ElementNode[] {
  if (f.why.kind === "host") {
    return [el("ui-callout", { tone: "warning", title: w.t("hostTitle"), icon: "shield" }, [w.t("hostText"), " ", hostLink()])];
  }
  const s = said(f.why);
  const leads = s.key === "downLeads" || s.key === "downBlocked";
  const message = [w.t(s.key, s.values), ...(leads ? [" ", hostLink()] : [])];
  // In one column the callout's Details button would squeeze the message: the core's words fold below it instead.
  const fold = narrow() && s.details !== null ? detailsFold(s.details) : null;
  const details = s.details === null || fold ? {} : { details: s.details, detailsLabel: w.t("details"), hideDetailsLabel: w.t("hideDetails") };
  return [
    el("ui-row", { gap: 2, align: "center" }, [healthBadge("down")]),
    el("ui-callout", { tone: "danger", ...details }, message),
    ...(fold ? [fold] : []),
    el("ui-text", { size: "small", emphasis: "low" }, [w.t("checked"), " ", el("ui-time", { at: f.at })]),
  ];
}

/** The core's words under the callout, folded, in one column. */
function detailsFold(text: string): ElementNode {
  return el("ui-disclosure", { label: w.t("details"), open: detailsOpen }, [el("ui-text", { size: "small" }, [el("ui-code", {}, [text])])], {
    toggle: ({ open }) => {
      detailsOpen = open;
      if (instance === "") return;
      if (open) folds.set(instance, true);
      else folds.delete(instance);
    },
  });
}

function body(): ElementNode[] {
  if (draft !== null) return [form(draft)];
  if (config.url === "") {
    return [el("ui-empty", { title: w.t("emptyTitle"), text: w.t("emptyText"), icon: "globe" }, [
      el("ui-button", { tone: "primary", icon: "settings" }, [w.t("setUrl")], { press: () => openForm() }),
    ])];
  }
  const head = el("ui-row", { gap: 2, align: "center", justify: "between", wrap: true }, [
    el("ui-text", { size: "small", truncate: true }, [config.url]),
    tools(),
  ]);
  if (failure) return [head, ...failed(failure)];
  if (!last) {
    const waiting = checking || shown ? el("ui-spinner", { label: w.t("first") }) : el("ui-text", { emphasis: "low" }, [w.t("hidden")]);
    // The spinner's label is its visible text: "Checking for the first time…" once.
    return [head, el("ui-row", { gap: 2, align: "center" }, [waiting])];
  }
  const { checked, at } = last;
  const badge = el("ui-row", { gap: 2, align: "center" }, [
    healthBadge(healthOf(checked)),
    el("ui-text", { size: "small", emphasis: "low" }, [w.t("every", { minutes: config.minutes })]),
  ]);
  const thumb = picture(checked);
  if (narrow() || thumb.length === 0) return [head, badge, facts(checked, at), ...thumb];
  return [head, badge, el("ui-row", { gap: 3, align: "start" }, [el("ui-stack", { gap: 2 }, [facts(checked, at)]), ...thumb])];
}

/** Draws the panel again when what it shows changed. */
function draw(): void {
  // The form's typing is not in it: the fields own their values until Save.
  const sig = JSON.stringify([w.locale, narrow(), config, last, failure, checking, shown, draft === null ? null : ["form", draft.error], saving, saveError]);
  if (sig === drawn) return;
  const records = drawn === null ? [] : [remove(ROOT_ID, 0)];
  drawn = sig;
  records.push(insert(ROOT_ID, 0, el("ui-stack", { gap: 2 }, body())));
  send(...records);
}

// ---- checking and settings -------------------------------------------------------------------

/** One check of the address set: what the panel shows next, or "busy" to try again soon. */
async function check(): Promise<Outcome> {
  const url = config.url;
  if (url === "") return "done";
  checking = true;
  draw();
  try {
    const got = asChecked(await call<unknown>("url.check", { url }));
    if (url !== config.url) return "done";
    if (got) {
      last = { checked: got, at: Date.now() };
      failure = null;
    } else {
      failure = { why: { kind: "unreadable", message: "" }, at: Date.now() };
    }
    return "done";
  } catch (e) {
    const why = failureOf(e);
    if (why.kind === "busy") return "busy";
    if (url === config.url) failure = { why, at: Date.now() };
    return "done";
  } finally {
    checking = false;
    draw();
  }
}

/** Takes new settings: a new address drops what was shown of the old one and is checked at once. */
function useConfig(next: UrlConfig): void {
  const addressChanged = next.url !== config.url;
  const changed = addressChanged || next.minutes !== config.minutes;
  config = next;
  if (addressChanged) {
    last = null;
    failure = null;
  }
  if (changed) schedule.reset(addressChanged);
}

function openForm(): void {
  draft = { url: config.url, minutes: config.minutes, error: null };
  saveError = null;
  keepForm();
  draw();
}

/** Cancel: the form and what was typed in it go. */
function closeForm(): void {
  draft = null;
  saveError = null;
  dropForm();
  draw();
}

/** Saves the form as the panel's config; the dashboard sends it back in the context. */
async function save(): Promise<void> {
  const d = draft;
  if (d === null || saving) return;
  const url = addressOf(d.url);
  if (url === null) {
    d.error = w.t("urlInvalid");
    draw();
    return;
  }
  const next = { url, minutes: minutesOf(d.minutes) };
  saving = true;
  saveError = null;
  draw();
  try {
    await saveConfig({ ...next });
    draft = null;
    dropForm();
    useConfig(next);
  } catch (e) {
    saveError = w.t("saveFailed", { reason: failureOf(e).message });
  }
  saving = false;
  draw();
}

// ---- the shell -------------------------------------------------------------------------------

function useContext(context: Record<string, unknown>): void {
  columns = typeof context.columns === "number" && Number.isFinite(context.columns) ? context.columns : 1;
  instance = typeof context.instance === "string" ? context.instance : "";
  useConfig(readConfig(context.config));
}

onInit(async (context, init) => {
  w = words(init.locale);
  useContext(context);
  // What this panel kept, before the first draw: its form open with what was typed, its fold.
  await kept.load();
  const form = instance === "" ? undefined : forms.get(instance);
  if (form !== undefined) draft = { url: form.url ?? config.url, minutes: form.minutes, error: null };
  detailsOpen = instance !== "" && folds.get(instance) === true;
  shown = visible();
  schedule.setVisible(shown);
  draw();
  schedule.start();
});

onContext((context) => {
  useContext(context);
  draw();
});

onEnvironmentChange((environment) => {
  // The size class changes nothing here (see `narrow`); the locale does.
  w = words(environment.locale);
  draw();
});

onVisibilityChange((visibleNow) => {
  shown = visibleNow;
  schedule.setVisible(visibleNow);
  draw();
});

onDispose(() => {
  schedule.stop();
});
