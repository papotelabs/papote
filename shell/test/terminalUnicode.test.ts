import { describe, expect, it } from "vitest";
import { createTerminal } from "../src/terminal/xtermLoad";

describe("createTerminal", () => {
  it("measures a wide emoji as 2 cells (Unicode 11, as the core's emulator does)", async () => {
    const tm = createTerminal({});
    expect(tm.unicode.activeVersion).toBe("11");
    await new Promise<void>((done) => { tm.write("😀a", done); });
    const line = tm.buffer.active.getLine(0);
    expect(line?.getCell(0)?.getWidth()).toBe(2);
    expect(tm.buffer.active.cursorX).toBe(3);
    tm.dispose();
  });
});
