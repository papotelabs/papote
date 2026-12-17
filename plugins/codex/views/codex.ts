// The Codex tab (`shell.tab` `codex`): the OpenAI Codex CLI as the plugin finds it
// (`codex --version`), what it does not report (the sign-in, as this plugin cannot read it; the
// plan and the usage limits, as the CLI reports none), and the status of OpenAI's services.
// Read-only, no tool. Each source is read on its own (`cli.inspect`, `status.read`) and drawn when
// its answer comes, so one failing never hides the other. Refresh reads both again; Look again
// runs `codex --version` again. Bundled into dist/views/codex.js.

import { ROOT_ID, el, insert, onEnvironmentChange, onInit, remove, send, setProp, type ElementNode, type MutationRecord, type ToolbarItem } from "@papote/plugin/view";
import { DEFAULT_REFRESH_MINUTES, type CodexCli, type StatusRead } from "../shared/types.ts";
import {
  Region, failure, limitsNote, loading, overall, providersLink, reader, service, signInHelp, small, STATUS_PAGE, type Source,
} from "./draw.ts";
import { cliState, httpsOnly, isoMs } from "./model.ts";
import { startRefresher } from "./refresher.ts";
import { strings, type Strings } from "./strings.ts";

let s: Strings = strings("en");
let cli: Source<CodexCli> = { state: "loading" };
let status: Source<StatusRead> = { state: "loading" };
let every = DEFAULT_REFRESH_MINUTES;
let looking = false;
let refreshing = false;
let page: ReturnType<typeof build> | null = null;

const now = () => Date.now();

/** A section of the page: a panel with its heading (level 3, under the page's title), what stands beside it, and its body. */
function section(label: string, beside: ElementNode[], body: ElementNode) {
  return el("ui-panel", { label }, [
    el("ui-stack", { gap: 3, pad: 4 }, [
      el("ui-row", { gap: 2, justify: "between", wrap: true }, [el("ui-heading", { level: 3 }, [label]), ...beside]),
      body,
    ]),
  ]);
}

/** The header's one action, Refresh, disabled while a refresh runs. */
const refreshItems = (busy: boolean): ToolbarItem[] => [{ key: "refresh", label: s.t("refresh"), icon: "refresh-cw", ...(busy ? { disabled: true } : {}) }];

function build() {
  const cliBody = new Region({ gap: 2 });
  const statusBody = new Region({ gap: 3 });
  const readLine = new Region({});
  const toolbar = el("ui-page-toolbar", { label: s.t("actions"), overflowLabel: s.t("moreActions"), items: refreshItems(false) }, [], { press: () => void refreshNow() });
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
  if (looking) parts.push(el("ui-spinner", { label: s.t("lookingAgain") }));
  parts.push(...cliAdvice(c, state));
  return el("ui-stack", { gap: 3 }, parts);
}

function drawStatus(read: StatusRead) {
  const st = read.status;
  const parts: ElementNode[] = [
    overall(st, s),
    el("ui-stack", { gap: 1 }, st.components.map((x) => service(x, s))),
  ];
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
  const updated = isoMs(st.updatedAt);
  const asked = s.plural("every", every);
  const foot = updated === null ? asked : s.t("statusFoot", { time: s.time(updated), every: asked });
  parts.push(small(st.incidents.length === 0 ? s.t("footNoIncident", { foot }) : foot));
  return el("ui-stack", { gap: 3 }, parts);
}

function draw<T>(region: Region, source: Source<T>, ok: (v: T) => ElementNode, failed: (reason: string) => string): MutationRecord[] {
  if (source.state === "loading") return region.fill(loading(s));
  if (source.state === "failed") return region.fill(failure(failed(source.reason)));
  return region.fill(ok(source.value));
}

const drawCliRegion = () => (page ? draw(page.cliBody, cli, drawCli, (r) => s.t("cliFailed", { reason: r })) : []);
function drawStatusRegion(): MutationRecord[] {
  if (!page) return [];
  const out = draw(page.statusBody, status, drawStatus, (r) => s.t("svcFailed", { reason: r }));
  if (status.state === "ok") {
    out.push(
      ...page.readLine.fill(small(s.t("readAt", { time: s.time(status.value.readAt) }))),
      setProp(page.statusLink, "href", httpsOnly(status.value.status.url) ?? STATUS_PAGE),
    );
  }
  return out;
}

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

/** Reads both sources; the CLI is left to a Look again that runs. */
const readAll = (fresh: boolean): Promise<void> => reads.all(fresh, !looking);

/** Refresh: reads both sources again, the button disabled until they answer. */
async function refreshNow(): Promise<void> {
  if (refreshing || !page) return;
  refreshing = true;
  send(setProp(page.toolbar, "items", refreshItems(true)));
  try {
    await readAll(true);
  } finally {
    refreshing = false;
    if (page) send(setProp(page.toolbar, "items", refreshItems(false)));
  }
}

/** Look again: `codex --version` is run again. */
async function detect(): Promise<void> {
  if (looking || !page) return;
  looking = true;
  send(setProp(page.lookAgain, "disabled", true), ...drawCliRegion());
  await reads.cli(true);
  looking = false;
  if (page) send(setProp(page.lookAgain, "disabled", null), ...drawCliRegion());
}

onEnvironmentChange(({ locale }, changed) => {
  if (!changed.includes("locale")) return;
  s = strings(locale);
  send(...drawPage());
});

onInit(async (_context, init) => {
  s = strings(init.locale);
  send(...drawPage());
  startRefresher(() => readAll(false), (m) => {
    every = m;
    send(...drawStatusRegion());
  });
  await readAll(false);
});
