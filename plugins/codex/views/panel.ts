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

import { servicesPart, startPanel } from "@papote/plugin/provider";
import { ROOT_ID, el, insert, remove, send, type ElementNode, type MutationRecord } from "@papote/plugin/view";
import type { CodexCli, StatusRead } from "../shared/types.ts";
import { Region, STATUS_PAGE, cliAbsent, failure, loading, naming, overall, reader, sentence, signInHelp, small, type Source } from "./draw.ts";
import { cliState, serviceLook } from "./model.ts";
import { strings, type Strings } from "./strings.ts";

let s: Strings = strings("en");
let columns = 2;
let cli: Source<CodexCli> = { state: "loading" };
let status: Source<StatusRead> = { state: "loading" };
let page: { root: ElementNode; servicesBox: Region; cliBox: Region } | null = null;

const narrow = () => columns <= 1;

const services = (): ElementNode => servicesPart(status, naming(s, "readingStatus"), { narrow: narrow(), overall: (st) => overall(st, s), look: serviceLook, statusPage: STATUS_PAGE });

/** The CLI's state in a line or two: its version when usable, else what to do. */
function cliLines(c: CodexCli): ElementNode[] {
  const state = cliState(c);
  // Not set up, as the tab says it, in short.
  if (state === "missing" || state === "notGranted") return cliAbsent(state, s, true);
  if (state === "problem") return [el("ui-text", { tone: "warning", size: "small" }, [sentence(s.t("problem", { problem: c.problem ?? "" }))])];
  if (state === "signedOut") return [el("ui-text", { tone: "danger" }, [s.t("signedOut")]), signInHelp(s)];
  const line = s.t("cliLine", { version: c.version ?? "" }).trim();
  return [el("ui-status", { state: "succeeded" }, [line])];
}

function codex(): ElementNode {
  if (cli.state === "loading") return loading(s);
  if (cli.state === "failed") return failure(sentence(s.t("cliFailed", { reason: cli.reason })));
  const parts: ElementNode[] = [];
  // The default level: the Dashboard's slot shifts it by 2, an `h4` under the panel's `h3` title.
  if (!narrow()) parts.push(el("ui-heading", {}, [s.t("cliHeading")]));
  parts.push(...cliLines(cli.value));
  if (!narrow()) parts.push(small(s.t("limitsShort")));
  return el("ui-stack", { gap: 2 }, parts);
}

function build(): NonNullable<typeof page> {
  const servicesBox = new Region({});
  const cliBox = new Region({});
  const root = narrow()
    ? el("ui-stack", { gap: 3 }, [servicesBox.node, cliBox.node])
    : el("ui-grid", { columns: 2, gap: 4, fold: false }, [servicesBox.node, cliBox.node]);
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

startPanel({
  name: "codex",
  strings,
  setStrings: (next) => { s = next; },
  columns: () => columns,
  setColumns: (next) => { columns = next; },
  redraw,
  readAll: () => reads.all(false),
});
