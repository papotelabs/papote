// The Email tab (`shell.tab` `email`): the mailboxes the plugin can read (the Google and Microsoft
// accounts granted to it, the IMAP servers set in its settings) and how to connect one. It never
// shows a message: reading mail is for agents, through the plugin's tools. Read on start, on
// Refresh, and when the backend says the accounts or the settings changed. Bundled into
// dist/views/email.js.
//
// No mailbox is the "not set up" state (wiki: UI guidelines › Patterns): one `ui-empty` whose
// primary button opens the plugin's settings (an IMAP server, Gmail with an app password, which
// need no experimental feature), a quieter link for a Google or Microsoft account, and one short
// help section. A failed read is a toast (failures.ts), never drawn in the layout.

import {
  ROOT_ID, ReadTeller, Region, ask, el, insert, navigate, onEnvironmentChange, onInit, onViewEvent, remove, send, setProp, workspaceLink,
  type Child, type ElementNode, type MutationRecord, type ToolbarItem,
} from "@papote/plugin/view";
import { TOAST_MAILBOXES, again, notLoadedPage } from "./failures.ts";
import { overviewOf, statusLook, type Mailbox, type Overview } from "./model.ts";
import { strings, type Key, type Strings } from "./strings.ts";

const ACCOUNTS = workspaceLink(["settings", "security", "connected-accounts"]);
const EXPERIMENTAL = workspaceLink(["settings", "experimental"]);
const SETTINGS = workspaceLink(["settings", "plugins", "plugin", "email"]);
const TWO_STEP = "https://myaccount.google.com/signinoptions/two-step-verification";
const APP_PASSWORDS = "https://myaccount.google.com/apppasswords";

let s: Strings = strings("en");
/** The mailboxes last read; null until a read worked. */
let overview: Overview | null = null;
/** The first read failed: nothing to show but "not loaded". */
let unread = false;
let busy = false;
let page: ReturnType<typeof build> | null = null;
const mailboxesRead = new ReadTeller(TOAST_MAILBOXES);

const small = (children: Child[]) => el("ui-text", { size: "small", emphasis: "low" }, children);
const linkTo = (href: string, key: Key) => () => el("ui-link", { href }, [s.t(key)]);
const refreshItems = (): ToolbarItem[] => [{ key: "refresh", label: s.t("refresh"), icon: "refresh-cw", ...(busy ? { disabled: true } : {}) }];

function build() {
  const body = new Region({ gap: 3, pad: 3 });
  const toolbar = el("ui-page-toolbar", { label: s.t("actions"), overflowLabel: s.t("moreActions"), items: refreshItems() }, [], { press: () => void load(true) });
  const root = el("ui-stack", { gap: 0 }, [el("ui-page-header", { title: s.t("title"), icon: "mail", meta: s.t("intro") }, [toolbar]), body.node]);
  return { root, body, toolbar };
}

function row(box: Mailbox): ElementNode {
  const state = box.provider === "imap" ? s.t("state.imap") : s.word("state", box.status ?? "missing");
  return el("ui-table-row", { key: box.account }, [
    el("ui-stack", { gap: 1 }, [el("ui-text", {}, [box.label]), ...(box.server ? [small([box.server])] : [])]),
    el("ui-text", {}, [s.word("provider", box.provider)]),
    el("ui-code", {}, [box.account]),
    el("ui-status", statusLook(box), [state]),
  ]);
}

function table(o: Overview): ElementNode {
  const columns = [{ label: s.t("colMailbox") }, { label: s.t("colProvider") }, { label: s.t("colAccount"), hideBelow: "regular" as const }, { label: s.t("colState") }];
  return el("ui-table", { label: s.t("mailboxesHeading"), columns }, o.mailboxes.map(row));
}

/** No mailbox: the plugin's settings as the way out, and a quieter link for an account, which needs connected accounts on. */
function notSetUp(o: Overview): ElementNode {
  const off = o.problemCode === "accounts-off";
  return el("ui-empty", { icon: "mail", title: s.t("emptyTitle"), text: s.t("emptyText") }, [
    el("ui-button", { tone: "primary", icon: "settings" }, [s.t("addServer")], { press: () => navigate(SETTINGS) }),
    el("ui-link", { href: off ? EXPERIMENTAL : ACCOUNTS }, [s.t(off ? "accountsOffLink" : "accountsLink")]),
  ]);
}

/** Gmail with an app password, in one sentence, and what the plugin never does to a mailbox. */
function help(): ElementNode {
  return el("ui-stack", { gap: 2 }, [
    el("ui-heading", { level: 3 }, [s.t("gmailHeading")]),
    el("ui-text", {}, s.rich("gmailSteps", { twoStep: linkTo(TWO_STEP, "twoStepLink"), appPasswords: linkTo(APP_PASSWORDS, "appPasswordsLink") })),
    small([s.t("readOnly")]),
  ]);
}

function content(): ElementNode[] {
  if (overview === null) {
    if (unread) return [notLoadedPage(s, "notLoaded", () => void load(true))];
    return [el("ui-empty", { title: s.t("reading") }, [el("ui-spinner", { label: s.t("reading") })])];
  }
  // Connected accounts off is not a problem to tell: the empty state's link says how to turn them on.
  const o = overview;
  const notice = o.problem && o.problemCode !== "accounts-off" ? [el("ui-callout", { tone: "warning" }, [o.problem])] : [];
  if (o.mailboxes.length === 0) return [...notice, notSetUp(o), help()];
  return [...notice, table(o), small(s.rich("manage", { settings: linkTo(SETTINGS, "settingsLink") }))];
}

function drawBody(): MutationRecord[] {
  return page ? page.body.fill(el("ui-stack", { gap: 3 }, content())) : [];
}

function drawPage(): MutationRecord[] {
  const out: MutationRecord[] = page ? [remove(ROOT_ID, 0)] : [];
  page = build();
  out.push(insert(ROOT_ID, 0, page.root), ...drawBody());
  return out;
}

/** Reads the overview, Refresh disabled meanwhile; a read asked while one runs is skipped. `asked`: by the person (Refresh, Retry). */
async function load(asked: boolean): Promise<void> {
  if (busy) return;
  busy = true;
  if (page) send(setProp(page.toolbar, "items", refreshItems()));
  try {
    const got = await ask("overview", {}, overviewOf, s.t("backendOther"));
    mailboxesRead.end(got.ok ? null : s.t("readFailed", { reason: got.reason }), asked, again(s, () => void load(true)));
    if (got.ok) overview = got.value;
    unread = overview === null;
  } finally {
    busy = false;
    if (page) send(setProp(page.toolbar, "items", refreshItems()), ...drawBody());
  }
}

onViewEvent("changed", () => void load(false));

onEnvironmentChange(({ locale }, changed) => {
  if (!changed.includes("locale")) return;
  s = strings(locale);
  send(...drawPage());
});

onInit(async (_context, init) => {
  s = strings(init.locale);
  send(...drawPage());
  await load(false);
});
