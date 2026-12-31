import { describe, expect, it } from "vitest";
import {
  INPUT_KINDS, checkInput, checkInputs, defaultSummary, inputFormOf, inputOf, kindHint, kindLabel, linesOf, newInput, withKind, type InputForm,
} from "../src/state/preparedInputs";

const input = (over: Partial<InputForm> = {}): InputForm => ({ ...newInput([]), ...over });

describe("an input's form", () => {
  it("goes to the wire and back: a blank label left out, choices only on a choice, a default only when set", () => {
    for (const wire of [
      { name: "ticket", type: "text" as const, required: true },
      { name: "depth", label: "Depth", type: "choice" as const, choices: ["quick", "full"], default: "full" },
      { name: "urgent", type: "bool" as const, default: true },
      { name: "files", type: "list" as const, default: ["a.ts", "b.ts"] },
      { name: "notes", type: "multi" as const, default: "one\ntwo" },
    ]) {
      expect(inputOf(inputFormOf(wire))).toEqual(wire);
    }
    expect(inputOf(input({ name: "x", label: "  ", defaultFlag: true }))).toEqual({ name: "x", type: "text" });
    expect(inputOf(input({ name: "l", type: "list", defaultText: "a\n\n  \r\nb\r" }))).toEqual({ name: "l", type: "list", default: ["a", "b"] });
  });

  it("names a new one after the first free number", () => {
    expect(newInput([]).name).toBe("input1");
    expect(newInput([input({ name: "input2" })]).name).toBe("input3");
    expect(newInput([input({ name: "a" }), input({ name: "input2" })]).name).toBe("input3");
  });

  it("keeps a text default between one line and several, clears the others, and drops Required for a yes/no", () => {
    expect(withKind(input({ defaultText: "x" }), "multi").defaultText).toBe("x");
    expect(withKind(input({ defaultText: "x" }), "choice")).toMatchObject({ defaultText: "", choices: "" });
    expect(withKind(input({ type: "choice", choices: "a\nb" }), "choice").choices).toBe("a\nb");
    expect(withKind(input({ required: true }), "bool").required).toBe(false);
    expect(withKind(input({ required: true }), "list").required).toBe(true);
  });

  it("drops blank lines and a line's \\r", () => {
    expect(linesOf("a\r\n\n b \n")).toEqual(["a", " b "]);
  });
});

describe("an input's checks, as the core's", () => {
  it("refuses a bad or doubled name", () => {
    for (const name of ["", "1st", "a-b", "é", "x".repeat(65)]) expect(checkInput(input({ name }), []).name).toBeDefined();
    for (const name of ["a", "_x", "A1_b"]) expect(checkInput(input({ name }), []).name).toBeUndefined();
    const a = input({ name: "same" });
    const b = input({ name: "same" });
    expect(checkInput(a, [a, b]).name).toBe("Another input is named same.");
  });

  it("refuses a long label", () => {
    expect(checkInput(input({ label: "x".repeat(65) }), []).label).toBeDefined();
  });

  it("needs a choice's choices, each once, and a default among them", () => {
    expect(checkInput(input({ type: "choice", choices: "\n" }), []).choices).toBe("Give 1 to 50 choices, one per line.");
    expect(checkInput(input({ type: "choice", choices: Array.from({ length: 51 }, (_, i) => `c${i}`).join("\n") }), []).choices).toBeDefined();
    expect(checkInput(input({ type: "choice", choices: "a\na" }), []).choices).toBe("a is listed twice.");
    expect(checkInput(input({ type: "choice", choices: "x".repeat(10_001) }), []).choices).toBeDefined();
    expect(checkInput(input({ type: "choice", choices: "a\nb", defaultText: "c" }), []).default).toBe("The default must be one of the choices.");
    expect(checkInput(input({ type: "choice", choices: "a\nb", defaultText: "b" }), [])).toEqual({});
  });

  it("caps a default's length and a list's items", () => {
    expect(checkInput(input({ defaultText: "x".repeat(10_001) }), []).default).toBeDefined();
    expect(checkInput(input({ type: "list", defaultText: Array.from({ length: 201 }, (_, i) => `i${i}`).join("\n") }), []).default).toBeDefined();
    expect(checkInput(input({ type: "bool", defaultText: "x".repeat(10_001) }), [])).toEqual({});
  });

  it("lists only the inputs at fault, by key", () => {
    const good = input({ name: "good" });
    const bad = input({ name: "1bad" });
    expect(Object.keys(checkInputs([good, bad]))).toEqual([bad.key]);
  });
});

describe("a file or conversation input", () => {
  it("are offered after the others, each named and saying what the message gets", () => {
    expect(INPUT_KINDS.slice(-2)).toEqual(["file", "conversation"]);
    expect(kindLabel("file")).toBe("File");
    expect(kindLabel("conversation")).toBe("Conversation");
    expect(kindHint("file")).toContain("never its contents");
    expect(kindHint("conversation")).toContain("title and id, never its messages");
  });

  it("a file keeps a path default and goes to the wire and back", () => {
    const wire = { name: "doc", type: "file" as const, default: "docs/spec.md", required: true };
    expect(inputOf(inputFormOf(wire))).toEqual(wire);
    expect(withKind(input({ defaultText: "a.md" }), "file").defaultText).toBe("a.md");
    expect(withKind(input({ type: "file", defaultText: "a.md" }), "text").defaultText).toBe("a.md");
    expect(withKind(input({ type: "multi", defaultText: "a\nb" }), "file").defaultText).toBe("");
  });

  it("a file's default is checked with the core's path rules", () => {
    const fault = (defaultText: string) => checkInput(input({ type: "file", defaultText }), []).default;
    expect(fault("docs/spec.md")).toBeUndefined();
    expect(fault("")).toBeUndefined();
    expect(fault("C:\\x")).toContain("names a drive");
    expect(fault("/etc/passwd")).toContain("absolute path");
    expect(fault("\\\\server\\share")).toContain("UNC");
    expect(fault("../x")).toContain("\"..\"");
    expect(fault("a\tb")).toContain("control character");
  });

  it("a conversation never has a default: switching drops it, a save sends none", () => {
    const switched = withKind(input({ defaultText: "c_1" }), "conversation");
    expect(switched.defaultText).toBe("");
    expect(inputOf({ ...switched, defaultText: "c_stale" })).toEqual({ name: switched.name, type: "conversation" });
    expect(inputFormOf({ name: "ref", type: "conversation", default: "c_1" }).defaultText).toBe("");
    expect(checkInput(input({ type: "conversation", defaultText: "x".repeat(10_001) }), [])).toEqual({});
    expect(defaultSummary(input({ type: "conversation" }))).toBe("—");
  });
});

describe("an input in words", () => {
  it("names its kind, says what it gives, and sums up its default", () => {
    expect(kindLabel("bool")).toBe("Yes/no");
    expect(kindHint("list")).toContain("one item per line");
    expect(defaultSummary(input())).toBe("—");
    expect(defaultSummary(input({ type: "bool", defaultFlag: true }))).toBe("Yes");
    expect(defaultSummary(input({ type: "bool" }))).toBe("No");
    expect(defaultSummary(input({ type: "list", defaultText: "a\nb" }))).toBe("a, b");
    expect(defaultSummary(input({ type: "list" }))).toBe("—");
    expect(defaultSummary(input({ defaultText: "PAP-1" }))).toBe("PAP-1");
  });
});
