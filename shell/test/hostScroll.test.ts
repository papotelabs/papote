// @vitest-environment jsdom
// The names the shell keeps its own scroll boxes under (ui/plugins/hostScroll.tsx): one per place
// inside a tab, the query's order ignored, hashed when too long, none for a secret conversation;
// and a video's kept moment read back (ui/plugins/RemoteVideo.tsx).

import { KEEP_NAME_MAX, isKeepName } from "@papote/plugin";
import { describe, expect, it } from "vitest";
import { markSecret } from "../src/state/secretConversation";
import { pageScrollName, shortHash } from "../src/ui/plugins/hostScroll";
import { readVideoTime } from "../src/ui/plugins/RemoteVideo";

describe("pageScrollName", () => {
  it("names each place inside a tab apart, the query's order aside", () => {
    const a = pageScrollName(["src", "main.rs"], { line: "3", side: "a" });
    expect(a).toBe(pageScrollName(["src", "main.rs"], { side: "a", line: "3" }));
    expect(a).not.toBe(pageScrollName(["src", "lib.rs"], { line: "3", side: "a" }));
    expect(pageScrollName([], {})).toBe("host.page:[[],[]]");
    expect(isKeepName(a)).toBe(true);
  });

  it("hashes a place too long for a keep name, and stays one", () => {
    const name = pageScrollName(["x".repeat(KEEP_NAME_MAX)], {});
    expect(name).toMatch(/^host\.page#[0-9a-f]{8}$/);
    expect(name).toBe(pageScrollName(["x".repeat(KEEP_NAME_MAX)], {}));
    expect(name).not.toBe(pageScrollName(["y".repeat(KEEP_NAME_MAX)], {}));
  });

  it("names nothing for a place naming a secret conversation", () => {
    markSecret("c_hidden9");
    expect(pageScrollName(["chat", "c_hidden9"], {})).toBeUndefined();
    expect(pageScrollName([], { c2: "c_hidden9" })).toBeUndefined();
  });

  it("hashes to eight hex digits", () => {
    expect(shortHash("")).toMatch(/^[0-9a-f]{8}$/);
    expect(shortHash("a")).not.toBe(shortHash("b"));
  });
});

describe("readVideoTime", () => {
  it("reads a moment of a clip and nothing else", () => {
    expect(readVideoTime({ t: 12.5, clip: "abcd1234" })).toEqual({ t: 12.5, clip: "abcd1234" });
    expect(readVideoTime({ t: 0, clip: "a" })).toBeUndefined();
    expect(readVideoTime({ t: Number.NaN, clip: "a" })).toBeUndefined();
    expect(readVideoTime({ t: 1e9, clip: "a" })).toBeUndefined();
    expect(readVideoTime({ t: 3, clip: "x".repeat(17) })).toBeUndefined();
    expect(readVideoTime({ t: 3 })).toBeUndefined();
    expect(readVideoTime(null)).toBeUndefined();
    expect(readVideoTime("3")).toBeUndefined();
  });
});
