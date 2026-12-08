// The fake shell's line editor, pinned: echo, Backspace, Ctrl C, Ctrl U, a command, and exit.
import { describe, expect, it } from "vitest";
import { createFakeWire } from "../src/terminal/fakeWire";
import type { TerminalStateNote } from "../src/terminal/wire";

async function session() {
  let output = "";
  const states: TerminalStateNote[] = [];
  const wire = createFakeWire({ later: (fn) => { fn(); }, banner: "" });
  const stream = await wire.attach(
    { session: "t_1", cols: 80, rows: 24, mode: "hold" },
    {
      data: (c) => { if (!c.snapshot) output += new TextDecoder().decode(c.data); },
      replayed: () => undefined,
      state: (s) => { states.push(s); },
      lost: () => undefined,
    },
  );
  const type = (text: string) => {
    output = "";
    stream.input(new TextEncoder().encode(text));
    return output;
  };
  return { type, states };
}

describe("fake wire line editing", () => {
  it("echoes printable characters", async () => {
    const { type } = await session();
    expect(type("ab")).toBe("ab");
  });

  it("erases one character on Backspace and nothing on an empty line", async () => {
    const { type } = await session();
    expect(type("\x7f")).toBe("");
    type("a");
    expect(type("\x7f")).toBe("\b \b");
  });

  it("clears the line on Ctrl C and Ctrl U", async () => {
    const { type } = await session();
    type("abc");
    expect(type("\x15")).toBe("\b \b\b \b\b \b");
    type("x");
    expect(type("\x03")).toContain("^C\r\n");
  });

  it("runs a command on Enter and ends on exit", async () => {
    const { type, states } = await session();
    type("echo hi");
    expect(type("\r")).toContain("\r\nhi\r\n");
    type("exit 3");
    type("\r");
    expect(states).toEqual([{ state: "ended", exitCode: 3 }]);
  });

  it("ignores escape sequences", async () => {
    const { type } = await session();
    expect(type("\x1b[A")).toBe("");
  });
});
