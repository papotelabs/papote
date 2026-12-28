// The Gemini plugin's panel for the Dashboard (`dashboard.panel` `status`, titled Gemini): the
// status of Google's Gemini services and the CLI's state, in a view the Dashboard hosts. It draws
// only its content (the Dashboard draws the frame and the title).
//
// One column (`context.columns` 1): the overall service line, then the CLI's version and
// sign-in, or that it is not set up, with the one thing to do and where. Two or more: the
// services and the CLI in a two-column `ui-grid` that keeps both
// columns at any width (`fold: false`), the services listing only those that are not
// operational and the open incidents. The account is never shown here: the panel may be on
// screen while sharing. No link to the Gemini tab, which is hidden until the person shows it.
// `config` is not read. The services and the CLI are `Region`s, each drawn
// again alone when its answer comes. Bundled into dist/views/panel.js.

import { startPanel, servicesPart } from "@papote/plugin/provider";
import { ROOT_ID, el, insert, remove, send, type ElementNode, type MutationRecord } from "@papote/plugin/view";
import type { GeminiAuth, GeminiCli, StatusRead } from "../shared/types.ts";
import {
  Region, STATUS_PAGE, cliAbsent, failure, loading, naming, overall, reader, sentence, signInAdvice, signInBadge, small, type Source,
} from "./draw.ts";
import { cliState, serviceLook, signIn } from "./model.ts";
import { strings, type Strings } from "./strings.ts";

let s: Strings = strings("en");
let columns = 2;
let cli: Source<GeminiCli> = { state: "loading" };
let auth: Source<GeminiAuth> = { state: "loading" };
let status: Source<StatusRead> = { state: "loading" };
let page: { root: ElementNode; servicesBox: Region; cliBox: Region } | null = null;

const narrow = () => columns <= 1;

const services = (): ElementNode => servicesPart(status, naming(s, "readingStatus"), { narrow: narrow(), overall: (st) => overall(st, s), look: serviceLook, statusPage: STATUS_PAGE });

function signInPart(): ElementNode[] {
  if (auth.state === "loading") return [loading(naming(s, "readingAuth"))];
  if (auth.state === "failed") return [failure(sentence(s.t("authFailed", { reason: auth.reason })))];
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
  // The default level: the Dashboard's slot shifts it by 2, an `h4` under the panel's `h3` title.
  const head: ElementNode[] = narrow() ? [] : [el("ui-heading", {}, [s.t("cliHeading")])];
  if (cli.state === "loading") return el("ui-stack", { gap: 2 }, [...head, loading(s)]);
  if (cli.state === "failed") return el("ui-stack", { gap: 2 }, [...head, failure(sentence(s.t("cliFailed", { reason: cli.reason })))]);
  const c = cli.value;
  const state = cliState(c);
  // Not set up, as the tab says it, in short; the sign-in waits for the CLI.
  if (state === "missing" || state === "notGranted") return el("ui-stack", { gap: 2 }, [...head, ...cliAbsent(state, s, true)]);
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
  const root = narrow()
    ? el("ui-stack", { gap: 3 }, [servicesBox.node, cliBox.node])
    : el("ui-grid", { columns: 2, gap: 4, fold: false }, [servicesBox.node, cliBox.node]);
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

startPanel({
  name: "gemini",
  strings,
  setStrings: (next) => { s = next; },
  columns: () => columns,
  setColumns: (next) => { columns = next; },
  redraw,
  readAll,
});
