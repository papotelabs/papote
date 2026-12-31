import { describe, expect, it } from "vitest";
import {
  blockEntries, closingCandidates, inputSnippet, insertFilter, insertSnippet, lineRange, validEnvName, variableSnippet,
} from "../src/state/preparedInsert";

const block = (label: string) => blockEntries().find((b) => b.label === label)?.snippet;

describe("inserting at the cursor", () => {
  it("puts a variable over the selection, the caret after it", () => {
    expect(insertSnippet("Hi X!", 3, 4, variableSnippet("papote.workspace"))).toEqual({ text: "Hi {{ papote.workspace }}!", start: 25, end: 25 });
    expect(insertSnippet("", 0, 0, variableSnippet("env.USER"))).toEqual({ text: "{{ env.USER }}", start: 14, end: 14 });
  });

  it("puts a block around the selection and selects what to type in its tag", () => {
    const ifBlock = block("{% if … %}…{% endif %}");
    if (!ifBlock) throw new Error("no if block");
    const done = insertSnippet("say hi", 4, 6, ifBlock);
    expect(done.text).toBe("say {% if condition %}hi{% endif %}");
    expect(done.text.slice(done.start, done.end)).toBe("condition");
    const empty = insertSnippet("", 0, 0, ifBlock);
    expect(empty.text).toBe("{% if condition %}…{% endif %}");
  });

  it("leaves the caret inside a block with nothing to type in its tag", () => {
    const raw = block("{% raw %}…{% endraw %}");
    if (!raw) throw new Error("no raw block");
    expect(insertSnippet("", 0, 0, raw)).toEqual({ text: "{% raw %}{% endraw %}", start: 9, end: 9 });
    expect(insertSnippet("{{ x }}", 0, 7, raw)).toEqual({ text: "{% raw %}{{ x }}{% endraw %}", start: 16, end: 16 });
  });

  it("inserts an input by its type: a value, a yes/no's condition, a list's loop", () => {
    expect(insertSnippet("", 0, 0, inputSnippet("ticket", "text")).text).toBe("{{ input.ticket }}");
    const flag = insertSnippet("urgent", 0, 6, inputSnippet("urgent", "bool"));
    expect(flag.text).toBe("{% if input.urgent %}urgent{% endif %}");
    expect(insertSnippet("", 0, 0, inputSnippet("files", "list")).text).toBe("{% for item in input.files %}- {{ item }}\n{% endfor %}");
  });

  it("puts a filter inside the expression the cursor is in, else at the cursor", () => {
    expect(insertFilter("Hi {{ input.name }}!", 8, 8, "upper")).toEqual({ text: "Hi {{ input.name | upper }}!", start: 24, end: 24 });
    expect(insertFilter("Hi {{ a }} {{ b }}", 4, 4, "trim").text).toBe("Hi {{ a | trim }} {{ b }}");
    expect(insertFilter("Hi {{ a }} there", 12, 12, "lower").text).toBe("Hi {{ a }} t| lowerhere");
    expect(insertFilter("{{ a", 4, 4, "length").text).toBe("{{ a| length");
  });
});

describe("lines and fixes", () => {
  it("finds a line's range, the last one past the end", () => {
    expect(lineRange("a\nbc\nd", 2)).toEqual({ start: 2, end: 4 });
    expect(lineRange("a\nbc", 1)).toEqual({ start: 0, end: 1 });
    expect(lineRange("a", 5)).toEqual({ start: 1, end: 1 });
  });

  it("guesses a closing tag for each kind of block opened more than closed", () => {
    expect(closingCandidates("{% if a %}x")).toEqual(["{% endif %}"]);
    expect(closingCandidates("{%- if a %}{% for x in y %}{% endfor %}")).toEqual(["{% endif %}"]);
    expect(closingCandidates("{% if a %}x{% endif %}")).toEqual([]);
    expect(closingCandidates("{% raw %}{% for")).toEqual(["{% endfor %}", "{% endraw %}"]);
  });

  it("takes an env name as the core reads it", () => {
    expect(validEnvName("GITHUB_USER")).toBe(true);
    expect(validEnvName("_x1")).toBe(true);
    expect(validEnvName("1X")).toBe(false);
    expect(validEnvName("A-B")).toBe(false);
    expect(validEnvName("")).toBe(false);
  });
});
