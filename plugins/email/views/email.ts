// The Email tab (`shell.tab` `email`): the mailboxes the plugin can read (the Google and Microsoft
// accounts granted to it, the IMAP servers set in its settings) and how to connect one. It never
// shows a message: reading mail is for agents, through the plugin's tools. Read on start, on
// Refresh, and when the backend says the accounts or the settings changed. Bundled into
// dist/views/email.js.

import {
  ROOT_ID, Region, ask, el, insert, onEnvironmentChange, onInit, onViewEvent, remove, send, setProp, workspaceLink,
  type Child, type ElementNode, type MutationRecord, type ToolbarItem,
} from "@papote/plugin/view";
import { overviewOf, statusLook, type Mailbox, type Overview } from "./model.ts";
import { strings, type Strings } from "./strings.ts";

const ACCOUNTS = workspaceLink(["settings", "security", "connected-accounts"]);
const EXPERIMENTAL = workspaceLink(["settings", "experimental"]);
const SETTINGS = workspaceLink(["settings", "plugins", "plugin", "email"]);
const TWO_STEP = "https://myaccount.google.com/signinoptions/two-step-verification";
const APP_PASSWORDS = "https://myaccount.google.com/apppasswords";

type Source = { state: "loading" } | { state: "ok"; value: Overview } | { state: "failed"; reason: string };

let s: Strings = strings("en");
let source: Source = { state: "loading" };
let busy = false;
let page: ReturnType<typeof build> | null = null;

const small = (children: Child[]) => el("ui-text", { size: "small", emphasis: "low" }, children);
const refreshItems = (): ToolbarItem[] => [{ key: "refresh", label: s.t("refresh"), icon: "refresh-cw", ...(busy ? { disabled: true } : {}) }];

function section(label: string, body: ElementNode): ElementNode {
  return el("ui-panel", { label }, [el("ui-stack", { gap: 3, pad: 4 }, [el("ui-heading", { level: 3 }, [label]), body])]);
}

function build() {
  const body = new Region({ gap: 4, pad: 3 });
  const toolbar = el("ui-page-toolbar", { label: s.t("actions"), overflowLabel: s.t("moreActions"), items: refreshItems() }, [], { press: () => void load() });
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

type LinkKey = "accountsLink" | "experimentalLink" | "settingsLink" | "twoStepLink" | "appPasswordsLink";
const linkTo = (href: string, key: LinkKey) => () => el("ui-link", { href }, [s.t(key)]);

/** Why the accounts could not be listed: one plain sentence when connected accounts are off, else
 * the backend's words. */
function problem(o: Overview): ElementNode | null {
  // In a ui-text, so the link and the full stop after it stay in one line of text.
  if (o.problemCode === "accounts-off") {
    const sentence = el("ui-text", {}, s.rich("accountsOff", { experimental: linkTo(EXPERIMENTAL, "experimentalLink") }));
    return el("ui-callout", { tone: "warning" }, [sentence]);
  }
  return o.problem ? el("ui-callout", { tone: "warning" }, [o.problem]) : null;
}

function mailboxes(o: Overview): ElementNode {
  const parts: ElementNode[] = [];
  const warning = problem(o);
  if (warning) parts.push(warning);
  if (o.mailboxes.length === 0) {
    parts.push(el("ui-empty", { title: s.t("emptyTitle"), text: s.t("emptyText"), icon: "inbox" }));
  } else {
    const columns = [{ label: s.t("colMailbox") }, { label: s.t("colProvider") }, { label: s.t("colAccount"), hideBelow: "regular" as const }, { label: s.t("colState") }];
    parts.push(el("ui-table", { label: s.t("mailboxesHeading"), columns }, o.mailboxes.map(row)));
  }
  return el("ui-stack", { gap: 3 }, parts);
}

function connect(): ElementNode {
  return el("ui-stack", { gap: 3 }, [
    el("ui-text", {}, s.rich("connectAccounts", { accounts: linkTo(ACCOUNTS, "accountsLink") })),
    small(s.rich("connectFlag", { experimental: linkTo(EXPERIMENTAL, "experimentalLink") })),
    el("ui-text", {}, s.rich("connectImap", { settings: linkTo(SETTINGS, "settingsLink") })),
    small([s.t("readOnly")]),
  ]);
}

/** Gmail over IMAP with an app password, in three steps. */
function gmail(): ElementNode {
  return el("ui-stack", { gap: 2 }, [
    el("ui-text", {}, [s.t("gmailIntro")]),
    el("ui-text", {}, s.rich("gmailStep1", { twoStep: linkTo(TWO_STEP, "twoStepLink") })),
    el("ui-text", {}, s.rich("gmailStep2", { appPasswords: linkTo(APP_PASSWORDS, "appPasswordsLink") })),
    el("ui-text", {}, s.rich("gmailStep3", { settings: linkTo(SETTINGS, "settingsLink") })),
  ]);
}

function content(): ElementNode[] {
  const help = [section(s.t("gmailHeading"), gmail()), section(s.t("connectHeading"), connect())];
  if (source.state === "loading") return [el("ui-spinner", { label: s.t("reading") }), ...help];
  if (source.state === "failed") return [el("ui-error-state", { title: s.t("failed", { reason: source.reason }) }), ...help];
  return [section(s.t("mailboxesHeading"), mailboxes(source.value)), ...help];
}

function drawBody(): MutationRecord[] {
  return page ? page.body.fill(el("ui-stack", { gap: 4 }, content())) : [];
}

function drawPage(): MutationRecord[] {
  const out: MutationRecord[] = page ? [remove(ROOT_ID, 0)] : [];
  page = build();
  out.push(insert(ROOT_ID, 0, page.root), ...drawBody());
  return out;
}

/** Reads the overview, Refresh disabled meanwhile; a read asked while one runs is skipped. */
async function load(): Promise<void> {
  if (busy) return;
  busy = true;
  if (page) send(setProp(page.toolbar, "items", refreshItems()));
  try {
    const got = await ask("overview", {}, overviewOf, "the plugin's backend answered something else");
    source = got.ok ? { state: "ok", value: got.value } : { state: "failed", reason: got.reason };
  } finally {
    busy = false;
    if (page) send(setProp(page.toolbar, "items", refreshItems()), ...drawBody());
  }
}

onViewEvent("changed", () => void load());

onEnvironmentChange(({ locale }, changed) => {
  if (!changed.includes("locale")) return;
  s = strings(locale);
  send(...drawPage());
});

onInit(async (_context, init) => {
  s = strings(init.locale);
  send(...drawPage());
  await load();
});
