// The Security tab (wiki: Security plugin › The tab; mockup papote/dev#dev-security), run by the
// shell in a Web Worker. Left, the scanners: each one's state, Run, and a link to the plugin's
// settings to turn it on (TruffleHog asks first: it sends secrets to their providers). Right, the
// findings of the last `findings` call (the backend's `scan`), in four sections, with the notes on
// top; each finding names where it is (never a value), what found it, and offers Open in Files,
// Mark safe… (a reason is required) or Take back. While a scanner runs, the tab reads again every
// ten seconds.

import { ROOT_ID, call, el, errorMessage, insert, isObject, onDispose, onInit, onVisibilityChange, poller, remove, send, type Child, type ElementNode, type StatusState, type Tone, type ToolbarItem } from "@papote/plugin/view";

interface Finding {
  id: string;
  kind: string;
  path: string;
  line?: number;
  commit?: string;
  what: string;
  severity?: string;
  foundBy: string[];
  pushed?: boolean;
  verified?: boolean;
  fix?: string;
  link?: string;
  accepted?: { rule: string; reason: string; by?: string; at?: string; path?: string };
}

interface ScanState {
  id: string;
  label: string;
  on: boolean;
  state: string;
  says?: string;
  step?: string | null;
  commit?: string;
  fresh?: boolean;
  findings?: number;
  message?: string;
  via?: string;
}

/** The scanners' Docker image while it is built, or when its last build failed. */
interface ImageState {
  state: "building" | "failed";
  step?: string;
  message?: string;
}

interface Answer {
  findings: Finding[];
  truncated: boolean;
  notes: string[];
  scans: ScanState[];
  image?: ImageState;
}

type Section = "secrets" | "dependencies" | "code" | "infrastructure";

const SECTIONS: { key: Section; label: string; kinds: string[] }[] = [
  { key: "secrets", label: "Secrets", kinds: ["committed", "unignored", "token", "staged", "uncommitted", "history", "remote", "credentialStore", "literal", "secret"] },
  { key: "dependencies", label: "Dependencies", kinds: ["dependency"] },
  { key: "code", label: "Code", kinds: ["code"] },
  { key: "infrastructure", label: "Infrastructure", kinds: ["misconfiguration", "imageVulnerability"] },
];

/** How far a leak has gone, in words, for its card. */
const REACH: Record<string, string> = {
  staged: "Not committed yet: the next commit takes it.",
  uncommitted: "Only on disk: git add would take it.",
  unignored: "Not ignored: git add . would commit it.",
  history: "Removed from the files, still in the history.",
  token: "Committed.",
  committed: "Committed.",
};

const isString = (v: unknown): v is string => typeof v === "string";

/** The answer of the backend as the tab can draw it: what is not the shape it expects is left out. */
function asAnswer(v: unknown): Answer {
  const o = isObject(v) ? v : {};
  const list = (x: unknown): unknown[] => (Array.isArray(x) ? x : []);
  const findings = list(o.findings)
    .filter(isObject)
    .filter((f) => isString(f.id) && isString(f.kind) && isString(f.path) && isString(f.what))
    .map((f) => ({ ...f, foundBy: list(f.foundBy).filter(isString) }) as unknown as Finding);
  const scans = list(o.scans)
    .filter(isObject)
    .filter((x) => isString(x.id) && isString(x.label) && isString(x.state))
    .map((x) => ({ ...x, on: x.on === true }) as unknown as ScanState);
  const image = isObject(o.image) && (o.image.state === "building" || o.image.state === "failed") ? (o.image as unknown as ImageState) : undefined;
  return { findings, scans, notes: list(o.notes).filter(isString), truncated: o.truncated === true, ...(image ? { image } : {}) };
}

const SETTINGS = "papote:settings/plugins/security";
const POLL_MS = 10_000;

let answer: Answer | null = null;
let error: string | null = null;
let section: Section = "secrets";
let showSafe = false;
let loading = false;
let rootNode: ElementNode | null = null;
let marking: Finding | null = null;
let reason = "";
let wholeFolder = false;
let consent = false;
/** The scanners whose details (full message, notes) are open. */
const openScans = new Set<string>();
let allNotes = false;

const message = errorMessage;

/** Reads the findings through `handler` (`findings`, `runAll`), starting `start` first; draws, and
 * reads again later while a scanner runs. */
function load(start: string[] = [], handler = "findings"): Promise<void> {
  request = { start, handler };
  requested = true;
  poll.start();
  return poll.now();
}

/** What the next read asks, and whether a `load` asked it since the last read began. */
let request: { start: string[]; handler: string } = { start: [], handler: "findings" };
let requested = false;

/** Reads when `load` asks, and every `POLL_MS` while a scanner runs or the image builds; it is stopped
 * once nothing runs (and no read is asked), and `load` starts it again. */
const poll = poller<Answer>({
  read: () => {
    const { start, handler } = request;
    request = { start: [], handler: "findings" };
    requested = false;
    loading = true;
    render();
    return call<unknown>(handler, start.length > 0 ? { start } : {}).then(asAnswer);
  },
  onAnswer: (got) => {
    answer = got;
    error = null;
    loading = false;
    render();
    if (!requested && !got.scans.some((s) => s.state === "running") && got.image?.state !== "building") poll.stop();
  },
  onError: (e) => {
    error = message(e);
    loading = false;
    render();
    if (!requested) poll.stop();
  },
  everyMs: POLL_MS,
  readOnStart: false,
});

/** Stops `scanners` (none: every one running), then reads again. */
async function stop(scanners?: string[]): Promise<void> {
  try {
    await call("stop", scanners ? { scanners } : {});
  } catch (e) {
    error = message(e);
  }
  await load();
}

async function mark(finding: Finding): Promise<void> {
  const target = wholeFolder ? { path: folderOf(finding.path) } : { id: finding.id, path: finding.path, what: finding.what };
  try {
    await call("allow", { ...target, reason: reason.trim() });
    marking = null;
    reason = "";
    wholeFolder = false;
    await load();
  } catch (e) {
    error = message(e);
    render();
  }
}

async function takeBack(finding: Finding): Promise<void> {
  const accepted = finding.accepted;
  const target = accepted?.rule === "path" ? { path: accepted.path } : { id: finding.id };
  try {
    await call("revoke", target);
    await load();
  } catch (e) {
    error = message(e);
    render();
  }
}

/** The folder a file is in, ending in `/`; the file itself at the top. */
function folderOf(path: string): string {
  const cut = path.lastIndexOf("/");
  return cut < 0 ? path : path.slice(0, cut + 1);
}

function sectionOf(kind: string): Section {
  return SECTIONS.find((s) => s.kinds.includes(kind))?.key ?? "secrets";
}

function isLeak(kind: string): boolean {
  return sectionOf(kind) === "secrets";
}

/** A scanner's state as a badge on the shared vocabulary, in its words. */
function stateBadge(scan: ScanState): ElementNode {
  const [label, state]: [string, StatusState] = (() => {
    switch (scan.state) {
      case "running":
        return ["running", "running"];
      case "done":
        return scan.fresh ? [`done · ${scan.findings ?? 0}`, "succeeded"] : ["out of date", "warning"];
      case "failed":
        return ["failed", "failed"];
      case "interrupted":
        return ["interrupted", "warning"];
      case "stopped":
        return ["stopped", "stopped"];
      case "unavailable":
        return ["unavailable", "idle"];
      case "notRun":
        return [scan.on ? "not run" : "off", "idle"];
      default:
        return [scan.state, "idle"];
    }
  })();
  return el("ui-status", { state }, [label]);
}

/** The label of a scanner's run button. */
function runLabel(scan: ScanState): string {
  if (scan.state === "notRun") return "Run";
  return scan.state === "unavailable" ? "Try again" : "Run again";
}

/** The buttons and links beside a scanner's name. */
function scannerActions(scan: ScanState): Child[] {
  const actions: Child[] = [];
  if (scan.state === "running") {
    actions.push(el("ui-button", { size: "small", emphasis: "low", tone: "danger", disabled: loading }, ["Stop"], { press: () => void stop([scan.id]) }));
  }
  if (scan.on && scan.state !== "running") {
    const quiet = (scan.state === "done" && scan.fresh) || scan.state === "unavailable";
    actions.push(el("ui-button", { size: "small", emphasis: quiet ? "low" : "high", disabled: loading }, [runLabel(scan)], { press: () => void load([scan.id]) }));
  }
  if (scan.on) return actions;
  if (scan.id === "trufflehog") {
    actions.push(el("ui-button", { size: "small", emphasis: "low" }, ["Turn on…"], { press: () => { consent = true; render(); } }));
  } else {
    actions.push(el("ui-link", { href: SETTINGS }, ["Turn on…"]));
  }
  return actions;
}

/** The longest a scanner's one-line summary gets. */
const SUMMARY_MAX = 140;
/** How many unprefixed notes show before "Show N more". */
const NOTES_VISIBLE = 2;

/** A note, or several notes with one message for different files. */
interface NoteLine {
  text: string;
  files: string[];
}

/** The first sentence of a message, on one line, at most SUMMARY_MAX characters, with an ellipsis when cut. */
function summaryOf(text: string): string {
  const flat = text.trim().split(/\r?\n/)[0] ?? "";
  const sentence = flat.split(/(?<=[.!?])\s/)[0] ?? flat;
  return sentence.length > SUMMARY_MAX ? `${sentence.slice(0, SUMMARY_MAX - 1).trimEnd()}…` : sentence;
}

/** Notes of the form `<path>: <message>` with the same message become one line with the files; the others pass as they are. */
function groupNotes(notes: string[]): NoteLine[] {
  const lines: NoteLine[] = [];
  const byMessage = new Map<string, { path: string; line: NoteLine }[]>();
  const parsed = notes.map((note) => {
    const m = /^(\S+): ([\s\S]+)$/.exec(note);
    return m && m[1] !== undefined && m[2] !== undefined ? { path: m[1], message: m[2] } : null;
  });
  for (const p of parsed) {
    if (p) byMessage.set(p.message, [...(byMessage.get(p.message) ?? []), { path: p.path, line: { text: "", files: [] } }]);
  }
  const done = new Set<string>();
  notes.forEach((note, i) => {
    const p = parsed[i];
    const same = p ? (byMessage.get(p.message) ?? []) : [];
    if (!p || same.length < 2) {
      lines.push({ text: note, files: [] });
    } else if (!done.has(p.message)) {
      done.add(p.message);
      const files = same.map((s) => s.path);
      lines.push({ text: `${p.message} — ${files.length} files`, files });
    }
  });
  return lines;
}

/** The notes that start with a scanner's label and ": " go to that scanner, without it; the rest are left over. */
function splitNotes(notes: string[], scans: ScanState[]): { byScan: Map<string, string[]>; rest: string[] } {
  const byScan = new Map<string, string[]>();
  const rest: string[] = [];
  const longestFirst = [...scans].sort((a, b) => b.label.length - a.label.length);
  for (const note of notes) {
    const owner = longestFirst.find((s) => note.startsWith(`${s.label}: `));
    if (!owner) {
      rest.push(note);
      continue;
    }
    byScan.set(owner.id, [...(byScan.get(owner.id) ?? []), note.slice(owner.label.length + 2)]);
  }
  return { byScan, rest };
}

/** What a scanner row says under its name, if anything. */
function scannerDetail(scan: ScanState): string | undefined {
  if (scan.state === "running" && scan.step) return `${scan.says ?? ""} Now: ${scan.step}.`;
  return scan.message ?? (scan.on ? scan.says : undefined);
}

/** A list of note lines, small, each with its files in a code block when it groups several. */
function noteList(lines: NoteLine[]): ElementNode {
  const items: Child[] = [];
  for (const line of lines) {
    items.push(el("ui-text", { size: "small" }, [line.text]));
    if (line.files.length > 0) items.push(el("ui-code", {}, [line.files.join("\n")]));
  }
  return el("ui-stack", { gap: 1 }, items);
}

function scannerRow(scan: ScanState, notes: string[]): ElementNode {
  const lines: Child[] = [el("ui-row", { gap: 2, align: "center" }, [el("ui-text", { emphasis: scan.on ? "high" : "low" }, [scan.label]), stateBadge(scan), ...scannerActions(scan)])];
  const detail = scannerDetail(scan);
  const failed = scan.state === "failed";
  const noteLines = groupNotes(notes);
  let hasMore = noteLines.length > 0;
  if (detail) {
    const summary = scan.message === undefined ? detail : summaryOf(detail);
    lines.push(el("ui-text", { size: "small", tone: failed ? "danger" : "neutral" }, [summary]));
    if (scan.message !== undefined && scan.message.trim() !== summary) hasMore = true;
  }
  if (scan.via === "docker") lines.push(el("ui-text", { size: "small" }, ["Ran in the scanners Docker image."]));
  if (hasMore) {
    const open = openScans.has(scan.id);
    const withMessage = scan.message !== undefined && scan.message.trim() !== summaryOf(scan.message);
    const closed = withMessage ? "Show details" : `${noteLines.length} ${noteLines.length === 1 ? "note" : "notes"}`;
    const opened = withMessage ? "Hide details" : "Hide notes";
    lines.push(
      el("ui-button", { size: "small", emphasis: "low" }, [open ? opened : closed], {
        press: () => {
          if (open) openScans.delete(scan.id);
          else openScans.add(scan.id);
          render();
        },
      }),
    );
    if (open) {
      if (withMessage && scan.message) lines.push(el("ui-code", {}, [scan.message]));
      if (noteLines.length > 0) lines.push(noteList(noteLines));
    }
  }
  return el("ui-stack", { gap: 1 }, lines);
}

/** `path:line`, or the path alone. */
function placeOf(finding: Pick<Finding, "path" | "line">): string {
  return finding.line ? `${finding.path}:${finding.line}` : finding.path;
}

/** Where a finding is: its place, and the commit that added it when there is one. */
function whereOf(finding: Finding): string {
  if (!finding.commit) return placeOf(finding);
  const added = finding.kind === "history" || finding.kind === "secret" ? "added in " : "";
  return `${placeOf(finding)} · ${added}${finding.commit}`;
}

function findingFacts(finding: Finding): string[] {
  const facts: string[] = [`found by ${finding.foundBy.join(", ")}`];
  if (finding.severity && finding.severity !== "unknown") facts.unshift(finding.severity);
  if (finding.pushed === true) facts.push("pushed");
  if (finding.verified === true) facts.push("confirmed live by its provider");
  return facts;
}

/** The tone of a finding's kind badge. */
function kindTone(finding: Finding): Tone {
  if (finding.accepted) return "neutral";
  return isLeak(finding.kind) ? "danger" : "warning";
}

/** The line that says a finding was marked safe, and by whom. */
function acceptedLine(accepted: NonNullable<Finding["accepted"]>): ElementNode {
  const who = [accepted.by, accepted.at].filter(Boolean).join(" · ");
  const by = who ? ` · ${who}` : "";
  return el("ui-text", { size: "small", tone: "success" }, [`✓ Marked safe: “${accepted.reason}”${by}`]);
}

/** Whether a finding's path is a file of the repository: not absolute, not a drive or URL, not leaving it with `..`. */
function isRepoPath(path: string): boolean {
  return !path.startsWith("/") && !path.includes(":") && !path.split(/[\\/]/).includes("..");
}

/** The links and buttons under a finding. */
function findingActions(finding: Finding): Child[] {
  const actions: Child[] = [];
  if (isRepoPath(finding.path) && finding.kind !== "imageVulnerability") {
    actions.push(el("ui-link", { href: `file:${finding.path}` }, ["Open in Files"]));
  }
  if (finding.link) actions.push(el("ui-link", { href: finding.link }, ["Read more"]));
  if (!finding.accepted) {
    actions.push(el("ui-button", { size: "small", emphasis: "low" }, ["Mark safe…"], { press: () => { marking = finding; reason = ""; wholeFolder = false; render(); } }));
  } else if (finding.accepted.rule !== "line") {
    actions.push(el("ui-button", { size: "small", emphasis: "low" }, ["Take back"], { press: () => void takeBack(finding) }));
  }
  return actions;
}

function findingRow(finding: Finding): ElementNode {
  const lines: Child[] = [
    el("ui-row", { gap: 2, align: "center", wrap: true }, [
      el("ui-badge", { tone: kindTone(finding) }, [finding.kind]),
      el("ui-text", { emphasis: finding.accepted ? "low" : "high" }, [finding.what]),
    ]),
    el("ui-text", { size: "small" }, [`${whereOf(finding)} · ${findingFacts(finding).join(" · ")}`]),
  ];
  const reach = Object.hasOwn(REACH, finding.kind) ? REACH[finding.kind] : undefined;
  if (reach && !finding.accepted) lines.push(el("ui-text", { size: "small" }, [reach]));
  if (finding.fix) lines.push(el("ui-text", { size: "small" }, [`Fix: ${finding.fix}`]));
  if (finding.accepted) lines.push(acceptedLine(finding.accepted));
  lines.push(el("ui-row", { gap: 3, align: "center" }, findingActions(finding)));
  return el("ui-stack", { gap: 1, padBlock: 2 }, lines);
}

function markDialog(finding: Finding): ElementNode {
  const folder = folderOf(finding.path);
  return el(
    "ui-dialog",
    { open: true, title: "Mark safe" },
    [
      el("ui-text", {}, [`${finding.what} · ${placeOf(finding)}`]),
      el("ui-radio-group", {
        label: "What is safe",
        value: wholeFolder ? "folder" : "finding",
        options: [
          { value: "finding", label: "This finding" },
          { value: "folder", label: `Every finding under ${folder}` },
        ],
      }, [], { change: (e) => { wholeFolder = e.value === "folder"; render(); } }),
      el("ui-text-area", { label: "Why it is safe (required)", placeholder: "What you checked: a fixture, a documented test value, a local-only password…", value: reason, rows: 3 }, [], {
        input: (e) => {
          const was = reason.trim() === "";
          reason = e.value;
          if (was !== (reason.trim() === "")) render();
        },
      }),
      el("ui-text", { size: "small" }, ["Kept in .papote/security-allow.json, committed so the team sees it. The finding stays listed, greyed, with your reason."]),
      el("ui-button", { emphasis: "low" }, ["Cancel"], { press: () => { marking = null; render(); } }),
      el("ui-button", { tone: "primary", disabled: reason.trim() === "" }, ["Mark safe"], { press: () => void mark(finding) }),
    ],
    { close: () => { marking = null; render(); } },
  );
}

function consentDialog(): ElementNode {
  return el(
    "ui-dialog",
    { open: true, title: "Turn on TruffleHog?", size: "small" },
    [
      el("ui-text", {}, ["TruffleHog sends each secret it finds in the history to the service it belongs to (GitHub, AWS…) to learn whether it still works, and lists only the ones that do. Those secrets leave this machine."]),
      el("ui-text", { size: "small" }, ["It is turned on in the plugin's settings."]),
      el("ui-button", { emphasis: "low" }, ["Keep it off"], { press: () => { consent = false; render(); } }),
      el("ui-link", { href: SETTINGS }, ["I accept: open the settings"]),
    ],
    { close: () => { consent = false; render(); } },
  );
}

/** The title row: the scan buttons. */
function headRow(scans: ScanState[]): ElementNode {
  const startable = scans.filter((s) => s.on && s.state !== "running" && s.state !== "unavailable").length;
  const running = scans.filter((s) => s.state === "running").length;
  const items: ToolbarItem[] = [
    { key: "again", label: loading ? "Reading…" : "Scan again", disabled: loading, show: "auto" },
    { key: "runAll", label: startable === 0 ? "Run all" : `Run all (${startable})`, tone: "primary", disabled: loading || startable === 0 },
    ...(running > 0 ? [{ key: "stopAll", label: `Stop all (${running})`, tone: "danger" as const, disabled: loading }] : []),
  ];
  const actions: Record<string, () => void> = { again: () => void load(), runAll: () => void load([], "runAll"), stopAll: () => void stop() };
  const headItems: Child[] = [
    el("ui-heading", { level: 1 }, ["Security"]),
    el("ui-toolbar", { label: "Scans", overflowLabel: "More scan actions", items }, [], { press: ({ key }) => { actions[key]?.(); } }),
  ];
  if (startable === 0 && running === 0) headItems.push(el("ui-link", { href: SETTINGS }, ["Turn scanners on…"]));
  return el("ui-row", { gap: 3, align: "center", wrap: true }, headItems);
}

/** The line about the scanners image: its build under way, or why the last one failed. */
function imageLine(image: ImageState): ElementNode {
  if (image.state === "building") {
    return el("ui-row", { gap: 2, align: "center" }, [
      el("ui-spinner", { label: "Building the scanners image" }),
      el("ui-text", { size: "small", tone: "primary" }, [`Building the scanners image… ${image.step ?? ""}`.trim()]),
    ]);
  }
  return el("ui-text", { size: "small", tone: "danger" }, [`The scanners image could not be built: ${image.message ?? "see the scanner's message"}`]);
}

/** The left column: the scanners. */
function scannersColumn(scans: ScanState[], byScan: Map<string, string[]>, image?: ImageState): Child[] {
  const left: Child[] = [el("ui-heading", { level: 3 }, ["Scanners"]), el("ui-text", { size: "small" }, ["The leak checks and the history run at every scan."])];
  if (image) left.push(imageLine(image));
  for (const scan of scans) left.push(scannerRow(scan, byScan.get(scan.id) ?? []));
  left.push(el("ui-text", { size: "small" }, ["A scanner that is off, running or out of date has not looked at the repository as it is now."]));
  return left;
}

/** The right column: the notes, the section chips and the findings of the chosen section. */
function findingsColumn(findings: Finding[], notes: string[]): Child[] {
  const counts = new Map<Section, number>();
  for (const f of findings) if (!f.accepted) counts.set(sectionOf(f.kind), (counts.get(sectionOf(f.kind)) ?? 0) + 1);
  const chips = SECTIONS.map((s) => el("ui-chip", { selected: section === s.key, label: `${s.label} ${counts.get(s.key) ?? 0}` }, [], { press: () => { section = s.key; render(); } }));
  const safeCount = findings.filter((f) => f.accepted).length;
  const shownFindings = findings.filter((f) => sectionOf(f.kind) === section && (showSafe || !f.accepted));

  const right: Child[] = [];
  if (error) right.push(el("ui-text", { tone: "danger" }, [error]));
  const lines = groupNotes(notes);
  if (lines.length > 0) {
    const visible = allNotes ? lines : lines.slice(0, NOTES_VISIBLE);
    const block: Child[] = visible.map((l) => el("ui-text", { size: "small", emphasis: "low" }, [l.text]));
    if (lines.length > NOTES_VISIBLE) {
      const label = allNotes ? "Show fewer" : `Show ${lines.length - NOTES_VISIBLE} more`;
      block.push(el("ui-button", { size: "small", emphasis: "low" }, [label], { press: () => { allNotes = !allNotes; render(); } }));
    }
    right.push(el("ui-stack", { gap: 1 }, block));
  }
  // Names the place `security.findings`: the shell adds its wand, whose one preset, "Investigate all
  // findings", opens a new conversation with security.investigator, the prompt unsent.
  const open = findings.filter((f) => !f.accepted).length;
  right.push(el("ui-row", { gap: 2, align: "center", wrap: true, menu: "security.findings", menuContext: { open: String(open) } }, [...chips, el("ui-checkbox", { label: `Show marked safe (${safeCount})`, checked: showSafe }, [], { change: (e) => { showSafe = e.checked; render(); } })]));
  if (answer === null && !error) {
    right.push(el("ui-spinner", { label: "Reading the repository" }));
  } else if (shownFindings.length === 0) {
    right.push(el("ui-empty", { title: "Nothing found here", text: "Only what the scanners that ran could see: a scanner that is off or out of date says nothing." }));
  } else {
    shownFindings.forEach((f, index) => {
      if (index > 0) right.push(el("ui-divider", {}));
      right.push(findingRow(f));
    });
  }
  if (answer?.truncated) right.push(el("ui-text", { size: "small" }, ["Some findings past a check's limit were left out."]));
  return right;
}

function render(): void {
  const head = headRow(answer?.scans ?? []);
  const { byScan, rest } = splitNotes(answer?.notes ?? [], answer?.scans ?? []);
  const left = scannersColumn(answer?.scans ?? [], byScan, answer?.image);
  const right = findingsColumn(answer?.findings ?? [], rest);

  const body = el("ui-splitter", { label: "Scanners and findings", value: 32, min: 20, max: 50 }, [
    el("ui-scroll", { label: "Scanners" }, [el("ui-stack", { gap: 3, pad: 3 }, left)]),
    el("ui-scroll", { label: "Findings" }, [el("ui-stack", { gap: 2, pad: 3 }, right)]),
  ]);
  const children: Child[] = [head, body];
  if (marking) children.push(markDialog(marking));
  if (consent) children.push(consentDialog());
  const next = el("ui-stack", { gap: 2, pad: 3 }, children);
  if (rootNode) send(remove(ROOT_ID, 0), insert(ROOT_ID, 0, next));
  else send(insert(ROOT_ID, 0, next));
  rootNode = next;
}

onInit(async () => {
  render();
  await load();
});

// Idle, the poller is stopped and would not read on being shown: read again then.
onVisibilityChange((visible) => {
  if (visible && !poll.running) void load();
});

onDispose(() => { poll.stop(); });
