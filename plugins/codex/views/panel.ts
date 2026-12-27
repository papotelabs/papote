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

import { serviceLook, servicesPanelPage, servicesPart, startPanel, swapPage, type ServicesPanelPage } from "@papote/plugin/provider";
import { el, send, workspaceLink, type ElementNode, type MutationRecord } from "@papote/plugin/view";
import type { CodexCli, StatusRead } from "../shared/types.ts";
import { STATUS_PAGE, failure, loading, overall, reader, signInHelp, small, type Source } from "./draw.ts";
import { cliState } from "./model.ts";
import { strings, type Strings } from "./strings.ts";

let s: Strings = strings("en");
let columns = 2;
let cli: Source<CodexCli> = { state: "loading" };
let status: Source<StatusRead> = { state: "loading" };
let page: ServicesPanelPage | null = null;

const narrow = () => columns <= 1;

const services = (): ElementNode => servicesPart(status, s, { narrow: narrow(), overall: (st) => overall(st, s), look: serviceLook, statusPage: STATUS_PAGE });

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

const build = (): ServicesPanelPage => servicesPanelPage(narrow(), el("ui-link", { href: workspaceLink(["codex"]) }, [s.t("openTab")]));

const drawServices = (): MutationRecord[] => (page ? page.servicesBox.fill(services()) : []);
const drawCli = (): MutationRecord[] => (page ? page.cliBox.fill(codex()) : []);

/** Draws the whole panel again (a new width or locale). */
function redraw(): void {
  const next = build();
  const out = swapPage(page, next);
  page = next;
  send(...out, ...drawServices(), ...drawCli());
}

/** The two sources, each drawn as its answer comes, an overtaken answer dropped. */
const reads = reader({
  cli: (v) => { cli = v; send(...drawCli()); },
  status: (v) => { status = v; send(...drawServices()); },
});
const readAll = (): Promise<void> => reads.all(false);

startPanel({
  name: "codex",
  strings,
  setStrings: (next) => { s = next; },
  columns: () => columns,
  setColumns: (next) => { columns = next; },
  redraw,
  readAll,
});
