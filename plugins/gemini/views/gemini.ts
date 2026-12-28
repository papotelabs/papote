// The Gemini tab (`shell.tab` `gemini`): the Gemini CLI (`gemini --version`), how it is signed in
// (the files of ~/.gemini), its quota (none is reported: said so), and the open incidents of
// Google's Gemini services. Read-only, no tool. Each source is read on its own (`cli.inspect`,
// `auth.read`, `status.read`) and drawn when its answer comes, so one failing never hides the
// others. Refresh, the header's one action, detects the CLI again and reads all three again.
// Bundled into dist/views/gemini.js.

import { drawSource, refreshItems, startTab, statusAside, tabActions } from "@papote/plugin/provider";
import { ROOT_ID, el, insert, remove, send, type ElementNode, type MutationRecord } from "@papote/plugin/view";
import type { GeminiAuth, GeminiCli, StatusRead } from "../shared/types.ts";
import {
  Region, STATUS_PAGE, cliAbsent, naming, overall, pluginSettingsLink, providersLink, reader, sentence, service, signInAdvice, signInBadge, small, type Source,
} from "./draw.ts";
import { cliState, httpsOnly, isoMs, signIn } from "./model.ts";
import { strings, type Strings } from "./strings.ts";

let s: Strings = strings("en");
let cli: Source<GeminiCli> = { state: "loading" };
let auth: Source<GeminiAuth> = { state: "loading" };
let status: Source<StatusRead> = { state: "loading" };
let page: ReturnType<typeof build> | null = null;

/** A section of the page: a panel with its heading (level 3), what stands beside it, and its body. */
function section(label: string, beside: ElementNode[], body: ElementNode) {
  return el("ui-panel", { label }, [
    el("ui-stack", { gap: 3, pad: 4 }, [
      el("ui-row", { gap: 2, justify: "between", wrap: true }, [el("ui-heading", { level: 3 }, [label]), ...beside]),
      body,
    ]),
  ]);
}

function quota(): ElementNode {
  return el("ui-stack", { gap: 2 }, [el("ui-status", { state: "idle" }, [s.t("noQuota")]), small(s.t("noQuotaText"))]);
}

function build() {
  const cliBody = new Region({ gap: 2 });
  const authBody = new Region({ gap: 2 });
  const statusBody = new Region({ gap: 3 });
  const readLine = new Region({});
  const toolbar = el("ui-page-toolbar", { label: s.t("actions"), overflowLabel: s.t("moreActions"), items: refreshItems(s, false) }, [], { press: () => void refreshNow() });
  const statusLink = el("ui-link", { href: STATUS_PAGE }, [s.t("svcLink")]);
  const root = el("ui-stack", { gap: 0 }, [
    el("ui-page-header", { title: s.t("title"), icon: "brain", meta: s.t("intro") }, [el("ui-page-meta", {}, [readLine.node]), toolbar]),
    el("ui-stack", { gap: 4, pad: 3 }, [
      section(s.t("cliHeading"), [], cliBody.node),
      el("ui-grid", { columns: 2, gap: 4 }, [
        section(s.t("authHeading"), [], authBody.node),
        section(s.t("quotaHeading"), [], quota()),
      ]),
      section(s.t("svcHeading"), [statusLink], statusBody.node),
    ]),
  ]);
  return { root, cliBody, authBody, statusBody, readLine, toolbar, statusLink };
}

const fact = (label: string, value: string | ReturnType<typeof s.rich>, mono = false) =>
  el("ui-kv-item", { label, ...(mono ? { mono } : {}) }, typeof value === "string" ? [value] : value);

function drawCli(c: GeminiCli): ElementNode {
  const state = cliState(c);
  // Not set up, with its one remedy: no badge, no fact, no failure.
  if (state === "missing" || state === "notGranted") return el("ui-stack", { gap: 3 }, cliAbsent(state, s));
  const badges = [el("ui-status", { state: "succeeded" }, [s.t("found")])];
  if (state === "problem") badges.push(el("ui-status", { state: "warning" }, [s.t("unusable")]));
  const parts: ElementNode[] = [
    el("ui-row", { gap: 2, wrap: true }, badges),
    el("ui-kv", { label: s.t("cliHeading") }, [
      fact(s.t("factVersion"), c.version ?? s.t("unknown"), Boolean(c.version)),
      fact(s.t("factProgram"), s.rich("programWhere", { settings: pluginSettingsLink(s) })),
    ]),
  ];
  if (looking()) parts.push(el("ui-spinner", { label: s.t("lookingAgain") }));
  parts.push(state === "problem"
    ? el("ui-text", { tone: "warning" }, [sentence(s.t("problem", { problem: c.problem ?? "" }))])
    : el("ui-text", { size: "small", emphasis: "low" }, s.rich("cliSub", { providers: providersLink(s.locale) })));
  return el("ui-stack", { gap: 3 }, parts);
}

function envLine(a: GeminiAuth): string {
  if (a.envFile === null) return s.t("noEnvFile");
  return a.envFile.length === 0 ? s.t("noneSet") : s.list(a.envFile);
}

function drawAuth(a: GeminiAuth): ElementNode {
  const sign = signIn(a);
  // Without the CLI, nothing to sign in yet: a missing sign-in is no failure, and what to run waits for the CLI.
  if (cli.state === "ok" && !cli.value.found && sign.state !== "ready") return small(s.t("authLater"));
  const facts = [fact(s.t("factMethod"), sign.method ? s.word("method", sign.method) : s.t("noneSet"))];
  if (sign.from) facts.push(fact(s.t("factFrom"), s.t(sign.from === "settings" ? "fromSettings" : "fromEnvFile"), true));
  // The account is the tab's only: the panel may be on screen while sharing.
  if (sign.method === "oauth-personal" && a.account) facts.push(fact(s.t("factAccount"), a.account));
  facts.push(fact(s.t("factEnvFile"), envLine(a), a.envFile !== null && a.envFile.length > 0));
  return el("ui-stack", { gap: 3 }, [
    el("ui-row", { gap: 2, wrap: true }, [signInBadge(sign, s)]),
    el("ui-kv", { label: s.t("authHeading") }, facts),
    signInAdvice(sign, a.settingsProblem, s),
    small(s.t("envNote")),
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
        small(s.t("incidentMeta", { status: s.word("svc", i.status), impact: i.impact || "–", time: at === null ? "–" : s.time(at) })),
        small(s.t("incidentServices", { services: s.list(i.services) })),
        ...(i.latestUpdate ? [el("ui-text", { size: "small" }, [i.latestUpdate])] : []),
      ]));
    }
  }
  parts.push(small(s.t("svcScope")));
  return el("ui-stack", { gap: 3 }, parts);
}

const drawCliRegion = () => (page ? drawSource(page.cliBody, cli, s, drawCli, (r) => sentence(s.t("cliFailed", { reason: r }))) : []);
const drawAuthRegion = () => (page ? drawSource(page.authBody, auth, naming(s, "readingAuth"), drawAuth, (r) => sentence(s.t("authFailed", { reason: r }))) : []);
const drawStatusRegion = (): MutationRecord[] => (page
  ? [...drawSource(page.statusBody, status, naming(s, "readingStatus"), drawStatus, (r) => s.t("svcFailed", { reason: r })), ...statusAside(page, status, s, STATUS_PAGE)]
  : []);

function drawPage(): MutationRecord[] {
  const out: MutationRecord[] = page ? [remove(ROOT_ID, 0)] : [];
  page = build();
  out.push(insert(ROOT_ID, 0, page.root), ...drawCliRegion(), ...drawAuthRegion(), ...drawStatusRegion());
  return out;
}

const reads = reader({
  // The sign-in is drawn by the CLI's state too: no advice to run a CLI that is not there.
  cli: (v) => { cli = v; send(...drawCliRegion(), ...drawAuthRegion()); },
  auth: (v) => { auth = v; send(...drawAuthRegion()); },
  status: (v) => { status = v; send(...drawStatusRegion()); },
});

/** Refresh detects the CLI again (`gemini --version`) and reads the three sources again, the sign-in once more when the CLI is known. */
const { looking, readAll, refreshNow } = tabActions({ page: () => page, strings: () => s, reads, readExtra: reads.auth, drawCli: () => drawCliRegion() });

startTab({ name: "gemini", strings, setStrings: (next) => { s = next; }, drawPage, readAll, setEvery: () => undefined });
