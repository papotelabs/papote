// The Codex tab (`shell.tab` `codex`): the OpenAI Codex CLI as the plugin finds it
// (`codex --version`), its sign-in (not read by this plugin: said so, with where Papote checks
// it), the plan and the usage limits (the CLI reports none: said so), and the status of OpenAI's
// services. Read-only, no tool. Each source is read on its own (`cli.inspect`, `status.read`) and
// drawn when its answer comes, so one failing never hides the other. Refresh, the header's one
// action, detects the CLI again and reads both again. Bundled into dist/views/codex.js.

import { drawSource, refreshItems, startTab, statusAside, tabActions } from "@papote/plugin/provider";
import { ROOT_ID, el, insert, remove, send, type ElementNode, type MutationRecord } from "@papote/plugin/view";
import type { CodexCli, StatusRead } from "../shared/types.ts";
import {
  Region, STATUS_PAGE, cliAbsent, limitsNote, naming, overall, providersLink, reader, sentence, service, signInHelp, small, type Source,
} from "./draw.ts";
import { cliState, httpsOnly, isoMs } from "./model.ts";
import { strings, type Strings } from "./strings.ts";

let s: Strings = strings("en");
let cli: Source<CodexCli> = { state: "loading" };
let status: Source<StatusRead> = { state: "loading" };
let page: ReturnType<typeof build> | null = null;

/** A section of the page: a panel with its heading (level 3, under the page's title), what stands beside it, and its body. */
function section(label: string, beside: ElementNode[], body: ElementNode) {
  return el("ui-panel", { label }, [
    el("ui-stack", { gap: 3, pad: 4 }, [
      el("ui-row", { gap: 2, justify: "between", wrap: true }, [el("ui-heading", { level: 3 }, [label]), ...beside]),
      body,
    ]),
  ]);
}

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

const fact = (label: string, value: string, mono = false) => el("ui-kv-item", { label, ...(mono ? { mono } : {}) }, [value]);

function drawCli(c: CodexCli): ElementNode {
  const state = cliState(c);
  // Not set up, with its one remedy: no badge, no fact, no failure.
  if (state === "missing" || state === "notGranted") return el("ui-stack", { gap: 3 }, cliAbsent(state, s));
  const badges = [el("ui-status", { state: "succeeded" }, [s.t("found")])];
  if (state === "problem") badges.push(el("ui-status", { state: "warning" }, [s.t("unusable")]));
  const facts = [fact(s.t("factVersion"), c.version ?? s.t("unknown"), Boolean(c.version))];
  if (c.path) facts.push(fact(s.t("factProgram"), c.path, true));
  const parts: ElementNode[] = [el("ui-row", { gap: 2, wrap: true }, badges), el("ui-kv", { label: s.t("cliHeading") }, facts)];
  if (looking()) parts.push(el("ui-spinner", { label: s.t("lookingAgain") }));
  parts.push(state === "problem"
    ? el("ui-text", { tone: "warning" }, [sentence(s.t("problem", { problem: c.problem ?? "" }))])
    : el("ui-text", { size: "small", emphasis: "low" }, s.rich("cliSub", { providers: providersLink(s.locale) })));
  return el("ui-stack", { gap: 3 }, parts);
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

function drawStatus(read: StatusRead): ElementNode {
  const st = read.status;
  const parts: ElementNode[] = [overall(st, s), el("ui-stack", { gap: 1 }, st.components.map((x) => service(x, s)))];
  if (st.incidents.length > 0) {
    parts.push(el("ui-heading", { level: 4 }, [s.t("incidents")]));
    for (const i of st.incidents) {
      const at = isoMs(i.updatedAt);
      const url = httpsOnly(i.url);
      parts.push(el("ui-stack", { gap: 1 }, [
        url ? el("ui-link", { href: url }, [i.name]) : el("ui-text", { emphasis: "high" }, [i.name]),
        small(s.t("incidentMeta", { status: s.word("inc", i.status), impact: i.impact || "–", time: at === null ? "–" : s.time(at) })),
        ...(i.latestUpdate ? [el("ui-text", { size: "small" }, [i.latestUpdate])] : []),
      ]));
    }
  }
  return el("ui-stack", { gap: 3 }, parts);
}

/** The CLI's card and the sign-in's, which the same answer draws. */
const drawCliRegion = (): MutationRecord[] => (page
  ? [...drawSource(page.cliBody, cli, s, drawCli, (r) => sentence(s.t("cliFailed", { reason: r }))), ...page.authBody.fill(drawSignIn())]
  : []);
const drawStatusRegion = (): MutationRecord[] => (page
  ? [...drawSource(page.statusBody, status, naming(s, "readingStatus"), drawStatus, (r) => s.t("svcFailed", { reason: r })), ...statusAside(page, status, s, STATUS_PAGE)]
  : []);

function drawPage(): MutationRecord[] {
  const out: MutationRecord[] = page ? [remove(ROOT_ID, 0)] : [];
  page = build();
  out.push(insert(ROOT_ID, 0, page.root), ...drawCliRegion(), ...drawStatusRegion());
  return out;
}

/** The two sources, each drawn as its answer comes, an overtaken answer dropped. */
const reads = reader({
  cli: (v) => { cli = v; send(...drawCliRegion()); },
  status: (v) => { status = v; send(...drawStatusRegion()); },
});

/** Refresh detects the CLI again (`codex --version`) and reads the status page again. */
const { looking, readAll, refreshNow } = tabActions({ page: () => page, strings: () => s, reads, readExtra: () => Promise.resolve(), drawCli: () => drawCliRegion() });

startTab({ name: "codex", strings, setStrings: (next) => { s = next; }, drawPage, readAll, setEvery: () => undefined });
