// The shell's side of the core's tools and the command tool: the confirmation and notification
// outcomes and words, a command result's first line and paging, the approval mode on the chip,
// the core grant's entries, and the core's own refusals named Papote.

import type { Block } from "@bindings/Block";
import { describe, expect, it } from "vitest";
import { RpcFailure, codes } from "../src/api/rpc";
import { addOutcomeOf } from "../src/state/pluginAdmin";
import { cardAnswerErrorText, confirmOutcomeOf, notifyPressed, notifyTarget, whyOf } from "../src/state/cardOutcomes";
import {
  OUTPUT_PAGE_LINES, commandLine, compactionOf, exitOf, neighbours, pageWords, resultsByCall,
} from "../src/state/command";
import { COMMANDS_UNAVAILABLE, grantErrorText, networkEntry, programEntry, unavailable } from "../src/state/coreGrant";
import { APPROVAL, APPROVAL_MODES, DEFAULT_APPROVAL, chipApproval, type Pame } from "../src/state/pame";
import { isCoreRefusal, ownerName } from "../src/state/refused";
import { STATE_LABEL } from "../src/state/format";

const failure = (code: number, message = "server words") => new RpcFailure({ code, message });
const usual = (err: unknown) => (err instanceof Error ? `usual: ${err.message}` : "usual");

describe("confirmOutcomeOf", () => {
  it("reads a confirm and a decline with its reason", () => {
    expect(confirmOutcomeOf({ decision: "confirmed", reason: null })).toEqual({ decision: "confirmed", reason: null });
    expect(confirmOutcomeOf({ decision: "declined", reason: "not now" })).toEqual({ decision: "declined", reason: "not now" });
    expect(confirmOutcomeOf({ decision: "declined", reason: "  " })).toEqual({ decision: "declined", reason: null });
  });

  it("is null for no outcome or another kind's, and add-plugin's is not read as one", () => {
    expect(confirmOutcomeOf(null)).toBeNull();
    expect(confirmOutcomeOf({ decision: "added", reason: null, alsoAdded: [] })).toBeNull();
    expect(confirmOutcomeOf({ pressed: true })).toBeNull();
    expect(confirmOutcomeOf({ choice: "retried" })).toBeNull();
  });

  it("leaves a confirmation outcome out of add-plugin's reader", () => {
    expect(addOutcomeOf({ decision: "declined", reason: "no" })).toBeNull();
    expect(addOutcomeOf({ decision: "added", reason: null, alsoAdded: ["git"] })).toEqual({ decision: "added", reason: null, alsoAdded: ["git"] });
  });
});

describe("notification", () => {
  it("is pressed only with pressed: true", () => {
    expect(notifyPressed({ pressed: true })).toBe(true);
    expect(notifyPressed({ pressed: false })).toBe(false);
    expect(notifyPressed(null)).toBe(false);
    expect(notifyPressed({ decision: "confirmed", reason: null })).toBe(false);
  });

  it("follows an in-app route or a command, and refuses what it cannot open", () => {
    expect(notifyTarget({ label: "Open", link: "/w/dev?rpane=activity" })).toEqual({ kind: "route", route: "/w/dev?rpane=activity", label: "Open" });
    expect(notifyTarget({ label: "Restart", command: "runner.restart" })).toEqual({ kind: "command", command: "runner.restart", label: "Restart" });
    expect(notifyTarget({ label: "Show", link: "show:#/files" }).kind).toBe("unsupported");
    expect(notifyTarget({ label: "Away", link: "//evil.example" }).kind).toBe("unsupported");
    expect(notifyTarget({ label: "Away", link: "javascript:alert(1)" }).kind).toBe("unsupported");
  });
});

describe("confirmation words", () => {
  it("labels the three cases and drops an unknown one", () => {
    expect(whyOf("hard-to-undo")?.label).toBe("hard-to-undo");
    expect(whyOf("grants-reach")?.icon).toBe("key");
    expect(whyOf("changes-workspace")?.label).toBe("changes-workspace");
    expect(whyOf("toString")).toBeNull();
    expect(whyOf(3)).toBeNull();
  });

  it("says an answered card and a busy one in its own words", () => {
    expect(cardAnswerErrorText(failure(codes.conflict), usual)).toMatch(/already answered/);
    expect(cardAnswerErrorText(failure(codes.busy), usual)).toMatch(/being answered/);
    expect(cardAnswerErrorText(failure(codes.invalidParams), usual)).toBe("usual: server words");
  });
});

describe("command results", () => {
  it("reads the first line of a result", () => {
    expect(compactionOf("[compacted: 212 → 18 lines, 194 left out · exit code 1 · output out_12]\nerror: x").kind).toBe("compacted");
    expect(compactionOf("[not compacted: no output · exit code 0 · 0 lines · output out_3]")).toEqual({
      kind: "not-compacted",
      detail: "not compacted: no output · exit code 0 · 0 lines · output out_3",
    });
    expect(compactionOf("[timed out after 120 s: the process tree was killed · output out_4]\n…").kind).toBe("timed-out");
    expect(compactionOf("refused by the sandbox: program bash.").kind).toBe("unknown");
    expect(compactionOf("").kind).toBe("unknown");
  });

  it("writes the command line, quoting what needs it", () => {
    expect(commandLine(["cargo", "test", "-p", "core"])).toBe("cargo test -p core");
    expect(commandLine(["bash", "-c", "echo \"hi\" && ls"])).toBe('bash -c "echo \\"hi\\" && ls"');
    expect(commandLine(["git", "commit", "-m", ""])).toBe('git commit -m ""');
  });

  it("tones the exit code", () => {
    expect(exitOf(0)).toEqual({ text: "exit 0", tone: "ok" });
    expect(exitOf(101)).toEqual({ text: "exit 101", tone: "bad" });
    expect(exitOf(null).tone).toBe("none");
  });

  it("pages through the output 5,000 lines at a time", () => {
    expect(neighbours({ from: 1, to: 5000, totalLines: 12000 })).toEqual({ prev: null, next: { from: 5001, to: 10000 } });
    expect(neighbours({ from: 10001, to: 12000, totalLines: 12000 })).toEqual({ prev: { from: 5001, to: 10000 }, next: null });
    expect(neighbours({ from: 1, to: 0, totalLines: 0 })).toEqual({ prev: null, next: null });
    expect(neighbours({ from: 3, to: 5002, totalLines: 6000 }).prev).toEqual({ from: 1, to: 2 });
    expect(OUTPUT_PAGE_LINES).toBe(5000);
    expect(pageWords({ from: 1, to: 0, totalLines: 0 })).toBe("No output");
    expect(pageWords({ from: 1, to: 3, totalLines: 3 })).toMatch(/^Lines 1–3 of 3$/);
  });

  it("finds each call's result in the tool messages only", () => {
    const result: Block = { type: "toolResult", toolCallId: "t1", content: "ok", isError: false, command: { argv: ["ls"], exitCode: 0, output: "out_1" } };
    const fake: Block = { type: "toolResult", toolCallId: "t2", content: "no", isError: false };
    const map = resultsByCall([
      { role: "assistant", blocks: [{ type: "toolCall", id: "t1", name: "papote.run_trimmed", input: {} }, fake] },
      { role: "tool", blocks: [result] },
    ]);
    expect(map.get("t1")?.command?.output).toBe("out_1");
    expect(map.has("t2")).toBe(false);
  });
});

describe("approval mode", () => {
  const base: Pame = { agent: "assistant", provider: "anthropic", model: "m", effort: null };

  it("shows on the chip only when it is not the default", () => {
    expect(DEFAULT_APPROVAL).toBe("important-only");
    expect(chipApproval(base)).toBeNull();
    expect(chipApproval({ ...base, approvalMode: "important-only" })).toBeNull();
    expect(chipApproval({ ...base, approvalMode: "ask-large" })).toBe("asks for shells");
    expect(chipApproval({ ...base, approvalMode: "never" })).toBe("never asks");
    expect(chipApproval({ ...base, approvalMode: "ask-every" })).toBe("asks every command");
  });

  it("offers four modes, each with its line", () => {
    expect(APPROVAL_MODES).toEqual(["ask-every", "ask-large", "important-only", "never"]);
    for (const m of APPROVAL_MODES) expect(APPROVAL[m]?.line ?? "").not.toBe("");
  });
});

describe("core grant entries", () => {
  it("takes a bare program name, never a path or a command line", () => {
    expect(programEntry(" cargo ", [])).toEqual({ ok: true, value: "cargo" });
    expect(programEntry("", []).ok).toBe(false);
    expect(programEntry("/usr/bin/cargo", []).ok).toBe(false);
    expect(programEntry("C:\\tools\\rg.exe", []).ok).toBe(false);
    expect(programEntry("cargo test", []).ok).toBe(false);
    expect(programEntry("cargo", ["cargo"]).ok).toBe(false);
  });

  it("takes the network entries a grant holds", () => {
    expect(networkEntry("https://crates.io", [])).toEqual({ ok: true, value: "https://crates.io" });
    expect(networkEntry("https://crates.io/", [])).toEqual({ ok: true, value: "https://crates.io" });
    expect(networkEntry("http://localhost:8080", []).ok).toBe(true);
    expect(networkEntry("tcp://db.local:5432", []).ok).toBe(true);
    expect(networkEntry("tcp://db.local", []).ok).toBe(false);
    expect(networkEntry("crates.io", []).ok).toBe(false);
    expect(networkEntry("https://crates.io/api", []).ok).toBe(false);
    expect(networkEntry("https://crates.io", ["https://crates.io"]).ok).toBe(false);
  });

  it("says commands are not available on -32002, and the server's words on -32602", () => {
    expect(unavailable(failure(codes.conflict))).toBe(true);
    expect(unavailable(failure(codes.notFound))).toBe(false);
    expect(grantErrorText(failure(codes.conflict), usual)).toBe(COMMANDS_UNAVAILABLE);
    expect(grantErrorText(failure(codes.invalidParams, "bad host"), usual)).toBe("Papote refused it: bad host");
    expect(grantErrorText(failure(codes.internal), usual)).toBe("usual: server words");
  });
});

describe("the core's refusals and states", () => {
  it("names Papote for the core, the plugin otherwise", () => {
    const nameOf = (id: string) => (id === "git" ? "Git" : id);
    expect(isCoreRefusal("papote")).toBe(true);
    expect(ownerName("papote", nameOf)).toBe("Papote");
    expect(ownerName("git", nameOf)).toBe("Git");
  });

  it("labels an ended conversation", () => {
    expect(STATE_LABEL.ended.text).toBe("Ended");
  });
});
