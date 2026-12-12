// The fake build the Log tab writes (views/logBuild.ts): what a widget gets when its steps are
// played, the progress line moving with `\r` and each run ending one way or the other.

import { describe, expect, it } from "vitest";
import {
  buildSteps, DOCS_URL, LOCAL_URL, NETWORK_URL, OUTSIDE_PATH, PLUGIN_PATH, PROGRESS_FRAMES, progressFrame, REPO_PATH, WINDOWS_PATH,
} from "../views/logBuild.ts";

/** The raw text of the steps, built lines ended by a newline. */
function played(run: number): string {
  return buildSteps(run).map((s) => (s.kind === "write" ? s.text : s.kind === "lines" ? s.lines.map((l) => `${l.text}\n`).join("") : "")).join("");
}

describe("the fake build", () => {
  it("draws a progress line that overwrites itself, then ends it", () => {
    expect(progressFrame(0)).toBe("transforming [..........]   0%");
    expect(progressFrame(PROGRESS_FRAMES)).toBe("transforming [##########] 100%");
    const text = played(1);
    const line = text.split("\n").find((l) => l.startsWith("transforming"));
    expect(line?.split("\r")).toHaveLength(PROGRESS_FRAMES + 1);
    expect(line?.endsWith("100%")).toBe(true);
  });

  it("pauses between frames only", () => {
    const waits = buildSteps(1).filter((s) => s.kind === "wait");
    expect(waits).toHaveLength(PROGRESS_FRAMES);
  });

  it("opens with a system prompt and gives levels to the warning and the error", () => {
    const steps = buildSteps(1);
    const lines = steps.flatMap((s) => (s.kind === "lines" ? s.lines : []));
    expect(lines[0]).toEqual({ text: "$ pnpm build", stream: "system" });
    expect(lines.filter((l) => l.level === "warn")).toHaveLength(1);
    expect(lines.filter((l) => l.level === "error").length).toBeGreaterThan(0);
    expect(played(1)).toContain("\x1b[2K");
  });

  it("fails an odd run and passes an even one", () => {
    expect(played(1)).toContain("Build failed");
    expect(played(2)).not.toContain("Build failed");
    expect(played(2)).toContain("built in 1.24 s");
  });

  it("prints each kind of link the widget finds, and a LAN address it leaves as text", () => {
    const failing = played(1);
    for (const piece of [DOCS_URL, LOCAL_URL, NETWORK_URL, PLUGIN_PATH, REPO_PATH, WINDOWS_PATH, OUTSIDE_PATH]) expect(failing).toContain(piece);
    const host = new URL(NETWORK_URL).hostname;
    expect(NETWORK_URL.startsWith("http://") && !["localhost", "127.0.0.1", "[::1]"].includes(host)).toBe(true);
    // A passing run names no failure's paths, and still prints the server's addresses.
    expect(played(2)).not.toContain(REPO_PATH);
    expect(played(2)).toContain(LOCAL_URL);
  });
});
