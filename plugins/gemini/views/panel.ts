// The Gemini plugin's panel for the Dashboard (`dashboard.panel` `status`, titled Gemini): the
// status of Google's Gemini services and the CLI's state, in a view the Dashboard hosts. It draws
// only its content (the Dashboard draws the frame and the title).
//
// One column (`context.columns` 1): the overall service line, then the CLI's version and
// sign-in. Two or more: the services and the CLI in a two-column `ui-grid` that keeps both
// columns at any width (`fold: false`), the services listing only those that are not
// operational and the open incidents. The account is never shown here: the panel may be on
// screen while sharing. `config` is not read. The services and the CLI are `Region`s, each drawn
// again alone when its answer comes. Bundled into dist/views/panel.js.

import {
  ROOT_ID, el, insert, onContext, onEnvironmentChange, onInit, remove, send, workspaceLink, type ElementNode, type MutationRecord,
} from "@papote/plugin/view";
import type { GeminiAuth, GeminiCli, StatusRead } from "../shared/types.ts";
import {
  Region, STATUS_PAGE, failure, loading, overall, pluginSettingsLink, reader, service, signInAdvice, signInBadge, small, type Source,
} from "./draw.ts";
import { cliState, columnsOf, httpsOnly, signIn, troubled } from "./model.ts";
import { startRefresher } from "./refresher.ts";
import { strings, type Strings } from "./strings.ts";

let s: Strings = strings("en");
let columns = 2;
let cli: Source<GeminiCli> = { state: "loading" };
let auth: Source<GeminiAuth> = { state: "loading" };
let status: Source<StatusRead> = { state: "loading" };
let page: { root: ElementNode; servicesBox: Region; cliBox: Region } | null = null;

const narrow = () => columns <= 1;

function services(): ElementNode {
  if (status.state === "loading") return loading(s);
  if (status.state === "failed") return failure(s.t("svcFailed", { reason: status.reason }));
  const st = status.value.status;
  if (narrow()) return overall(st, s);
  const parts: ElementNode[] = [el("ui-heading", { level: 3 }, [s.t("servicesHeading")]), overall(st, s)];
  const bad = troubled(st.components);
  if (bad.length > 0) parts.push(el("ui-stack", { gap: 1 }, bad.map((x) => service(x, s))));
  for (const i of st.incidents) {
    const url = httpsOnly(i.url);
    parts.push(url ? el("ui-link", { href: url }, [i.name]) : el("ui-text", { size: "small" }, [i.name]));
  }
  parts.push(el("ui-link", { href: httpsOnly(st.url) ?? STATUS_PAGE }, [s.t("svcLink")]));
  return el("ui-stack", { gap: 2 }, parts);
}

function signInPart(): ElementNode[] {
  if (auth.state === "loading") return [loading(s)];
  if (auth.state === "failed") return [failure(s.t("authFailed", { reason: auth.reason }))];
  const sign = signIn(auth.value);
  const row: ElementNode[] = [signInBadge(sign, s)];
  if (sign.method) row.push(el("ui-text", { size: "small" }, [s.word("method", sign.method)]));
  const parts: ElementNode[] = [el("ui-row", { gap: 2, wrap: true }, row)];
  if (sign.state === "signedOut" || sign.state === "none" || sign.state === "unreadable") {
    parts.push(signInAdvice(sign, auth.value.settingsProblem, s));
  }
  return parts;
}

function cliPart(): ElementNode {
  const head: ElementNode[] = narrow() ? [] : [el("ui-heading", { level: 3 }, [s.t("cliHeading")])];
  if (cli.state === "loading") return el("ui-stack", { gap: 2 }, [...head, loading(s)]);
  if (cli.state === "failed") return el("ui-stack", { gap: 2 }, [...head, failure(s.t("cliFailed", { reason: cli.reason }))]);
  const c = cli.value;
  if (cliState(c) === "missing") {
    return el("ui-stack", { gap: 1 }, [...head, el("ui-text", { tone: "danger" }, [s.t("notInstalled")]), pluginSettingsLink(s)]);
  }
  const version = c.version ? s.t("panelCli", { version: c.version }) : s.t("panelCliUnknown");
  return el("ui-stack", { gap: 2 }, [
    ...head,
    el("ui-text", c.version ? {} : { tone: "warning" }, [version]),
    ...signInPart(),
    small(s.t("panelQuota")),
  ]);
}

function build(): NonNullable<typeof page> {
  const servicesBox = new Region({});
  const cliBox = new Region({});
  const open = el("ui-link", { href: workspaceLink(["gemini"]) }, [s.t("openTab")]);
  const root = narrow()
    ? el("ui-stack", { gap: 3 }, [servicesBox.node, cliBox.node, open])
    : el("ui-grid", { columns: 2, gap: 4, fold: false }, [el("ui-stack", { gap: 2 }, [servicesBox.node, open]), cliBox.node]);
  return { root, servicesBox, cliBox };
}

const drawServices = (): MutationRecord[] => (page ? page.servicesBox.fill(services()) : []);
const drawCli = (): MutationRecord[] => (page ? page.cliBox.fill(cliPart()) : []);

/** Draws the whole panel again (a new width or locale). */
function redraw(): void {
  const out: MutationRecord[] = page ? [remove(ROOT_ID, 0)] : [];
  page = build();
  out.push(insert(ROOT_ID, 0, page.root), ...drawServices(), ...drawCli());
  send(...out);
}

const reads = reader({
  cli: (v) => { cli = v; send(...drawCli()); },
  auth: (v) => { auth = v; send(...drawCli()); },
  status: (v) => { status = v; send(...drawServices()); },
});
const readAll = (): Promise<void> => reads.all(false);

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
  startRefresher(readAll, () => undefined);
  await readAll();
});
