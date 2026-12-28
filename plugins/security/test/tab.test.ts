// The Security tab against a stand-in shell and backend: the list of scanners and what selecting a
// row filters, the errors and notes on the right, the four sections, Run / Stop, and Mark safe /
// Take back (a reason is required; no value is ever shown).

import { beforeEach, describe, expect, it, vi } from "vitest";
import { FakeShell, type Node } from "./fakeShell.ts";

type Obj = Record<string, unknown>;

const scan = (id: string, label: string, more: Obj = {}): Obj => ({ id, label, on: false, state: "notRun", ...more });

let answer: Obj;
let shell: FakeShell;
let calls: { handler: string; args: Obj }[];
/** What `allow` and `revoke` answer: nothing, unless a test makes them wait or refuse. */
let allow: () => unknown = () => ({});
let revoke: () => unknown = () => ({});

function fixture(): Obj {
  return {
    truncated: false,
    notes: ["The history was read in parts."],
    checks: { state: "done" },
    scans: [
      scan("gitleaks", "Gitleaks", { on: true }),
      scan("dependencies", "The Rust and JavaScript audits", { on: true, state: "done", fresh: true, findings: 1 }),
      scan("semgrep", "Semgrep", { on: true, state: "running", step: "scanning", says: "Reading code." }),
      scan("trufflehog", "TruffleHog"),
    ],
    findings: [
      { id: "aaaaaaaaaaaaaaaa", kind: "committed", path: "config/.env", what: "credential file", foundBy: ["plugin"], pushed: true },
      { id: "bbbbbbbbbbbbbbbb", kind: "token", path: "src/a.rs", line: 4, what: "GitHub token", foundBy: ["plugin"] },
      { id: "cccccccccccccccc", kind: "token", path: "docs/x.md", line: 1, what: "AWS key", foundBy: ["plugin"], accepted: { rule: "id", reason: "documented example", by: "person" } },
      { id: "dddddddddddddddd", kind: "dependency", path: "Cargo.lock", what: "RUSTSEC-1", severity: "high", foundBy: ["dependencies"], link: "https://example.test/x" },
    ],
  };
}

async function start(): Promise<void> {
  calls = [];
  shell = new FakeShell({
    findings: (a) => { calls.push({ handler: "findings", args: a }); return answer; },
    runAll: (a) => { calls.push({ handler: "runAll", args: a }); return answer; },
    stop: (a) => { calls.push({ handler: "stop", args: a }); return {}; },
    allow: (a) => { calls.push({ handler: "allow", args: a }); return allow(); },
    revoke: (a) => { calls.push({ handler: "revoke", args: a }); return revoke(); },
  });
  shell.install();
  vi.resetModules();
  await import("../views/tab.ts");
  shell.init();
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

async function act(n: Node, name: string, payload: unknown = null): Promise<void> {
  shell.event(n, name, payload);
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

const button = (text: string): Node => shell.find("ui-button", (n) => shell.textOf(n) === text);
/** Presses the entry of the scans toolbar that reads `label`. */
async function tool(label: string): Promise<void> {
  const bar = shell.one("ui-page-toolbar", { label: "Scans" });
  const item = (bar.props.items as { key: string; label: string }[]).find((i) => i.label === label);
  if (!item) throw new Error(`the scans toolbar has no entry ${label}`);
  await act(bar, "press", { key: item.key });
}

/** Selects the list's row `key`, as a click on it would. */
async function select(key: string): Promise<void> {
  await act(shell.one("ui-item-list"), "select", { key, selected: [key] });
}

const chips = (): unknown[] => shell.all("ui-chip").map((n) => n.props.label);
/** The spinners' labels: a spinner draws its label as its line. */
const spinners = (): unknown[] => shell.all("ui-spinner").map((n) => n.props.label);
/** Whether `n` holds an element of `tag`. */
const holds = (n: Node, tag: string): boolean => n.children.some((id) => { const c = shell.nodes.get(id); return c !== undefined && (c.tag === tag || holds(c, tag)); });
/** The lines under All scanners that need only a new run: a row with a state badge. */
const rerunLines = (): string[] => shell.all("ui-row").filter((n) => holds(n, "ui-status") && !holds(n, "ui-heading")).map((n) => shell.textOf(n));
const callouts = (): { tone: unknown; title: unknown; text: string }[] => shell.all("ui-callout").map((n) => ({ tone: n.props.tone, title: n.props.title, text: shell.textOf(n) }));

beforeEach(() => {
  answer = fixture();
  allow = () => ({});
  revoke = () => ({});
});

describe("the Security tab", () => {
  it("lists every scanner as a row with its state and open findings, All scanners selected", async () => {
    await start();
    const list = shell.one("ui-item-list");
    expect(list.props.selected).toEqual(["all"]);
    const rows = shell.all("ui-list-item");
    expect(rows.map((n) => n.props.label)).toEqual(["All scanners", "Leak checks", "Gitleaks", "The Rust and JavaScript audits", "Semgrep", "TruffleHog"]);
    expect(rows.map((n) => shell.textOf(n))).toEqual(["3 findings", "done 2 findings", "not run", "done 1 finding", "running", "off"]);
    // "done" is no verdict: never the success state beside open findings.
    expect(shell.all("ui-status").filter((n) => n.props.state === "succeeded")).toEqual([]);
    expect(rows.find((n) => n.props.key === "trufflehog")?.props.dim).toBe(true);
    expect(spinners()).toContain("Semgrep: Reading code. Now: scanning.");
    expect(shell.text()).toContain("The history was read in parts.");
    expect(chips()).toEqual(["Secrets 2", "Dependencies 1", "Code 0", "Infrastructure 0"]);
  });

  it("filters the findings, the chips and the head to the selected row, and back with All", async () => {
    await start();
    await select("dependencies");
    expect(shell.one("ui-item-list").props.selected).toEqual(["dependencies"]);
    expect(chips()).toEqual(["Secrets 0", "Dependencies 1", "Code 0", "Infrastructure 0"]);
    expect(shell.text()).not.toContain("credential file");
    expect(shell.textOf(shell.one("ui-heading"))).toBe("The Rust and JavaScript audits");
    expect(shell.text()).not.toContain("The history was read in parts.");
    await act(button("Run again"), "press");
    expect(calls.at(-1)).toEqual({ handler: "findings", args: { start: ["dependencies"] } });

    await select("plugin");
    expect(chips()).toEqual(["Secrets 2", "Dependencies 0", "Code 0", "Infrastructure 0"]);
    expect(shell.textOf(shell.one("ui-heading"))).toBe("Leak checks");
    expect(shell.text()).toContain("The history was read in parts.");
    expect(spinners()).toEqual([]);

    await select("all");
    expect(chips()).toEqual(["Secrets 2", "Dependencies 1", "Code 0", "Infrastructure 0"]);
    expect(shell.textOf(shell.one("ui-heading"))).toBe("All scanners");
  });

  it("names the place security.findings around the findings toolbar, whose last control is the wand's slot", async () => {
    await start();
    const place = shell.one("ui-stack", { menu: "security.findings" });
    expect(place.props.menuContext).toEqual({ open: "3" });
    const bar = shell.one("ui-page-toolbar", { label: "Findings shown" });
    expect(place.children).toEqual([bar.id]);
    // The wand is drawn after the checkbox, in its row (they wrap together), not on a row of its own under the toolbar.
    const slot = shell.one("ui-row", { wandSlot: true });
    expect(bar.children.at(-1)).toBe(slot.id);
    expect(slot.props.menu).toBeUndefined();
    expect(slot.children.map((id) => shell.nodes.get(id)?.tag)).toEqual(["ui-checkbox"]);
  });

  it("shows the errors and warnings as callouts named under All, and what needs only a new run as one line each", async () => {
    answer = {
      ...fixture(),
      scans: [
        scan("gitleaks", "Gitleaks", { on: true, state: "failed", message: "none of its 22 steps gave a result; the notes say why" }),
        scan("semgrep", "Semgrep", { on: true, state: "done", fresh: false, findings: 0 }),
        scan("osv", "OSV-Scanner", { on: true, state: "interrupted", says: "The last run was cut." }),
        scan("trivyImage", "Trivy (images)", { on: true, state: "unavailable", message: "Docker is not running" }),
        scan("trivyConfig", "Trivy (configuration)", { on: false, state: "unavailable", message: "Docker is not running" }),
      ],
      notes: ["Semgrep's findings are of an older commit: run it again to read the repository as it is now.", "Semgrep could not start: busy.", "The history was read in parts."],
    };
    await start();
    expect(callouts()).toEqual([
      { tone: "danger", title: "Gitleaks: The last run failed", text: "none of its 22 steps gave a result; the notes say why Run again" },
      { tone: "warning", title: "Trivy (images): Not available here", text: "Docker is not running Try again" },
    ]);
    expect(rerunLines()).toEqual(["Semgrep out of date Run again", "OSV-Scanner interrupted Run again"]);
    const osvLine = shell.find("ui-row", (n) => holds(n, "ui-status") && shell.textOf(n).startsWith("OSV-Scanner"));
    await act(shell.find("ui-button", (n) => osvLine.children.includes(n.id)), "press");
    expect(calls.at(-1)).toEqual({ handler: "findings", args: { start: ["osv"] } });
    // The backend's own out-of-date note goes; its other note is the scanner's.
    expect(shell.text()).not.toContain("Semgrep's findings");
    expect(shell.one("ui-disclosure").props).toMatchObject({ label: "Semgrep", detail: "1 note", open: false });

    // Selected, a scanner's own warning is a callout.
    await select("osv");
    expect(callouts()).toEqual([{ tone: "warning", title: "The last run was interrupted", text: "The last run was cut." }]);
    expect(rerunLines()).toEqual([]);
    await select("gitleaks");
    expect(callouts()).toEqual([{ tone: "danger", title: "The last run failed", text: "none of its 22 steps gave a result; the notes say why" }]);
    expect(shell.all("ui-disclosure")).toEqual([]);
    await act(button("Run again"), "press");
    expect(calls.at(-1)).toEqual({ handler: "findings", args: { start: ["gitleaks"] } });
  });

  it("says when the leak checks failed or were cut, under All and the leak checks only", async () => {
    answer = { ...fixture(), checks: { state: "failed", message: "boom" } };
    await start();
    expect(callouts()).toEqual([{ tone: "danger", title: undefined, text: "Leak checks could not run: boom" }]);
    await select("gitleaks");
    expect(callouts()).toEqual([]);
    answer = { ...fixture(), checks: { state: "interrupted", history: { read: 3, total: 9 } } };
    await select("plugin");
    await tool("Scan again");
    expect(callouts().map((c) => c.tone)).toEqual(["warning"]);
    expect(shell.text()).toContain("History: 3 of 9 commits read so far.");
    expect(shell.textOf(shell.find("ui-list-item", (n) => n.props.key === "plugin"))).toContain("interrupted");
    // Under All, cut short is a line with Scan again.
    await select("all");
    expect(callouts()).toEqual([]);
    expect(rerunLines()).toEqual(["Leak checks interrupted Scan again"]);
  });

  it("says once that the leak checks are reading, as a spinner's line", async () => {
    answer = { ...fixture(), checks: { state: "running" } };
    await start();
    expect(spinners().filter((l) => l === "Leak checks: reading the repository…")).toHaveLength(1);
    expect(shell.text()).not.toContain("Leak checks: reading the repository…");
  });

  it("keeps the list wide enough at regular, and at compact makes it one select above the findings", async () => {
    await start();
    expect(shell.one("ui-splitter").props).toMatchObject({ direction: "row", min: 18 });
    shell.init("regular");
    await shell.settle();
    expect(shell.one("ui-splitter").props).toMatchObject({ direction: "row", min: 32 });
    shell.init("compact");
    await shell.settle();
    expect(shell.refused).toEqual([]);
    expect([...shell.all("ui-splitter"), ...shell.all("ui-item-list")]).toEqual([]);
    const picker = (): Node => shell.one("ui-select", { label: "Scanners" });
    expect(picker().props.value).toBe("all");
    expect((picker().props.options as { label: string }[]).map((o) => o.label)).toEqual([
      "All scanners · 3 findings", "Leak checks · done · 2 findings", "Gitleaks · not run", "The Rust and JavaScript audits · done · 1 finding", "Semgrep · running", "TruffleHog · off",
    ]);
    // The select and the findings share one scroll, the select first.
    const scroll = shell.one("ui-scroll");
    expect([...shell.walk(scroll.id)].filter((n) => n.tag === "ui-select" || n.tag === "ui-chip").map((n) => n.tag)[0]).toBe("ui-select");
    const id = picker().id;
    await act(picker(), "change", { value: "dependencies" });
    expect(chips()).toEqual(["Secrets 0", "Dependencies 1", "Code 0", "Infrastructure 0"]);
    expect(picker()).toMatchObject({ id, props: { value: "dependencies" } });
  });

  it("says a scanner that is off has not looked, with the one way to its own setting", async () => {
    answer = { ...fixture(), scans: [scan("osv", "OSV-Scanner"), scan("gitleaks", "Gitleaks", { on: true })] };
    await start();
    await select("osv");
    expect(shell.one("ui-empty").props).toMatchObject({ title: "OSV-Scanner is off", text: "It has not looked at this repository: nothing here says the repository is clean." });
    expect(shell.text()).not.toContain("Nothing found here");
    expect(shell.all("ui-link").map((n) => [n.props.href, shell.textOf(n)])).toEqual([["papote:settings/plugins/security#setting-osv", "Turn on…"]]);
    expect(shell.all("ui-chip")).toEqual([]);
    // A scanner that is on and found nothing says so, with its own actions in its head.
    await select("gitleaks");
    expect(shell.one("ui-empty").props.title).toBe("Nothing found here");
  });

  it("goes back to All when the selected scanner is no longer listed", async () => {
    await start();
    await select("semgrep");
    answer = { ...fixture(), scans: [scan("gitleaks", "Gitleaks", { on: true })] };
    await tool("Scan again");
    expect(shell.one("ui-item-list").props.selected).toEqual(["all"]);
    expect(chips()).toEqual(["Secrets 2", "Dependencies 1", "Code 0", "Infrastructure 0"]);
  });

  it("shows the secrets first, hiding what is marked safe until asked", async () => {
    await start();
    expect(shell.text()).toContain("credential file");
    expect(shell.text()).not.toContain("AWS key");
    await act(shell.one("ui-checkbox"), "change", { checked: true });
    expect(shell.text()).toContain("AWS key");
    expect(shell.text()).toContain("Marked safe: “documented example”");
  });

  it("names each finding's kind, source and buttons in plain words, and links quietly only a file that is there", async () => {
    const gone = { id: "eeeeeeeeeeeeeeee", kind: "history", path: "old/key.pem", commit: "abc1234", what: "private key", foundBy: ["plugin", "gitleaks"] };
    const scanned = { id: "ffffffffffffffff", kind: "secret", path: "src/b.rs", commit: "abc1234", what: "Slack token", foundBy: ["gitleaks"] };
    answer = { ...fixture(), findings: [...(fixture().findings as Obj[]), gone, scanned, { ...gone, id: "9999999999999999", kind: "newKind" }] };
    await start();
    expect(shell.all("ui-badge").map((n) => shell.textOf(n))).toEqual(expect.arrayContaining(["committed file", "token in a file", "in the history", "secret", "newKind"]));
    expect(shell.text()).toContain("found by the leak checks, Gitleaks");
    expect(shell.text()).not.toContain("found by plugin");
    const files = shell.all("ui-link").filter((n) => String(n.props.href).startsWith("file:"));
    // Not what was found in a commit: the file may be gone, and a link that cannot open is no offer.
    expect(files.map((n) => [n.props.href, n.props.emphasis])).toEqual([["file:config/.env", "low"], ["file:src/a.rs", "low"], ["file:old/key.pem", "low"]]);
    // Each is in a small text, so it takes that size.
    expect(files.every((n) => shell.all("ui-text", { size: "small" }).some((t) => t.children.includes(n.id)))).toBe(true);
    expect(shell.all("ui-button").filter((n) => shell.textOf(n) === "Mark safe…").map((n) => n.props.label).slice(0, 2)).toEqual([
      "Mark safe: credential file in config/.env", "Mark safe: GitHub token in src/a.rs:4",
    ]);
    await act(shell.one("ui-checkbox"), "change", { checked: true });
    expect(button("Take back").props.label).toBe("Take back: AWS key in docs/x.md:1");
  });

  it("switches section, and offers Open in Files and Read more", async () => {
    await start();
    expect(shell.all("ui-link").map((n) => n.props.href)).toContain("file:config/.env");
    await act(shell.find("ui-chip", (n) => n.props.label === "Dependencies 1"), "press");
    expect(shell.text()).toContain("RUSTSEC-1");
    expect(shell.text()).not.toContain("credential file");
    expect(shell.all("ui-link").map((n) => n.props.href)).toEqual(expect.arrayContaining(["file:Cargo.lock", "https://example.test/x"]));
  });

  it("runs one scanner with start, and Run all through its own handler", async () => {
    await start();
    expect(shell.all("ui-button").filter((n) => shell.textOf(n) === "Run")).toEqual([]);
    await select("gitleaks");
    await act(button("Run"), "press");
    expect(calls.at(-1)).toEqual({ handler: "findings", args: { start: ["gitleaks"] } });
    await tool("Run all (2)");
    expect(calls.at(-1)?.handler).toBe("runAll");
  });

  it("stops a running scanner, and all of them", async () => {
    await start();
    await act(button("Stop"), "press");
    expect(calls.find((c) => c.handler === "stop")?.args).toEqual({ scanners: ["semgrep"] });
    await tool("Stop all (1)");
    expect(calls.filter((c) => c.handler === "stop").at(-1)?.args).toEqual({});
  });

  it("says the scanners image is being built, with its step, and nothing when it is not", async () => {
    await start();
    expect(spinners().join()).not.toContain("Building the scanners image");
    answer = { ...fixture(), image: { state: "building", step: "building the scanners image (the first time takes several minutes)", tag: "papote-security-scanners:abc" } };
    await tool("Scan again");
    expect(spinners()).toContain("Building the scanners image… building the scanners image (the first time takes several minutes)");
    expect(shell.text()).not.toContain("Building the scanners image");
    // The scanners and the findings are still there.
    expect(shell.all("ui-list-item").map((n) => n.props.label)).toContain("Gitleaks");
    expect(shell.text()).toContain("credential file");
  });

  it("says why the last build of the scanners image failed", async () => {
    await start();
    answer = { ...fixture(), image: { state: "failed", message: "building the scanners image failed: boom" } };
    await tool("Scan again");
    expect(callouts()).toEqual([{ tone: "danger", title: undefined, text: "The scanners image could not be built: building the scanners image failed: boom" }]);
    answer = { ...fixture(), image: { state: "weird" } };
    await tool("Scan again");
    expect(shell.text()).not.toContain("scanners image");
  });

  const form = (): Node => shell.one("ui-form-dialog");
  const openMark = (): Promise<void> => act(shell.all("ui-button").find((n) => shell.textOf(n) === "Mark safe…") as Node, "press");

  it("asks for the reason in a form dialog that cannot be sent without one, then sends it", async () => {
    await start();
    await openMark();
    expect(form().props).toMatchObject({ open: true, title: "Mark safe", submitLabel: "Mark safe", cancelLabel: "Cancel", submitDisabled: true });
    expect(shell.all("ui-dialog")).toEqual([]);
    // The form has its own two buttons: none is hand-made in it.
    expect([...shell.walk(form().id)].filter((n) => n.tag === "ui-button")).toEqual([]);
    expect(shell.textOf(form())).toContain("credential file · config/.env");
    await act(form(), "submit");
    expect(calls.filter((c) => c.handler === "allow")).toEqual([]);
    const area = shell.one("ui-text-area");
    await act(area, "input", { value: "  a fixture  " });
    expect(form().props.submitDisabled).toBe(false);
    // Typing draws nothing of the field again: the caret and the text are the shell's.
    expect(shell.one("ui-text-area")).toMatchObject({ id: area.id, props: { value: "" } });
    await act(form(), "submit");
    expect(calls.find((c) => c.handler === "allow")?.args).toMatchObject({ id: "aaaaaaaaaaaaaaaa", reason: "a fixture" });
    expect(shell.all("ui-form-dialog")).toEqual([]);
  });

  it("is busy while the mark is written, and shows a refusal as the form's error, kept open", async () => {
    let refuse: (why: Error) => void = () => {};
    allow = () => new Promise((_, reject) => { refuse = reject; });
    await start();
    await openMark();
    const area = shell.one("ui-text-area");
    await act(area, "input", { value: "a fixture" });
    shell.event(form(), "submit", null);
    await vi.waitFor(() => { expect(form().props.busy).toBe(true); });
    refuse(new Error("the allowlist is not writable"));
    await shell.settle();
    expect(form().props).toMatchObject({ open: true, error: "the allowlist is not writable" });
    expect(form().props.busy ?? false).toBe(false);
    expect(shell.one("ui-text-area").id).toBe(area.id);
    expect([...shell.all("ui-callout"), ...shell.sent("toast")]).toEqual([]);
    // Sent again as it is, it goes through, and the error goes with the form.
    allow = () => ({});
    await act(form(), "submit");
    expect(shell.all("ui-form-dialog")).toEqual([]);
    await openMark();
    expect(form().props.error ?? null).toBeNull();
    await act(form(), "close", { reason: "button" });
    expect(shell.all("ui-form-dialog")).toEqual([]);
  });

  it("marks a whole folder when asked", async () => {
    await start();
    await openMark();
    await act(shell.one("ui-radio-group"), "change", { value: "folder" });
    await act(shell.one("ui-text-area"), "input", { value: "fixtures" });
    await act(form(), "submit");
    expect(calls.find((c) => c.handler === "allow")?.args).toEqual({ path: "config/", reason: "fixtures" });
  });

  it("takes a mark back by id, but not one on the line, and tells a refusal in a toast", async () => {
    await start();
    await act(shell.one("ui-checkbox"), "change", { checked: true });
    await act(button("Take back"), "press");
    expect(calls.find((c) => c.handler === "revoke")?.args).toEqual({ id: "cccccccccccccccc" });
    revoke = () => { throw new Error("read-only"); };
    await act(button("Take back"), "press");
    expect(shell.sent("toast").map((t) => [t.id, t.tone, t.text])).toEqual([["security-tab-action", "danger", "Could not take the mark back: read-only"]]);
    answer = fixture();
    (answer.findings as Obj[])[2] = { ...(answer.findings as Obj[])[2], accepted: { rule: "line", reason: "r" } };
    await tool("Scan again");
    expect(shell.all("ui-button").filter((n) => shell.textOf(n) === "Take back")).toEqual([]);
  });

  it("asks before TruffleHog is turned on, naming what leaves the machine, and links its own setting", async () => {
    await start();
    await select("trufflehog");
    // Off with nothing listed: the one Turn on is the empty state's, not the head's too.
    expect(shell.one("ui-empty").props.title).toBe("TruffleHog is off");
    const turnOn = shell.all("ui-button").filter((n) => shell.textOf(n) === "Turn on…");
    expect(turnOn).toHaveLength(1);
    await act(turnOn[0] as Node, "press");
    expect(shell.text()).toContain("Those secrets leave this machine");
    expect(shell.all("ui-link").map((n) => n.props.href)).toContain("papote:settings/plugins/security#setting-trufflehog");
    await act(button("Keep it off"), "press");
    expect(shell.all("ui-dialog")).toEqual([]);
  });

  it("puts a scanner's notes on the right without the prefix, folded under All, and groups repeated ones", async () => {
    const files = Array.from({ length: 21 }, (_, i) => `plugins/p${i}/Cargo.lock`);
    answer = {
      ...fixture(),
      notes: [
        ...files.map((f) => `Gitleaks: ${f}: cargo-audit is not granted to Security`),
        "Gitleaks: already grouped (3 files: a, b, c)",
        "Git runs without your global configuration.",
      ],
    };
    await start();
    expect(shell.text()).not.toContain("Gitleaks: ");
    expect(shell.text()).toContain("Git runs without your global configuration.");
    const notes = shell.one("ui-disclosure");
    expect(notes.props).toMatchObject({ label: "Gitleaks", detail: "2 notes", open: false });
    expect(shell.textOf(notes)).toContain("cargo-audit is not granted to Security — 21 files");
    expect(shell.textOf(notes)).toContain("already grouped (3 files: a, b, c)");
    expect(shell.textOf(notes)).toContain("plugins/p20/Cargo.lock");
    expect(shell.text().match(/cargo-audit/g)).toHaveLength(1);
    expect(shell.all("ui-text").filter((n) => n.props.tone === "warning")).toEqual([]);

    // Selected, the scanner's notes are open, then as the person leaves them.
    await select("gitleaks");
    expect(shell.one("ui-disclosure").props).toMatchObject({ label: "Notes", open: true });
    expect(shell.text()).not.toContain("Git runs without your global configuration.");
    await act(shell.one("ui-disclosure"), "toggle", { open: false });
    await select("all");
    await select("gitleaks");
    expect(shell.one("ui-disclosure").props.open).toBe(false);
  });

  it("shortens a failed scanner's message and keeps the whole text behind Details", async () => {
    const full = `Docker could not run Semgrep's image: docker: Error response from daemon: failed to create task for container: exec: "scan": executable file not found in $PATH: unknown. ${"x".repeat(100)}\nsecond line`;
    answer = { ...fixture(), scans: [scan("semgrep", "Semgrep", { on: true, state: "failed", message: full })] };
    await start();
    await select("semgrep");
    const error = shell.one("ui-callout");
    expect(error.props).toMatchObject({ tone: "danger", title: "The last run failed", details: full, detailsLabel: "Show details", hideDetailsLabel: "Hide details" });
    expect(shell.textOf(error).startsWith("Docker could not run")).toBe(true);
    expect(shell.textOf(error).length).toBeLessThanOrEqual(140);
    expect(shell.textOf(error)).toMatch(/…$/);
  });

  it("collapses unprefixed notes past two", async () => {
    answer = { ...fixture(), notes: ["one a", "two b", "three c", "four d"] };
    await start();
    expect(shell.text()).toContain("two b");
    expect(shell.text()).not.toContain("three c");
    await act(button("Show 2 more"), "press");
    expect(shell.text()).toContain("four d");
    expect(shell.all("ui-text").filter((n) => n.props.tone === "warning")).toEqual([]);
  });

  it("tells a failed read in a toast with Retry and says Findings not loaded, and shows no value anywhere", async () => {
    answer = fixture();
    await start();
    expect(JSON.stringify([...shell.nodes.values()])).not.toMatch(/ghp_|AKIA/);
    let broken = true;
    shell = new FakeShell({ findings: () => { if (broken) throw new Error("not a repository"); return answer; } });
    shell.install();
    vi.resetModules();
    await import("../views/tab.ts");
    shell.init();
    await shell.settle();
    expect(shell.sent("toast")).toEqual([expect.objectContaining({ id: "security-tab-findings", tone: "danger", text: "Could not read the findings: not a repository", action: { label: "Retry" } })]);
    expect(shell.one("ui-empty").props).toEqual({ title: "Findings not loaded" });
    expect([...callouts(), ...shell.all("ui-text", { tone: "danger" })]).toEqual([]);
    expect(shell.text()).not.toContain("not a repository");
    broken = false;
    await act(button("Retry"), "press");
    expect(shell.all("ui-empty")).toEqual([]);
    expect(shell.text()).toContain("credential file");
    // A later read that fails keeps what was read, and is told again.
    broken = true;
    await tool("Scan again");
    expect(shell.sent("toast")).toHaveLength(2);
    expect(shell.text()).toContain("credential file");
  });
});
