// The Codex tab (`shell.tab` `codex`): the OpenAI Codex CLI as the plugin finds it
// (`codex --version`), what it does not report (the sign-in, as this plugin cannot read it; the
// plan and the usage limits, as the CLI reports none), and the status of OpenAI's services.
// Read-only, no tool. Each source is read on its own (`cli.inspect`, `status.read`) and drawn when
// its answer comes, so one failing never hides the other. Refresh reads both again; Look again
// runs `codex --version` again. Bundled into dist/views/codex.js.

import { drawSource, drawStatusSource, refreshItems, section, startTab, statusDetail, swapPage, tabActions } from "@papote/plugin/provider";
import { el, send, type ElementNode, type MutationRecord } from "@papote/plugin/view";
import { DEFAULT_REFRESH_MINUTES, type CodexCli, type StatusRead } from "../shared/types.ts";
import {
  Region, STATUS_PAGE, limitsNote, overall, providersLink, reader, service, signInHelp, small, type Source,
} from "./draw.ts";
import { cliState } from "./model.ts";
import { strings, type Strings } from "./strings.ts";

let s: Strings = strings("en");
let cli: Source<CodexCli> = { state: "loading" };
let status: Source<StatusRead> = { state: "loading" };
let every = DEFAULT_REFRESH_MINUTES;
let page: ReturnType<typeof build> | null = null;

const now = () => Date.now();

function build() {
  const cliBody = new Region({ gap: 2 });
  const statusBody = new Region({ gap: 3 });
  const readLine = new Region({});
  const toolbar = el("ui-page-toolbar", { label: s.t("actions"), overflowLabel: s.t("moreActions"), items: refreshItems(s, false) }, [], { press: () => void refreshNow() });
  const statusLink = el("ui-link", { href: STATUS_PAGE }, [s.t("svcLink")]);
  const lookAgain = el("ui-button", { icon: "refresh-cw", size: "small", emphasis: "low" }, [s.t("lookAgain")], { press: () => void detect() });
  const root = el("ui-stack", { gap: 0 }, [
    el("ui-page-header", { title: s.t("title"), icon: "square-terminal", meta: s.t("intro") }, [el("ui-page-meta", {}, [readLine.node]), toolbar]),
    el("ui-stack", { gap: 4, pad: 3 }, [
      section(s.t("cliHeading"), [lookAgain], cliBody.node),
      el("ui-grid", { columns: 2, gap: 4 }, [
        section(s.t("limitsHeading"), [], limitsNote(s)),
        section(s.t("svcHeading"), [statusLink], statusBody.node),
      ]),
    ]),
  ]);
  return { root, cliBody, statusBody, readLine, lookAgain, toolbar, statusLink };
}

function cliBadges(c: CodexCli, state: ReturnType<typeof cliState>): ElementNode[] {
  const badges = [
    c.found ? el("ui-status", { state: "succeeded" }, [s.t("found")]) : el("ui-status", { state: "failed" }, [s.t("notFound")]),
  ];
  if (c.found && c.signedIn === true) badges.push(el("ui-status", { state: "succeeded" }, [s.t("signedIn")]));
  if (c.found && c.signedIn === false) badges.push(el("ui-status", { state: "failed", icon: "lock" }, [s.t("notSignedIn")]));
  if (state === "problem") badges.push(el("ui-status", { state: "warning" }, [s.t("unusable")]));
  return badges;
}

function cliFacts(c: CodexCli): ElementNode {
  const fact = (label: string, value: string, mono = false) => el("ui-kv-item", { label, ...(mono ? { mono } : {}) }, [value]);
  const facts = [fact(s.t("factVersion"), c.version ?? s.t("unknown"), Boolean(c.version))];
  if (c.path) facts.push(fact(s.t("factProgram"), c.path, true));
  // A sign-in this plugin did not read is said so, never guessed.
  const signIn = c.signedIn === null || c.signedIn === undefined ? s.t("notRead") : (c.signInMethod ?? s.t("unknown"));
  if (c.signedIn !== false) facts.push(fact(s.t("factSignIn"), signIn));
  facts.push(fact(s.t("factPlan"), s.t("notReported")));
  if (typeof c.detectedAt === "number") facts.push(fact(s.t("factDetected"), s.ago(c.detectedAt, now())));
  return el("ui-kv", { label: s.t("cliHeading") }, facts);
}

/** What the person should read under the facts, by the CLI's state. */
function cliAdvice(c: CodexCli, state: ReturnType<typeof cliState>): ElementNode[] {
  if (state === "missing") {
    const out: ElementNode[] = [el("ui-text", { size: "small" }, [s.t("missing")])];
    if (c.problem) out.push(small(c.problem));
    return out;
  }
  if (state === "problem") return [el("ui-text", { tone: "warning" }, [s.t("problem", { problem: c.problem ?? "" })])];
  if (state === "signedOut") return [el("ui-text", { tone: "danger" }, [s.t("signedOut")]), signInHelp(s)];
  if (c.signedIn === null || c.signedIn === undefined) {
    return [el("ui-text", { size: "small", emphasis: "low" }, s.rich("signInNote", { providers: providersLink(s) }))];
  }
  return [];
}

function drawCli(c: CodexCli) {
  const state = cliState(c);
  const parts: ElementNode[] = [el("ui-row", { gap: 2, wrap: true }, cliBadges(c, state))];
  if (c.found) parts.push(cliFacts(c));
  if (looking()) parts.push(el("ui-spinner", { label: s.t("lookingAgain") }));
  parts.push(...cliAdvice(c, state));
  return el("ui-stack", { gap: 3 }, parts);
}

const drawStatus = (read: StatusRead) =>
  statusDetail(read.status, s, { overall: overall(read.status, s), service: (x) => service(x, s), every });

const drawCliRegion = () => (page ? drawSource(page.cliBody, cli, s, drawCli, (r) => s.t("cliFailed", { reason: r })) : []);
const drawStatusRegion = () => (page ? drawStatusSource(page, status, s, drawStatus, STATUS_PAGE) : []);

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

/** Refresh reads both sources again (the CLI is left to a Look again that runs); Look again runs `codex --version` again. */
const { looking, readAll, refreshNow, detect } = tabActions({ page: () => page, strings: () => s, reads, drawCli: () => drawCliRegion() });

startTab({
  name: "codex",
  strings,
  setStrings: (next) => { s = next; },
  drawPage,
  readAll,
  setEvery: (m) => {
    every = m;
    send(...drawStatusRegion());
  },
});
