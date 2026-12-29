// The Codex tab (`shell.tab` `codex`): the OpenAI Codex CLI as the plugin finds it
// (`codex --version`), its sign-in (not read by this plugin: said so, with where Papote checks
// it), the plan and the usage limits (the CLI reports none: said so), and the status of OpenAI's
// services. Read-only, no tool. Each source is read on its own (`cli.inspect`, `status.read`) and
// drawn when its answer comes, so one failing never hides the other. Refresh, the header's one
// action, detects the CLI again and reads both again. Bundled into dist/views/codex.js.

import { drawSource, drawStatusSource, fact, foundCli, refreshItems, section, startTab, statusDetail, swapPage, tabActions } from "@papote/plugin/provider";
import { el, send, type ElementNode, type MutationRecord } from "@papote/plugin/view";
import type { CodexCli, StatusRead } from "../shared/types.ts";
import {
  Region, STATUS_PAGE, cliAbsent, cliPlace, limitsNote, naming, overall, reader, sentence, service, signInHelp, small, type Source,
} from "./draw.ts";
import { cliState, isAbsence } from "./model.ts";
import { strings, type Strings } from "./strings.ts";

let s: Strings = strings("en");
let cli: Source<CodexCli> = { state: "loading" };
let status: Source<StatusRead> = { state: "loading" };
let page: ReturnType<typeof build> | null = null;

function build() {
  const cliBody = new Region({ gap: 2 });
  const authBody = new Region({ gap: 2 });
  const statusBody = new Region({ gap: 3 });
  const readLine = new Region({});
  const toolbar = el("ui-page-toolbar", { label: s.t("actions"), overflowLabel: s.t("moreActions"), items: refreshItems(s, false) }, [], { press: () => void refreshNow() });
  const statusLink = el("ui-link", { href: STATUS_PAGE }, [s.t("svcLink")]);
  const root = el("ui-stack", { gap: 0 }, [
    el("ui-page-header", { title: s.t("title"), icon: "square-terminal", meta: s.t("intro") }, [el("ui-page-meta", {}, [readLine.node]), toolbar]),
    el("ui-stack", { gap: 4, pad: 3 }, [
      section(s.t("cliHeading"), [], cliBody.node),
      el("ui-grid", { columns: 2, gap: 4 }, [
        section(s.t("authHeading"), [], authBody.node),
        section(s.t("limitsHeading"), [], limitsNote(s)),
      ]),
      section(s.t("svcHeading"), [statusLink], statusBody.node),
    ]),
  ]);
  return { root, cliBody, authBody, statusBody, readLine, toolbar, statusLink };
}

function drawCli(c: CodexCli): ElementNode {
  const state = cliState(c);
  // Not set up, with its one remedy: no badge, no fact, no failure.
  if (isAbsence(state)) return el("ui-stack", { gap: 3 }, cliAbsent(state, s));
  const facts = [fact(s.t("factVersion"), c.version ?? s.t("unknown"), Boolean(c.version))];
  if (c.path) facts.push(fact(s.t("factProgram"), c.path, true));
  return foundCli(s, facts, { problem: state === "problem" ? c.problem ?? "" : null, looking: looking() });
}

/** The sign-in, which only a CLI that is found has: read by the backend, or said not to be, never guessed. */
function drawSignIn(): ElementNode {
  if (cli.state !== "ok" || !cli.value.found) return small(s.t("authLater"));
  const c = cli.value;
  if (c.signedIn === false) {
    return el("ui-stack", { gap: 3 }, [
      el("ui-row", {}, [el("ui-status", { state: "failed", icon: "lock" }, [s.t("notSignedIn")])]),
      el("ui-text", { tone: "danger" }, [s.t("signedOut")]),
      signInHelp(s),
    ]);
  }
  if (c.signedIn !== true) return el("ui-stack", { gap: 3 }, [el("ui-row", {}, [el("ui-status", { state: "idle", icon: "circle-help" }, [s.t("notRead")])]), signInHelp(s, "signInNote", true)]);
  return el("ui-stack", { gap: 3 }, [
    el("ui-row", {}, [el("ui-status", { state: "succeeded" }, [s.t("signedIn")])]),
    el("ui-kv", { label: s.t("authHeading") }, [fact(s.t("factSignIn"), c.signInMethod ?? s.t("unknown"))]),
  ]);
}

const drawStatus = (read: StatusRead) =>
  statusDetail(read.status, s, { overall: overall(read.status, s), service: (x) => service(x, s) });

/** The CLI's card and the sign-in's, which the same answer draws. */
const drawCliRegion = (): MutationRecord[] => (page
  ? [...drawSource(page.cliBody, cli, s, drawCli, (r) => sentence(s.t("cliFailed", { reason: r })), cliPlace(s)), ...page.authBody.fill(drawSignIn())]
  : []);
const drawStatusRegion = () => (page ? drawStatusSource(page, status, naming(s, "readingStatus"), drawStatus, STATUS_PAGE) : []);

function drawPage(): MutationRecord[] {
  const next = build();
  const out = swapPage(page, next);
  page = next;
  out.push(...drawCliRegion(), ...drawStatusRegion());
  return out;
}

/** The two sources, each drawn as its answer comes, an overtaken answer dropped. */
const reads = reader({
  cli: (v) => { cli = v; send(...drawCliRegion()); },
  status: (v) => { status = v; send(...drawStatusRegion()); },
});

/** Refresh detects the CLI again (`codex --version`) and reads the status page again. */
const { looking, readAll, refreshNow } = tabActions({ page: () => page, strings: () => s, reads, drawCli: () => drawCliRegion() });

startTab({ name: "codex", strings, setStrings: (next) => { s = next; }, drawPage, readAll });
