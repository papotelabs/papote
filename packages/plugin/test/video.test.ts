// `ui-video` in the contract (packages/plugin/src/video.ts): its entry in COMPONENTS, its props
// check and the checks on a handler's answer.

import { describe, expect, expectTypeOf, it } from "vitest";
import { COMPONENTS, MAX_VIDEO_BYTES, checkVideoAnswer, videoPropsProblem, type ComponentProps, type VideoProps } from "../src/index.js";

describe("ui-video's entry", () => {
  it("lists its props and events, with no children", () => {
    expect(COMPONENTS["ui-video"]).toEqual({
      props: ["label", "source", "args", "rev", "loop", "muted", "autoplay", "controls", "maxHeight"],
      events: ["load", "error"],
      children: false,
    });
    expectTypeOf<ComponentProps["ui-video"]>().toEqualTypeOf<VideoProps>();
  });

  it("refuses props that cannot fetch", () => {
    expect(videoPropsProblem({ label: "Clip", source: "evidence", args: { path: "a.webm" } })).toBeNull();
    expect(videoPropsProblem({ source: "evidence" })).toContain("label");
    expect(videoPropsProblem({ label: "Clip", source: "no way" })).toContain("source");
  });
});

describe("checkVideoAnswer", () => {
  it("accepts padded base64 WebM, any case of the type", () => {
    expect(checkVideoAnswer({ mime: " Video/WebM ", data: "AAA=" })).toEqual({ ok: true, mime: "video/webm", data: "AAA=", bytes: 2 });
    expect(checkVideoAnswer({ mime: "video/webm", data: "AAAA" })).toMatchObject({ ok: true, bytes: 3 });
  });

  it("refuses what is not an answer, another type, bad base64 and a clip over the cap", () => {
    const code = (answer: unknown, max?: number) => {
      const r = checkVideoAnswer(answer, max);
      return r.ok ? "ok" : r.code;
    };
    expect(code(null)).toBe("bad-answer");
    expect(code({ mime: "video/mp4", data: "AAAA" })).toBe("bad-mime");
    expect(code({ mime: "video/webm", data: "" })).toBe("bad-base64");
    expect(code({ mime: "video/webm", data: "AAA" })).toBe("bad-base64");
    expect(code({ mime: "video/webm", data: "AA\"x" })).toBe("bad-base64");
    expect(code({ mime: "video/webm", data: "AAAAAAAA" }, 5)).toBe("too-large");
    expect(code({ mime: "video/webm", data: "A".repeat(4 * MAX_VIDEO_BYTES) })).toBe("too-large");
    expect(checkVideoAnswer({ mime: "video/webm", data: "AAAAAAAA" }, 5)).toMatchObject({ message: "The video is over 0 MB." });
  });
});
