// The Gemini tab (`shell.tab` `gemini`): the Gemini CLI (`gemini --version`), how it is signed in
// (the files of ~/.gemini), its quota (none is reported: said so), and the open incidents of
// Google's Gemini services. Read-only, no tool. Each source is read on its own (`cli.inspect`,
// `auth.read`, `status.read`) and drawn when its answer comes, so one failing never hides the
// others. Refresh reads all three again; Look again runs `gemini --version` again. Bundled into
// dist/views/gemini.js.

import { ROOT_ID, el, insert, onEnvironmentChange, onInit, remove, send, setProp, type ElementNode, type MutationRecord, type ToolbarItem } from "@papote/plugin/view";
import { DEFAULT_REFRESH_MINUTES, type GeminiAuth, type GeminiCli, type StatusRead } from "../shared/types.ts";
import {
  Region, STATUS_PAGE, failure, loading, overall, pluginSettingsLink, providersLink, reader, service, signInAdvice, signInBadge, small, type Source,
} from "./draw.ts";
import { cliState, httpsOnly, isoMs, signIn } from "./model.ts";
import { startRefresher } from "./refresher.ts";
import { strings, type Strings } from "./strings.ts";

let s: Strings = strings("en");
let cli: Source<GeminiCli> = { state: "loading" };
let auth: Source<GeminiAuth> = { state: "loading" };
let status: Source<StatusRead> = { state: "loading" };
let every = DEFAULT_REFRESH_MINUTES;
let looking = false;
let refreshing = false;
let page: ReturnType<typeof build> | null = null;

const now = () => Date.now();

/** A section of the page: a panel with its heading (level 3), what stands beside it, and its body. */
function section(label: string, beside: ElementNode[], body: ElementNode) {
  return el("ui-panel", { label }, [
    el("ui-stack", { gap: 3, pad: 4 }, [
      el("ui-row", { gap: 2, justify: "between", wrap: true }, [el("ui-heading", { level: 3 }, [label]), ...beside]),
      body,
    ]),
  ]);
}

const refreshItems = (busy: boolean): ToolbarItem[] => [{ key: "refresh", label: s.t("refresh"), icon: "refresh-cw", ...(busy ? { disabled: true } : {}) }];

function quota(): ElementNode {
  return el("ui-stack", { gap: 2 }, [el("ui-status", { state: "idle" }, [s.t("noQuota")]), small(s.t("noQuotaText"))]);
}

function build() {
  const cliBody = new Region({ gap: 2 });
  const authBody = new Region({ gap: 2 });
  const statusBody = new Region({ gap: 3 });
  const readLine = new Region({});
  const toolbar = el("ui-page-toolbar", { label: s.t("actions"), overflowLabel: s.t("moreActions"), items: refreshItems(false) }, [], { press: () => void refreshNow() });
  const statusLink = el("ui-link", { href: STATUS_PAGE }, [s.t("svcLink")]);
  const lookAgain = el("ui-button", { icon: "refresh-cw", size: "small", emphasis: "low" }, [s.t("lookAgain")], { press: () => void detect() });
  const root = el("ui-stack", { gap: 0 }, [
    el("ui-page-header", { title: s.t("title"), icon: "brain", meta: s.t("intro") }, [el("ui-page-meta", {}, [readLine.node]), toolbar]),
    el("ui-stack", { gap: 4, pad: 3 }, [
      section(s.t("cliHeading"), [lookAgain], cliBody.node),
      el("ui-grid", { columns: 2, gap: 4 }, [
        section(s.t("authHeading"), [], authBody.node),
        section(s.t("quotaHeading"), [], quota()),
      ]),
      section(s.t("svcHeading"), [statusLink], statusBody.node),
    ]),
  ]);
  return { root, cliBody, authBody, statusBody, readLine, lookAgain, toolbar, statusLink };
}

const fact = (label: string, value: string | ReturnType<typeof s.rich>, mono = false) =>
  el("ui-kv-item", { label, ...(mono ? { mono } : {}) }, typeof value === "string" ? [value] : value);

function drawCli(c: GeminiCli): ElementNode {
  const state = cliState(c);
  const badges = [c.found ? el("ui-status", { state: "succeeded" }, [s.t("found")]) : el("ui-status", { state: "failed" }, [s.t("notFound")])];
  if (state === "problem") badges.push(el("ui-status", { state: "warning" }, [s.t("unusable")]));
  const parts: ElementNode[] = [el("ui-row", { gap: 2, wrap: true }, badges)];
  if (c.found) {
    const facts = [
      fact(s.t("factVersion"), c.version ?? s.t("unknown"), Boolean(c.version)),
      fact(s.t("factProgram"), s.rich("programWhere", { settings: pluginSettingsLink(s) })),
    ];
    if (typeof c.detectedAt === "number") facts.push(fact(s.t("factDetected"), s.ago(c.detectedAt, now())));
    parts.push(el("ui-kv", { label: s.t("cliHeading") }, facts));
  }
  if (looking) parts.push(el("ui-spinner", { label: s.t("lookingAgain") }));
  if (state === "missing") {
    const command = () => el("ui-code", {}, [s.t("installCommand")]);
    parts.push(el("ui-text", { size: "small" }, s.rich("missing", { command, settings: pluginSettingsLink(s) })));
    if (c.problem) parts.push(small(c.problem));
  } else if (state === "problem") {
    parts.push(el("ui-text", { tone: "warning" }, [s.t("problem", { problem: c.problem ?? "" })]));
  } else {
    parts.push(el("ui-text", { size: "small", emphasis: "low" }, s.rich("cliSub", { providers: providersLink(s) })));
  }
  return el("ui-stack", { gap: 3 }, parts);
}

function envLine(a: GeminiAuth): string {
  if (a.envFile === null) return s.t("noEnvFile");
  return a.envFile.length === 0 ? s.t("noneSet") : s.list(a.envFile);
}

function drawAuth(a: GeminiAuth): ElementNode {
  const sign = signIn(a);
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
  parts.push(small(s.t("svcScope")), small(s.plural("every", every)));
  return el("ui-stack", { gap: 3 }, parts);
}

function draw<T>(region: Region, source: Source<T>, ok: (v: T) => ElementNode, failed: (reason: string) => string): MutationRecord[] {
  if (source.state === "loading") return region.fill(loading(s));
  if (source.state === "failed") return region.fill(failure(failed(source.reason)));
  return region.fill(ok(source.value));
}

const drawCliRegion = () => (page ? draw(page.cliBody, cli, drawCli, (r) => s.t("cliFailed", { reason: r })) : []);
const drawAuthRegion = () => (page ? draw(page.authBody, auth, drawAuth, (r) => s.t("authFailed", { reason: r })) : []);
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
  out.push(insert(ROOT_ID, 0, page.root), ...drawCliRegion(), ...drawAuthRegion(), ...drawStatusRegion());
  return out;
}

const reads = reader({
  cli: (v) => { cli = v; send(...drawCliRegion()); },
  auth: (v) => { auth = v; send(...drawAuthRegion()); },
  status: (v) => { status = v; send(...drawStatusRegion()); },
});

/** Reads the three sources; the CLI is left to a Look again that runs. */
const readAll = (fresh: boolean): Promise<void> => reads.all(fresh, !looking);

/** Refresh: reads the three sources again, the button disabled until they answer. */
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

/** Look again: runs `gemini --version` again, then reads the sign-in again. */
async function detect(): Promise<void> {
  if (looking || !page) return;
  looking = true;
  send(setProp(page.lookAgain, "disabled", true), ...drawCliRegion());
  await reads.cli(true);
  looking = false;
  if (page) send(setProp(page.lookAgain, "disabled", null), ...drawCliRegion());
  await reads.auth();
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
