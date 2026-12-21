// The Codex plugin's panel for the Dashboard (`dashboard.panel` `status`, titled Codex): OpenAI's
// service status and the Codex CLI's line, in a view the Dashboard hosts in a `ui-slot`. It draws
// only its content (the Dashboard draws the frame and the title) and never sees the layout.
//
// One column (`context.columns` 1): the overall service line and the CLI's line. Two or more: the
// services and the CLI in a two-column `ui-grid` that keeps both columns at any width
// (`fold: false`), the services listing only those that are not operational (else "All systems
// operational") and the open incidents. The CLI not found (with the backend's reason under it, at
// every width), not usable or not signed in says what to do. The usage limits are said to be
// unreported, in one line. Its headings are one level under the panel's title. `config` is not
// read: the panel has no setting. Each column is a `Region`, drawn again alone when its answer
// comes. Bundled into dist/views/panel.js.

import {
  ROOT_ID, el, insert, onContext, onEnvironmentChange, onInit, remove, send, workspaceLink, type ElementNode, type MutationRecord,
} from "@papote/plugin/view";
import type { CodexCli, StatusRead } from "../shared/types.ts";
import { Region, STATUS_PAGE, failure, loading, overall, reader, service, signInHelp, small, type Source } from "./draw.ts";
import { cliState, columnsOf, httpsOnly, troubled } from "./model.ts";
import { startRefresher } from "./refresher.ts";
import { strings, type Strings } from "./strings.ts";

let s: Strings = strings("en");
let columns = 2;
let cli: Source<CodexCli> = { state: "loading" };
let status: Source<StatusRead> = { state: "loading" };
let page: { root: ElementNode; servicesBox: Region; cliBox: Region } | null = null;

const narrow = () => columns <= 1;

function services(): ElementNode {
  if (status.state === "loading") return loading(s);
  if (status.state === "failed") return failure(s.t("svcFailed", { reason: status.reason }));
  const st = status.value.status;
  if (narrow()) return overall(st, s);
  // The default level: the Dashboard's slot shifts it by 2, an `h4` under the panel's `h3` title.
  const parts: ElementNode[] = [el("ui-heading", {}, [s.t("servicesHeading")]), overall(st, s)];
  const bad = troubled(st.components);
  if (bad.length > 0) parts.push(el("ui-stack", { gap: 1 }, bad.map((x) => service(x, s))));
  for (const i of st.incidents) {
    const url = httpsOnly(i.url);
    parts.push(url ? el("ui-link", { href: url }, [i.name]) : el("ui-text", { size: "small" }, [i.name]));
  }
  parts.push(el("ui-link", { href: httpsOnly(st.url) ?? STATUS_PAGE }, [s.t("svcLink")]));
  return el("ui-stack", { gap: 2 }, parts);
}

/** The CLI not found, and under it why when the backend said (the program not granted to the plugin, say), as the tab does. */
function missingLines(c: CodexCli): ElementNode[] {
  const line = el("ui-text", { tone: "danger" }, [s.t("notInstalled")]);
  return c.problem ? [el("ui-stack", { gap: 1 }, [line, small(c.problem)])] : [line];
}

/** The CLI's state in a line or two: its version when usable, else what to do. */
function cliLines(c: CodexCli): ElementNode[] {
  const state = cliState(c);
  if (state === "missing") return missingLines(c);
  if (state === "problem") return [el("ui-text", { tone: "warning", size: "small" }, [s.t("problem", { problem: c.problem ?? "" })])];
  if (state === "signedOut") return [el("ui-text", { tone: "danger" }, [s.t("signedOut")]), signInHelp(s)];
  const line = s.t("cliLine", { version: c.version ?? "" }).trim();
  return [el("ui-status", { state: "succeeded" }, [line])];
}

function codex(): ElementNode {
  if (cli.state === "loading") return loading(s);
  if (cli.state === "failed") return failure(s.t("cliFailed", { reason: cli.reason }));
  const parts: ElementNode[] = [];
  if (!narrow()) parts.push(el("ui-heading", {}, [s.t("cliHeading")]));
  parts.push(...cliLines(cli.value));
  if (!narrow()) parts.push(small(s.t("limitsShort")));
  return el("ui-stack", { gap: 2 }, parts);
}

function build(): NonNullable<typeof page> {
  const servicesBox = new Region({});
  const cliBox = new Region({});
  const open = el("ui-link", { href: workspaceLink(["codex"]) }, [s.t("openTab")]);
  const root = narrow()
    ? el("ui-stack", { gap: 3 }, [servicesBox.node, cliBox.node, open])
    : el("ui-grid", { columns: 2, gap: 4, fold: false }, [el("ui-stack", { gap: 2 }, [servicesBox.node, open]), cliBox.node]);
  return { root, servicesBox, cliBox };
}

const drawServices = (): MutationRecord[] => (page ? page.servicesBox.fill(services()) : []);
const drawCli = (): MutationRecord[] => (page ? page.cliBox.fill(codex()) : []);

/** Draws the whole panel again (a new width or locale). */
function redraw(): void {
  const out: MutationRecord[] = page ? [remove(ROOT_ID, 0)] : [];
  page = build();
  out.push(insert(ROOT_ID, 0, page.root), ...drawServices(), ...drawCli());
  send(...out);
}

/** The two sources, each drawn as its answer comes, an overtaken answer dropped. */
const reads = reader({
  cli: (v) => { cli = v; send(...drawCli()); },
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
