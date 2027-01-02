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
//   puts the address in the Browser tab's bar (`?open=`, the address `browser:` links use), where it
//   opens on the person's Enter: the shell marks no click of a view's link. In one
//   column the facts stack above the thumbnail; from two they sit beside it (`narrow`).
// - **A failed check** is Down and one message in plain words (checkFailure.ts), never the address
//   again; the core's words, without its method's name (urlModel.ts `failureOf`), behind Details:
//   the callout's own from two columns, a fold under it in one, so the message has the full width.
// - **Its last result** is kept in the views' store (lastChecks.ts): mounted again, the panel shows
//   its address's last answer or failure, with when it came, while it checks again.
// - **Kept** too (`keptState`, per panel instance, as every URL check panel of the workspace shares
//   the plugin's store): the settings form open with what was typed in it, until Save or Cancel (an
//   address holding `@`, `?` or `#` is not kept: typedAddress.ts `holdsCredential`), and whether the
//   one-column Details fold is open.
// Bundled into dist/views/panel/urlcheck.js by `pnpm build`.

import {
  ROOT_ID, call, el, insert, keptState, onContext, onDispose, onEnvironmentChange, onInit, onVisibilityChange, remove, saveConfig, send, setProp, setText, text,
  visible, type ElementNode, type MutationRecord, type StatusState, type WireText,
} from "@papote/plugin/view";
import { allowedHostsHref } from "../netError.ts";
import { slotsOf, type Slot } from "../slot.ts";
import { holdsCredential } from "../typedAddress.ts";
import { said } from "./checkFailure.ts";
import { keep, readKept } from "./lastChecks.ts";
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
/** What the panel's frame was built for (locale, layout, what it shows), and what its content below the head was drawn for. */
let drawn: string | null = null;
let drawnContent: string | null = null;
/** The place of the content below the head, in the frame (while an address is set and the form is closed). */
let content: Slot | null = null;
/** The settings form's nodes, made once as it opens: its fields own what is typed until Save, and keep the focus. */
let formParts: { url: ElementNode<"ui-text-field">; cancel: ElementNode<"ui-button">; save: ElementNode<"ui-button">; saveText: WireText; note: Slot; drawn: string } | null = null;
/** Check now, kept across its checks (only its words and state change), and its text in the wide layout. */
let nowParts: { small: ElementNode<"ui-icon-button"> | null; button: ElementNode<"ui-button"> | null; text: WireText | null; drawn: string } | null = null;
/** This panel's id on its dashboard (the context's `instance`): what is kept is kept under it; none, nothing is kept. */
let instance = "";

/**
 * The settings form as kept: what was typed, checked as it is read. An address holding `@`, `?` or
 * `#`, where a credential may sit, is not kept (`url` absent: the config's comes back).
 */
const readForm = (v: unknown): { url?: string; minutes: number } | undefined => {
  const f = typeof v === "object" && v !== null ? (v as { url?: unknown; minutes?: unknown }) : {};
  if (typeof f.minutes !== "number") return undefined;
  const url = typeof f.url === "string" && f.url.length <= MAX_URL && !holdsCredential(f.url) ? { url: f.url } : {};
  return { ...url, minutes: minutesOf(f.minutes) };
};
const store = keptState();
/** Each panel's open form and what was typed in it: cleared on Save and Cancel. */
const forms = store.map("urlcheck.form", readForm, { max: 20, typed: true });
/** The panels whose one-column Details fold is open. */
const folds = store.map("urlcheck.details", (v) => (v === true ? true : undefined), { max: 20 });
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
/** Two columns: beside the thumbnail, the facts have too little width for a label and its value on one line (QA f_01MB9SGJ7V1RY8435J6YZPE5Z9). */
const besideSqueezed = () => columns <= 2;

const schedule = new Schedule(() => check(), () => config.minutes * 60_000);

// ---- drawing ---------------------------------------------------------------------------------

const STATE: Record<Health, StatusState> = { up: "succeeded", down: "failed", unknown: "warning" };

/** Up, down or loaded with no code, in words: the code itself is said once, among the facts. */
function healthBadge(health: Health): ElementNode {
  return el("ui-status", { state: STATE[health] }, [w.t(health)]);
}

/** The settings form: the address and the interval, then Cancel and the primary Save at its end. Made once as it opens (`formUpdate` follows the save). */
function form(d: NonNullable<typeof draft>): ElementNode {
  const url = el("ui-text-field", { label: w.t("url"), value: d.url, placeholder: "http://localhost:5173", maxLength: MAX_URL, hint: w.t("urlHint"), autoFocus: true }, [], {
    input: ({ value }) => { d.url = value; keepForm(); },
    submit: ({ value }) => { d.url = value; void save(); },
  });
  const minutes = el("ui-number-field", { label: w.t("minutes"), value: d.minutes, min: MIN_MINUTES, max: MAX_MINUTES, step: 1, unit: w.t("minutesUnit") }, [], {
    change: ({ value }) => { d.minutes = minutesOf(value); keepForm(); },
  });
  const saveText = text(w.t("save"));
  const cancel = el("ui-button", { size: "small", emphasis: "low" }, [w.t("cancel")], { press: () => closeForm() });
  const saveButton = el("ui-button", { tone: "primary", size: "small" }, [saveText], { press: () => void save() });
  const stack = el("ui-stack", { gap: 2 }, [url, minutes, el("ui-row", { gap: 2, justify: "end" }, [cancel, saveButton])]);
  // A failed save's words sit between the interval and the buttons.
  formParts = { url, cancel, save: saveButton, saveText, note: slotsOf(stack, 2)(), drawn: JSON.stringify([null, false, null]) };
  return stack;
}

/** The records that bring the open form to the save's state: the address's error, the buttons, a failed save's words. */
function formUpdate(d: NonNullable<typeof draft>): MutationRecord[] {
  const f = formParts;
  const sig = JSON.stringify([d.error, saving, saveError]);
  if (f === null || sig === f.drawn) return [];
  f.drawn = sig;
  return [
    setProp(f.url, "error", d.error),
    setProp(f.cancel, "disabled", saving),
    setProp(f.save, "disabled", saving),
    setText(f.saveText, w.t(saving ? "saving" : "save")),
    ...f.note.set(saveError === null ? null : el("ui-callout", { tone: "danger" }, [saveError])),
  ];
}

/** Check now, and the settings button. Check now is kept: `nowUpdate` changes its words and state. */
function tools(): ElementNode {
  const label = w.t(checking ? "checking" : "checkNow");
  const press = () => void schedule.now();
  let now: ElementNode;
  if (narrow()) {
    const small = el("ui-icon-button", { icon: "refresh-cw", size: "small", label, disabled: checking }, [], { press });
    nowParts = { small, button: null, text: null, drawn: label };
    now = small;
  } else {
    const words = text(label);
    const button = el("ui-button", { icon: "refresh-cw", size: "small", emphasis: "low", label, disabled: checking }, [words], { press });
    nowParts = { small: null, button, text: words, drawn: label };
    now = button;
  }
  return el("ui-row", { gap: 1, align: "center" }, [now, el("ui-icon-button", { icon: "settings", size: "small", label: w.t("settings") }, [], { press: () => openForm() })]);
}

/** The records that bring Check now to the check's state. */
function nowUpdate(): MutationRecord[] {
  const n = nowParts;
  const label = w.t(checking ? "checking" : "checkNow");
  if (n === null || n.drawn === label) return [];
  n.drawn = label;
  if (n.small !== null) return [setProp(n.small, "label", label), setProp(n.small, "disabled", checking)];
  if (n.button === null || n.text === null) return [];
  return [setProp(n.button, "label", label), setProp(n.button, "disabled", checking), setText(n.text, label)];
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

/** The facts of an answer, and when it came: each value under its label when `stacked`, else beside it. */
function facts(c: Checked, at: number, stacked: boolean): ElementNode {
  const items = [
    ...(c.status === null ? [] : [el("ui-kv-item", { label: w.t("status") }, [String(c.status)])]),
    el("ui-kv-item", { label: w.t("time") }, [w.t("ms", { ms: c.elapsedMs })]),
    el("ui-kv-item", { label: w.t("title") }, [el("ui-text", { truncate: true }, [c.title.trim() === "" ? w.t("untitled") : c.title])]),
    ...(samePage(config.url, c.url) ? [] : [el("ui-kv-item", { label: w.t("landed") }, [el("ui-text", { truncate: true }, [c.url])])]),
    el("ui-kv-item", { label: w.t("problems") }, [el("ui-text", problemTotal(c.problems) > 0 ? { tone: "warning" } : {}, [problemsText(c.problems)])]),
    el("ui-kv-item", { label: w.t("checked") }, [el("ui-time", { at })]),
  ];
  return el("ui-kv", { label: config.url, layout: stacked ? "stacked" : "inline" }, items);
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

/** What shows below the head: why the last check failed, the first check's wait, or the last answer. */
function below(): ElementNode[] {
  if (failure) return failed(failure);
  if (!last) {
    const waiting = checking || shown ? el("ui-spinner", { label: w.t("first") }) : el("ui-text", { emphasis: "low" }, [w.t("hidden")]);
    // The spinner's label is its visible text: "Checking for the first time…" once.
    return [el("ui-row", { gap: 2, align: "center" }, [waiting])];
  }
  const { checked, at } = last;
  const badge = el("ui-row", { gap: 2, align: "center" }, [
    healthBadge(healthOf(checked)),
    el("ui-text", { size: "small", emphasis: "low" }, [w.t("every", { minutes: config.minutes })]),
  ]);
  const thumb = picture(checked);
  if (narrow() || thumb.length === 0) return [badge, facts(checked, at, narrow()), ...thumb];
  // Beside the thumbnail at two columns, an inline list squeezes its values ("19s ago" wrapping): they go under their labels.
  return [badge, el("ui-row", { gap: 3, align: "start" }, [el("ui-stack", { gap: 2 }, [facts(checked, at, besideSqueezed())]), ...thumb])];
}

/** The panel's frame for what it shows: the form, the empty state, or the head (the address, Check now, settings) and the place of what is below it. */
function frame(mode: "form" | "empty" | "main"): ElementNode {
  content = null;
  formParts = null;
  nowParts = null;
  if (mode === "form" && draft !== null) return el("ui-stack", { gap: 2 }, [form(draft)]);
  if (mode !== "main") {
    return el("ui-stack", { gap: 2 }, [el("ui-empty", { title: w.t("emptyTitle"), text: w.t("emptyText"), icon: "globe" }, [
      el("ui-button", { tone: "primary", icon: "settings" }, [w.t("setUrl")], { press: () => openForm() }),
    ])]);
  }
  const head = el("ui-row", { gap: 2, align: "center", justify: "between", wrap: true }, [
    el("ui-text", { size: "small", truncate: true }, [config.url]),
    tools(),
  ]);
  const stack = el("ui-stack", { gap: 2 }, [head]);
  content = slotsOf(stack, 1)();
  return stack;
}

/**
 * Draws the panel again where what it shows changed. The frame is rebuilt only for another locale,
 * layout or mode (the form, the empty state, an address); in it the form's fields and Check now are
 * kept (a check that starts or ends never takes the focus or the typing), and only what is below the
 * head is rebuilt, when the check it shows changed.
 */
function draw(): void {
  const mode = draft !== null ? "form" : config.url === "" ? "empty" : "main";
  const sig = JSON.stringify([w.locale, narrow(), mode, mode === "main" ? config.url : ""]);
  const records: MutationRecord[] = [];
  if (sig !== drawn) {
    if (drawn !== null) records.push(remove(ROOT_ID, 0));
    drawn = sig;
    drawnContent = null;
    records.push(insert(ROOT_ID, 0, frame(mode)));
  }
  if (draft !== null) records.push(...formUpdate(draft));
  if (mode === "main" && content !== null) {
    records.push(...nowUpdate());
    const next = JSON.stringify([config.minutes, last, failure, last === null && (checking || shown), besideSqueezed()]);
    if (next !== drawnContent) {
      drawnContent = next;
      records.push(...content.set(el("ui-stack", { gap: 2 }, below())));
    }
  }
  if (records.length > 0) send(...records);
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
    const at = Date.now();
    if (got) {
      last = { checked: got, at };
      failure = null;
    } else {
      failure = { why: { kind: "unreadable", message: "" }, at };
    }
    void keep({ url, at, checked: got, failure: got ? null : failure?.why ?? null });
    return "done";
  } catch (e) {
    const why = failureOf(e);
    if (why.kind === "busy") return "busy";
    if (url === config.url) {
      failure = { why, at: Date.now() };
      void keep({ url, at: failure.at, checked: null, failure: why });
    }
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
    if (next.url !== "") void restore(next.url);
  }
  if (changed) schedule.reset(addressChanged);
}

/**
 * Shows `url`'s last result kept in the store (lastChecks.ts), with when it was checked, while the
 * panel checks it again: only while `url` is still the address and no check of it answered since.
 */
async function restore(url: string): Promise<void> {
  const kept = await readKept(url);
  if (kept === null || url !== config.url || last !== null || failure !== null) return;
  if (kept.checked !== null) last = { checked: kept.checked, at: kept.at };
  else if (kept.failure !== null) failure = { why: kept.failure, at: kept.at };
  draw();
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
  // What this panel kept, before anything is drawn (the last result restored draws too, and would
  // draw the fold closed): its form open with what was typed, its fold.
  await store.load();
  useContext(context);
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
