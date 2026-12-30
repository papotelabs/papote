// The Codex plugin's panel for the Dashboard (`dashboard.panel` `status`, titled Codex): OpenAI's
// service status and the Codex CLI's line, in a view the Dashboard hosts in a `ui-slot`. It draws
// only its content (the Dashboard draws the frame and the title) and never sees the layout.
//
// One column (`context.columns` 1): the overall service line and the CLI's line. Two or more: the
// services and the CLI in a two-column `ui-grid` that keeps both columns at any width
// (`fold: false`), the services listing only those that are not operational (else "All systems
// operational") and the open incidents. The CLI not set up (with the one thing to do and where,
// at every width), not usable or not signed in says what to do. The usage limits are said to be
// unreported, in one line. Its headings are one level under the panel's title. No link to the
// Codex tab, which is hidden until the person shows it. `config` is not read: the panel has no
// setting. Each column is a `Region`, drawn again alone when its answer comes. Bundled into
// dist/views/panel.js.

import { panelHeading, serviceLook, servicesPanelPage, servicesPart, sourcePart, startPanel, swapPage, type ServicesPanelPage } from "@papote/plugin/provider";
import { el, send, type ElementNode, type MutationRecord } from "@papote/plugin/view";
import type { CodexCli, StatusRead } from "../shared/types.ts";
import { STATUS_PAGE, cliAbsent, cliPlace, loading, naming, overall, reader, sentence, signInHelp, small, type Source } from "./draw.ts";
import { cliState, isAbsence } from "./model.ts";
import { strings, type Strings } from "./strings.ts";

let s: Strings = strings("en");
let columns = 2;
let cli: Source<CodexCli> = { state: "loading" };
let status: Source<StatusRead> = { state: "loading" };
let page: ServicesPanelPage | null = null;

const narrow = () => columns <= 1;

const services = (): ElementNode => servicesPart(status, naming(s, "readingStatus"), { narrow: narrow(), overall: (st) => overall(st, s), look: serviceLook, statusPage: STATUS_PAGE });

/** The CLI's state in a line or two: its version when usable, else what to do. */
function cliLines(c: CodexCli): ElementNode[] {
  const state = cliState(c);
  // Not set up, as the tab says it, in short.
  if (isAbsence(state)) return cliAbsent(state, s, true);
  if (state === "problem") return [el("ui-text", { tone: "warning", size: "small" }, [sentence(s.t("problem", { problem: c.problem ?? "" }))])];
  if (state === "signedOut") return [el("ui-text", { tone: "danger" }, [s.t("signedOut")]), signInHelp(s)];
  const line = s.t("cliLine", { version: c.version ?? "" }).trim();
  return [el("ui-status", { state: "succeeded" }, [line])];
}

function cliPart(c: CodexCli): ElementNode {
  const parts: ElementNode[] = [];
  // The default level: the Dashboard's slot shifts it by 2, an `h4` under the panel's `h3` title.
  if (!narrow()) parts.push(panelHeading(s.t("cliHeading")));
  parts.push(...cliLines(c));
  if (!narrow()) parts.push(small(s.t("limitsShort")));
  return el("ui-stack", { gap: 2 }, parts);
}

/** The CLI's column; a failed read is the toast and the muted "not loaded" with Retry, as in the tab. */
const codex = (): ElementNode => sourcePart(cli, cliPlace(s), {
  loading: () => loading(s), ok: cliPart, failed: (reason) => sentence(s.t("cliFailed", { reason })),
});

const build = (): ServicesPanelPage => servicesPanelPage(narrow());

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
