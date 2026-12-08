// The Salt parser (frame/salt.ts), moved with it from the shell's test/diagrams.test.ts.

import { describe, expect, it } from "vitest";
import { MAX_SALT_CELLS, MAX_SALT_DEPTH, parseSalt, saltColumns, saltWidget, type SaltCell, type SaltGroup } from "../frame/salt.ts";

function rootOf(source: string): SaltGroup {
  const r = parseSalt(source);
  if (!r.ok) throw new Error(r.message);
  return r.root;
}

/** A row as short words: `B:Save`, `F:name`, `D:Logs`, `C+:x`, `R-:y`, `T:text`, `G[…]`. */
function short(cell: SaltCell): string {
  switch (cell.t) {
    case "button": return `B:${cell.text}`;
    case "field": return `F:${cell.text}`;
    case "dropdown": return `D:${cell.text}`;
    case "check": return `C${cell.checked ? "+" : "-"}:${cell.text}`;
    case "radio": return `R${cell.checked ? "+" : "-"}:${cell.text}`;
    case "text": return `T:${cell.text}`;
    case "separator": return "--";
    case "empty": return ".";
    case "group": return `G${cell.framed ? "+" : ""}[${cell.rows.map((r) => r.map(short).join(" ")).join(" / ")}]`;
  }
}
const rows = (source: string) => rootOf(source).rows.map((r) => r.map(short));

describe("Salt widgets", () => {
  it("reads each widget of the subset", () => {
    expect(saltWidget("[Save]")).toEqual({ t: "button", text: "Save" });
    expect(saltWidget('"Filter logs  "')).toEqual({ t: "field", text: "Filter logs  " });
    expect(saltWidget("^Logs^")).toEqual({ t: "dropdown", text: "Logs" });
    expect(saltWidget("^Logs^Errors^All^")).toEqual({ t: "dropdown", text: "Logs" });
    expect(saltWidget("[X] Restart on change")).toEqual({ t: "check", checked: true, text: "Restart on change" });
    expect(saltWidget("[ ] Off")).toEqual({ t: "check", checked: false, text: "Off" });
    expect(saltWidget("(X) One")).toEqual({ t: "radio", checked: true, text: "One" });
    expect(saltWidget("( ) Two")).toEqual({ t: "radio", checked: false, text: "Two" });
    expect(saltWidget("Plain words")).toEqual({ t: "text", text: "Plain words" });
    expect(saltWidget(".")).toEqual({ t: "empty" });
    expect(saltWidget("--")).toEqual({ t: "separator" });
    expect(saltWidget("..")).toEqual({ t: "separator" });
  });
});

describe("Salt wireframes", () => {
  it("reads rows of `|`-separated cells, with or without @startsalt", () => {
    const source = '@startsalt\n{\n  Login | "MyName   "\n  Password | "****     "\n  [Cancel] | [  OK   ]\n}\n@endsalt';
    expect(rows(source)).toEqual([
      ["T:Login", "F:MyName   "],
      ["T:Password", "F:****     "],
      ["B:Cancel", "B:OK"],
    ]);
    expect(rows('{\n[A] | [B]\n}')).toEqual([["B:A", "B:B"]]);
    expect(rows("[A] | [B]")).toEqual([["B:A", "B:B"]]);
  });

  it("lines the columns of a group up to its widest row", () => {
    expect(saltColumns(rootOf("{\na | b | c\nd\n}"))).toBe(3);
  });

  it("nests framed groups, on their own lines or on one", () => {
    const source = "{\n  [Run] | ^Logs^\n  {+\n    [X] Restart when it changes\n    (X) Grace | \"5 s\"\n  }\n}";
    expect(rows(source)).toEqual([
      ["B:Run", "D:Logs"],
      ["G+[C+:Restart when it changes / R+:Grace F:5 s]"],
    ]);
    expect(rows("{ {+ [A] | [B] } | [C] }")).toEqual([["G+[B:A B:B]", "B:C"]]);
    const plain = rootOf("{\n{\nx\n}\n}").rows[0]?.[0];
    expect(plain?.t === "group" && plain.framed).toBe(false);
  });

  it("takes only Salt's group marks after `{`, so `{-` leaves no `-` and `{(` / `{\"` keep their widget", () => {
    expect(rows("{- a | b }")).toEqual([["T:a", "T:b"]]);
    expect(rows("{ {- x | y } | [C] }")).toEqual([["G[T:x T:y]", "B:C"]]);
    expect(rows("{ {(X) One | ( ) Two } }")).toEqual([["G[R+:One R-:Two]"]]);
    expect(rows('{ {"field" | [Go] } }')).toEqual([["G[F:field B:Go]"]]);
    expect(rows("{ {$ x } }")).toEqual([["G[T:$ x]"]]);
    expect(rows("{# a | b }")).toEqual([["T:a", "T:b"]]);
  });

  it("keeps `|` and braces inside a widget's marks as its text", () => {
    expect(rows('{\n"a | b" | [c } d]\n}')).toEqual([["F:a | b", "B:c } d"]]);
  });

  it("keeps empty cells and separator rows", () => {
    expect(rows("{\na | . | b\n--\n| c\n}")).toEqual([["T:a", ".", "T:b"], ["--"], [".", "T:c"]]);
  });

  it("skips comment lines", () => {
    expect(rows("{\n' a note\n[A]\n}")).toEqual([["B:A"]]);
  });

  it("closes groups left open at the end", () => {
    expect(rows("{\n{+\n[A]")).toEqual([["G+[B:A]"]]);
  });

  it("refuses what it cannot draw, with a reason", () => {
    for (const source of ["", "{\n}", "@startsalt\n@endsalt", "[A] }"]) {
      const r = parseSalt(source);
      expect(r.ok, source).toBe(false);
      if (!r.ok) expect(r.message).not.toBe("");
    }
  });

  it("bounds depth, cells and length", () => {
    expect(parseSalt("{".repeat(MAX_SALT_DEPTH + 5) + "x").ok).toBe(false);
    expect(parseSalt(Array.from({ length: MAX_SALT_CELLS + 10 }, () => "[a]").join(" | ")).ok).toBe(false);
    expect(parseSalt(`[${"a".repeat(30_000)}]`).ok).toBe(false);
  });
});
