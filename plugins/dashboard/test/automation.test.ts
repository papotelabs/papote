// An automated note's pure decisions (views/automation.ts): reading `config.automation`, the form's
// checks, the core's state checked before it is drawn, and the status line of every panel state
// (wiki: Automated notes › Panel states), with the next run in local time, relative within a week.

import { describe, expect, it } from "vitest";
import { agentLine, asState, automationFrom, automationOf, characters, draftOf, draftProblems, isTime, statusOf, type Automation, type Known } from "../views/automation.ts";
import { words } from "../views/strings.ts";

const w = words("en");
/** A local time of December 2026: the tests hold in any time zone. */
const at = (day: number, hour: number, minute: number) => new Date(2026, 11, day, hour, minute).getTime();
const NOW = at(14, 12, 0);
const daily: Automation = { prompt: "Recap the news.", agent: "assistant", trigger: { kind: "daily", at: "07:30" } };
const known = (state?: Record<string, unknown>, more: Partial<Known> = {}): Known => ({
  ready: true,
  state: state === undefined ? undefined : (asState({ key: "p_n", approved: true, hash: "h1", ...state }) ?? undefined),
  refused: undefined,
  unavailable: null,
  wasApproved: false,
  ...more,
});
const status = (state?: Record<string, unknown>, more: Partial<Known> = {}, a = daily) => statusOf(w, a, known(state, more), NOW);

describe("a Note's automation", () => {
  it("is read from the config with each trigger, and is none for a plain note or a shape the backend refuses", () => {
    expect(automationOf({ text: "hi" })).toBeNull();
    expect(automationOf({ automation: { ...daily, provider: "anthropic", model: "balanced", effort: "low", approval: "never-ask" } })).toEqual({ ...daily, provider: "anthropic", model: "balanced", effort: "low" });
    for (const trigger of [{ kind: "manual" }, { kind: "start" }, { kind: "every", hours: 1 }, { kind: "every", hours: 168 }, { kind: "daily", at: "23:59" }]) {
      expect(automationOf({ automation: { ...daily, trigger } })?.trigger).toEqual(trigger);
    }
    for (const trigger of [undefined, "daily", {}, { kind: "hourly" }, { kind: "every" }, { kind: "every", hours: 0 }, { kind: "every", hours: 169 }, { kind: "every", hours: 2.5 }, { kind: "daily", at: "7:30" }, { kind: "daily", at: "24:00" }]) {
      expect(automationOf({ automation: { ...daily, trigger } })).toBeNull();
    }
    for (const bad of [null, "x", [], { prompt: 3, agent: "a", trigger: { kind: "manual" } }, { prompt: "p", agent: " ", trigger: { kind: "manual" } }]) {
      expect(automationOf({ automation: bad })).toBeNull();
    }
    expect(agentLine({ ...daily, provider: "anthropic", model: "balanced", effort: "low" })).toBe("assistant · anthropic · balanced · low");
    expect(agentLine(daily)).toBe("assistant");
  });

  it("writes a time HH:MM, 24-hour, both parts two digits", () => {
    for (const ok of ["00:00", "07:30", "19:05", "23:59"]) expect(isTime(ok)).toBe(true);
    for (const bad of ["7:30", "24:00", "07:60", "07h30", "07:30 ", "", "0730"]) expect(isTime(bad)).toBe(false);
  });
});

describe("the form's draft", () => {
  it("starts from the automation, or from a manual trigger run by the Assistant", () => {
    expect(draftOf("Note", null)).toEqual({ title: "Note", prompt: "", chip: { agent: "assistant" }, kind: "manual", hours: 24, at: "07:30" });
    const d = draftOf("Markets", { ...daily, provider: "anthropic", model: "balanced", effort: "low", trigger: { kind: "every", hours: 6 } });
    expect(d).toMatchObject({ prompt: "Recap the news.", chip: { agent: "assistant", provider: "anthropic", model: "balanced", effort: "low" }, kind: "every", hours: 6 });
    // An effort the chip does not know keeps the agent alone.
    expect(draftOf("x", { ...daily, effort: "extreme" }).chip).toEqual({ agent: "assistant" });
  });

  it("is refused without a prompt, over 4,000 characters, or with hours or a time out of range, each field apart", () => {
    const d = (over: object) => ({ ...draftOf("Note", daily), ...over });
    expect(draftProblems(d({}))).toEqual({});
    expect(draftProblems(d({ prompt: "  \n" }))).toEqual({ prompt: { key: "promptEmpty" } });
    // Counted in characters, as the backend does: 4,000 emoji are 8,000 UTF-16 units.
    expect(characters("😀".repeat(4000))).toBe(4000);
    expect(draftProblems(d({ prompt: "😀".repeat(4000) }))).toEqual({});
    expect(draftProblems(d({ prompt: "é".repeat(4001) }))).toEqual({ prompt: { key: "promptTooLong", vars: { count: 4001, max: 4000 } } });
    for (const hours of [0, 169, 2.5, null, Number.NaN]) expect(draftProblems(d({ kind: "every", hours }))).toEqual({ hours: { key: "hoursBad" } });
    expect(draftProblems(d({ kind: "every", hours: 168 }))).toEqual({});
    for (const time of ["7:30", "24:00", "soon"]) expect(draftProblems(d({ kind: "daily", at: time }))).toEqual({ time: { key: "timeBad" } });
    // Several at once; the hours and the time are checked only for the trigger that uses them.
    expect(draftProblems(d({ prompt: "", kind: "daily", at: "soon" }))).toEqual({ prompt: { key: "promptEmpty" }, time: { key: "timeBad" } });
    expect(draftProblems(d({ kind: "manual", hours: null, at: "soon" }))).toEqual({});
  });

  it("saves only what the chip set, and the trigger's own field", () => {
    const d = draftOf("Note", null);
    expect(automationFrom({ ...d, prompt: "p" })).toEqual({ prompt: "p", agent: "assistant", trigger: { kind: "manual" } });
    expect(automationFrom({ ...d, prompt: "p", chip: { agent: "wiki.writer", model: "balanced" }, kind: "every", hours: 6 })).toEqual({ prompt: "p", agent: "wiki.writer", model: "balanced", trigger: { kind: "every", hours: 6 } });
    expect(automationFrom({ ...d, prompt: "p", kind: "daily", at: " 19:05 " }).trigger).toEqual({ kind: "daily", at: "19:05" });
    expect(automationFrom({ ...d, prompt: "p", kind: "start" }).trigger).toEqual({ kind: "start" });
  });
});

describe("the core's state, checked", () => {
  it("is refused without a key, an approval and a hash, and loses the parts of another shape", () => {
    for (const bad of [null, 1, "x", [], {}, { key: "p", approved: "yes", hash: "h" }, { key: "p", approved: true }, { key: 1, approved: true, hash: "h" }]) expect(asState(bad)).toBeNull();
    const s = asState({
      key: "p", approved: true, hash: "h", nextDue: "soon", skipped: Number.NaN,
      running: { startedAt: "now", conversation: "c_1" }, last: { startedAt: 1, endedAt: 2, ok: "yes", conversation: "c_1" }, blocked: { name: "x" }, extra: 1,
    });
    expect(s).toEqual({ key: "p", approved: true, hash: "h" });
    const whole = { key: "p", approved: false, hash: "h", running: { startedAt: 1, conversation: "c_1" }, last: { startedAt: 1, endedAt: 2, ok: false, error: "Stopped", conversation: "c_0" }, nextDue: 3, skipped: 4, blocked: { reason: "unknownAgent", name: "x" } };
    expect(asState(whole)).toEqual(whole);
  });
});

describe("the status line of each panel state", () => {
  it("Never run: the next run, or how a manual or at-start one runs", () => {
    expect(status({ nextDue: at(14, 19, 30) })).toMatchObject({ kind: "never", state: "idle", word: "wordNever", text: `Not run yet. Next: today ${w.time(at(14, 19, 30))}.`, runnable: true, approvable: false, running: false });
    expect(status({}, {}, { ...daily, trigger: { kind: "manual" } }).text).toBe("Not run yet. Runs when you press Run now.");
    expect(status({}, {}, { ...daily, trigger: { kind: "start" } }).text).toBe("Not run yet. Runs at the next Papote start.");
    expect(status({}).text).toBe("Not run yet.");
  });

  it("Running: since when and with which agent, its run to open, Run now held", () => {
    const s = status({ running: { startedAt: at(14, 7, 30), conversation: "c_01RUN" }, last: { startedAt: 1, endedAt: 2, ok: true, conversation: "c_old" } });
    expect(s).toMatchObject({ kind: "running", state: "running", text: `Running since ${w.time(at(14, 7, 30))} with assistant…`, conversation: "c_01RUN", running: true, since: w.time(at(14, 7, 30)), runnable: false });
  });

  it("Done and Failed: when, why, the next run, the last run to open", () => {
    const last = { startedAt: at(14, 7, 30), endedAt: at(14, 7, 31), conversation: "c_01LAST" };
    const next = at(15, 7, 30);
    expect(status({ last: { ...last, ok: true }, nextDue: next })).toMatchObject({ kind: "done", state: "succeeded", text: `Updated today ${w.time(last.endedAt)}. Next: tomorrow ${w.time(next)}.`, conversation: "c_01LAST", runnable: true });
    expect(status({ last: { ...last, ok: false, error: "Turn cap reached: 100 of 100 steps" }, nextDue: next })).toMatchObject({
      kind: "failed", state: "failed", text: `Failed today ${w.time(last.endedAt)}: Turn cap reached: 100 of 100 steps. Next: tomorrow ${w.time(next)}.`, runnable: true,
    });
    expect(status({ last: { ...last, ok: false } }).text).toBe(`Failed today ${w.time(last.endedAt)}.`);
    // A conversation id of another shape is no link.
    expect(status({ last: { ...last, ok: true, conversation: "../settings" } }).conversation).toBeUndefined();
  });

  it("Skipped: the due time skipped, and a failure of the run that was going is not hidden", () => {
    expect(status({ skipped: at(14, 7, 30), last: { startedAt: 1, endedAt: at(14, 7, 20), ok: true, conversation: "c_1" } })).toMatchObject({
      kind: "skipped", state: "warning", text: `Skipped at ${w.time(at(14, 7, 30))}: the previous run was still going.`, runnable: true, conversation: "c_1",
    });
    expect(status({ skipped: at(13, 7, 30), last: { startedAt: 1, endedAt: at(13, 8, 0), ok: false, error: "Stopped", conversation: "c_1" } }).text).toBe(
      `Skipped yesterday ${w.time(at(13, 7, 30))}: the previous run was still going. Failed yesterday ${w.time(at(13, 8, 0))}: Stopped.`,
    );
  });

  it("Not running here and Changed: not approved, told apart by whether it ran or was approved here", () => {
    expect(status({ approved: false })).toMatchObject({ kind: "not-here", state: "idle", text: "Not running on this computer.", approvable: true, runnable: true });
    const changed = { kind: "changed", state: "pending", text: "Changed outside Papote: approve to run it here.", approvable: true, runnable: true };
    expect(status({ approved: false, last: { startedAt: 1, endedAt: 2, ok: true, conversation: "c_1" } })).toMatchObject(changed);
    expect(status({ approved: false }, { wasApproved: true })).toMatchObject(changed);
  });

  it("Cannot run: the core's reason in words, with where to fix it", () => {
    const blocked = (reason: string, name?: string) => status({ blocked: { reason, ...(name === undefined ? {} : { name }) } });
    expect(blocked("noCapability")).toMatchObject({ kind: "cannot", state: "error", text: "The Dashboard plugin may not run agents: grant it “Runs agents on its own”.", link: { href: "papote:settings/plugins/dashboard" }, runnable: false, approvable: false });
    expect(blocked("unknownAgent", "wiki.writer")).toMatchObject({ text: "The agent wiki.writer is not in this workspace.", link: { href: "papote:settings/agents", label: "Settings › Agents" } });
    expect(blocked("providerNotConfigured", "Anthropic")).toMatchObject({ text: "Anthropic is not configured.", link: { href: "papote:settings/providers", label: "Settings › Providers" } });
    expect(blocked("providerNotConfigured").text).toBe("The agent's provider is not configured.");
    expect(blocked("noFolder")).toMatchObject({ text: "This workspace has no folder, or its folder is gone.", link: { href: "papote:settings/this-workspace" } });
    expect(blocked("pluginUnavailable").link?.href).toBe("papote:settings/plugins/dashboard");
    expect(blocked("somethingNew").text).toBe("It cannot run now: somethingNew.");
    // Blocked and not approved: it cannot run, whatever is approved.
    expect(status({ approved: false, blocked: { reason: "noFolder" } }).kind).toBe("cannot");
  });

  it("without a state: checking, then why the core holds none (no grant, an entry refused)", () => {
    expect(status(undefined, { ready: false })).toMatchObject({ kind: "checking", state: "pending", runnable: false });
    expect(status(undefined)).toMatchObject({ kind: "checking" });
    expect(status(undefined, { unavailable: "the plugin is not granted capability:automation" })).toMatchObject({
      kind: "cannot", text: "Automated notes cannot run here: the plugin is not granted capability:automation.", link: { href: "papote:settings/plugins/dashboard" },
    });
    expect(status(undefined, { refused: { reason: "unknown-agent", message: "no agent ghost in this workspace" } })).toMatchObject({
      kind: "cannot", text: "Papote did not take this automation: no agent ghost in this workspace.", link: { href: "papote:settings/agents" },
    });
    expect(status(undefined, { refused: { reason: "prompt", message: "The prompt is too long." } }).link).toBeUndefined();
  });
});

describe("a moment in local time", () => {
  it("is relative within a week, then a date", () => {
    const t = at(14, 7, 30);
    expect(w.when(t, NOW)).toBe(`today ${w.time(t)}`);
    expect(w.when(at(15, 7, 30), NOW)).toBe(`tomorrow ${w.time(t)}`);
    expect(w.when(at(13, 23, 59), NOW)).toBe(`yesterday ${w.time(at(13, 23, 59))}`);
    // 14 December 2026 is a Monday.
    expect(w.when(at(17, 7, 30), NOW)).toBe(`Thursday ${w.time(t)}`);
    expect(w.when(at(20, 7, 30), NOW)).toBe(`Sunday ${w.time(t)}`);
    expect(w.when(at(21, 7, 30), NOW)).toBe(`Dec 21, 2026 ${w.time(t)}`);
    expect(w.when(at(1, 7, 30), NOW)).toBe(`Dec 1, 2026 ${w.time(t)}`);
  });
});
