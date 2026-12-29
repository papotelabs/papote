// The tab's pure choices: reading the backend's answers, naming a tab, which session is shown,
// whether closing asks, and the look.

import { describe, expect, it } from "vitest";
import {
  afterClose, capName, closeQuestion, lookOf, menuProfiles, nameOf, pick, profilesOf, renameTo, sessionsOf, tabLabel, type Session,
} from "../views/model.ts";
import { strings } from "../views/strings.ts";

const words = strings("en");
const profiles = profilesOf({
  profiles: [
    { id: "cmd", name: "Command Prompt", icon: "terminal", default: false },
    { id: "pwsh", name: "PowerShell 7", icon: "square-terminal", default: true },
    { id: "cmd", name: "twice" },
    null,
    { name: "no id" },
    { id: "wsl:Ubuntu" },
  ],
}) ?? [];

const session = (over: Partial<Session> = {}): Session => ({ id: "t_1", name: null, profile: "pwsh", cwd: null, state: "running", exitCode: null, busy: false, programs: [], agent: false, conversation: null, title: null, restored: false, ...over });

describe("reading answers", () => {
  it("keeps each profile once, with a name and an icon", () => {
    expect(profiles).toEqual([
      { id: "cmd", name: "Command Prompt", icon: "terminal", default: false, custom: false },
      { id: "pwsh", name: "PowerShell 7", icon: "square-terminal", default: true, custom: false },
      { id: "wsl:Ubuntu", name: "wsl:Ubuntu", icon: "terminal", default: false, custom: false },
    ]);
    expect(profilesOf({ profiles: "x" })).toBeNull();
  });

  it("reads sessions, their state, owner and busy, and skips broken rows", () => {
    const list = sessionsOf({
      sessions: [
        { session: "t_1", name: "", profile: "pwsh", state: "running", busy: true, owner: { kind: "person" } },
        { session: "t_2", name: "dev", profile: "cmd", state: "ended", exitCode: 2, cwd: "/work", owner: { kind: "agent", conversation: "c" } },
        { session: "" },
        "t_3",
      ],
    });
    expect(list).toEqual([
      session({ busy: true }),
      session({ id: "t_2", name: "dev", profile: "cmd", state: "ended", exitCode: 2, cwd: "/work", agent: true, conversation: "c" }),
    ]);
    // An agent's owner without its conversation still marks it; a person's never carries one.
    const odd = sessionsOf({ sessions: [{ session: "t_4", owner: { kind: "agent" } }, { session: "t_5", owner: { kind: "person", conversation: "c" } }] });
    expect(odd?.map((s) => [s.agent, s.conversation])).toEqual([[true, null], [false, null]]);
    expect(sessionsOf(null)).toBeNull();
  });

  it("reads busy as true, false or cannot tell (null), a running session's missing or malformed value as cannot tell", () => {
    const busy = (row: Record<string, unknown>) => sessionsOf({ sessions: [{ session: "t_1", ...row }] })?.[0]?.busy;
    expect([busy({ busy: true }), busy({ busy: false }), busy({ busy: null })]).toEqual([true, false, null]);
    expect([busy({}), busy({ busy: [] }), busy({ busy: "yes" }), busy({ busy: 1 })]).toEqual([null, null, null, null]);
    // Nothing runs in an ended session, whatever the row says.
    expect([busy({ state: "ended", busy: null }), busy({ state: "ended", busy: true })]).toEqual([false, false]);
  });
});

describe("names and labels", () => {
  it("names a session by its own name, else its profile's", () => {
    expect(nameOf(session(), profiles)).toBe("PowerShell 7");
    expect(nameOf(session({ name: "dev server" }), profiles)).toBe("dev server");
    expect(nameOf(session({ profile: "gone" }), profiles)).toBe("gone");
  });

  it("marks an ended session in its label", () => {
    expect(tabLabel(session(), profiles, words)).toBe("PowerShell 7");
    expect(tabLabel(session({ state: "ended", exitCode: 101 }), profiles, words)).toBe("PowerShell 7 · exit 101");
    expect(tabLabel(session({ state: "ended" }), profiles, words)).toBe("PowerShell 7 · ended");
  });

  it("puts the default profile first in the menu", () => {
    expect(menuProfiles(profiles).map((p) => p.id)).toEqual(["pwsh", "cmd", "wsl:Ubuntu"]);
  });
});

describe("which session is shown", () => {
  const list = [session({ id: "t_1" }), session({ id: "t_2" }), session({ id: "t_3" })];

  it("prefers the address, then the one shown, then the first", () => {
    expect(pick(list, "t_2", "t_3")).toBe("t_2");
    expect(pick(list, "t_9", "t_3")).toBe("t_3");
    expect(pick(list, null, null)).toBe("t_1");
    expect(pick([], "t_1", "t_1")).toBeNull();
  });

  it("gives a closed session's place to the next, else the one before", () => {
    expect(afterClose(list, "t_2")).toBe("t_3");
    expect(afterClose(list, "t_3")).toBe("t_2");
    expect(afterClose([session()], "t_1")).toBeNull();
  });
});

describe("closing", () => {
  it("asks only while a program runs in a running session", () => {
    expect(closeQuestion(session(), profiles, words)).toBeNull();
    expect(closeQuestion(session({ busy: true, state: "ended" }), profiles, words)).toBeNull();
    expect(closeQuestion(session({ busy: true, name: "dev" }), profiles, words)).toEqual({
      title: "Close dev?",
      text: "A process is still running in dev. Close and stop it?",
      agent: false,
    });
    expect(closeQuestion(session({ busy: true, programs: ["node.exe", "esbuild.exe"] }), profiles, words)?.text).toBe(
      "A process is still running in PowerShell 7: node.exe, esbuild.exe. Close and stop it?",
    );
  });

  it("asks when the core cannot tell (busy null), in its own words, and never about an ended session", () => {
    expect(closeQuestion(session({ busy: null, name: "dev", agent: true }), profiles, words)).toEqual({
      title: "Close dev?",
      text: "Something may still be running in dev. Close and stop it?",
      agent: true,
    });
    expect(closeQuestion(session({ busy: null, programs: ["node.exe"] }), profiles, words)?.text).toBe("Something may still be running in PowerShell 7. Close and stop it?");
    expect(closeQuestion(session({ busy: null, state: "ended" }), profiles, words)).toBeNull();
    expect(closeQuestion(session({ busy: false }), profiles, words)).toBeNull();
  });
});

describe("the look", () => {
  it("keeps the widget's props of the right type and value", () => {
    expect(lookOf({ fontSize: 14, fontFamily: " ", cursorStyle: "beam", bell: "sound", cursorBlink: "yes", scrollback: Infinity, links: false })).toEqual({
      fontSize: 14,
      bell: "sound",
    });
    expect(lookOf([1])).toEqual({});
  });
});

describe("the name a rename sends", () => {
  it("cuts what is typed at 60 characters, counted as characters, not UTF-16 units", () => {
    expect(capName("a".repeat(61))).toBe("a".repeat(60));
    expect(capName("🙂".repeat(61))).toBe("🙂".repeat(60));
    expect(capName("short")).toBe("short");
  });

  it("trims, clears to automatic with null, and sends nothing when nothing changes", () => {
    const own = session({ name: "dev server" });
    const auto = session();
    expect(renameTo(own, "  web  ", profiles)).toBe("web");
    expect(renameTo(own, "   ", profiles)).toBeNull();
    expect(renameTo(own, "dev server", profiles)).toBeUndefined();
    expect(renameTo(auto, "", profiles)).toBeUndefined();
    expect(renameTo(auto, "PowerShell 7", profiles)).toBeUndefined();
    expect(renameTo(auto, "build", profiles)).toBe("build");
    expect(renameTo(auto, "x".repeat(70), profiles)).toBe("x".repeat(60));
  });
});
