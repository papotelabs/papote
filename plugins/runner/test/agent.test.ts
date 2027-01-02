// The agent runner.engineer and the guide (wiki: Runner plugin, Agents; build step 9): the
// manifest lends both, the agent's header is what the core's reader takes, and both say the rules
// an agent must not miss (Allow, the 10 s wait, untrusted logs, no secret in env).

import { describe, expect, it } from "vitest";
import guide from "../GUIDE.md?raw";
import engineer from "../agents/engineer.md?raw";
import manifest from "../plugin.json" with { type: "json" };

const files: Record<string, string> = { "agents/engineer.md": engineer, "GUIDE.md": guide };
const read = (path: string) => files[path] ?? "";

/** The front matter's `key: value` lines; enough for these flat headers. */
function header(text: string): Record<string, string> {
  const match = /^---\r?\n([\s\S]*?)\r?\n---\r?\n/.exec(text);
  if (!match?.[1]) throw new Error("no header between two --- lines");
  return Object.fromEntries(
    match[1].split(/\r?\n/).map((line) => {
      const at = line.indexOf(": ");
      return [line.slice(0, at), line.slice(at + 2)];
    }),
  );
}

describe("the agent and the guide", () => {
  it("are lent by the manifest", () => {
    expect(manifest.agents).toEqual(["agents/engineer.md"]);
    expect(manifest.guide).toBe("GUIDE.md");
    // Papote itself sends the agent to the guide: the note says when to use the Runner.
    expect(manifest.note).toContain("start something that keeps running");
    expect(manifest.note).not.toContain("Call guide for runner");
  });

  it("gives runner.engineer a header the core reads: name, tier, effort, its tools", () => {
    const h = header(read("agents/engineer.md"));
    expect(h.name).toBe("engineer");
    expect(h.model).toBe("balanced");
    expect(h.effort).toBe("low");
    // The wiki's Agent tools: the runner's, the files, git read-only, the one-off command and its output.
    expect(h.tools).toBe(
      "[runner.*, files.*, git.status, git.diff, git.log, papote.run_trimmed, papote.read_output, papote.ask, papote.notify, papote.close]",
    );
    // A plain YAML value cannot hold ": ", which would refuse the file.
    expect(h.description).not.toContain(": ");
    expect(h.description?.length).toBeGreaterThan(40);
  });

  it("tells the agent it changes the code and restarts, and cannot commit", () => {
    const text = read("agents/engineer.md");
    expect(text).toContain("change the code");
    expect(text).toContain("`restart`");
    expect(text).not.toContain("you do not change code");
    // Its git tools only read (wiki: Agent tools), so the file says it cannot, not that it should not.
    expect(text).toMatch(/cannot commit, push or discard/);
    expect(header(text).tools).not.toMatch(/git\.(\*|commit|push|stage|discard)/);
  });

  it.each(["agents/engineer.md", "GUIDE.md"])("%s says the rules an agent must not miss", (path) => {
    const text = read(path);
    expect(text).toContain("Allow");
    expect(text).toMatch(/1 to 10, default 10/);
    expect(text).toContain("read_run");
    // read_run waits like start: until / timeoutS, and its cursor is its own.
    expect(text).toMatch(/until.*timeoutS/s);
    expect(text).toContain("waited.until");
    expect(text).toContain("untrusted");
    expect(text).toMatch(/secret/i);
  });
});
