// The views' model and the check of the backend's answer: sizes, a model's details, the share on
// the GPU, when a model unloads, the server's badge and an answer from another backend version.

import { describe, expect, it } from "vitest";
import { stateOf } from "../shared/types.ts";
import { NEVER_AFTER_MS, columnsOf, detailOf, expiryOf, gpuShare, processorText, serverLook, sizeText, totalBytes } from "../views/model.ts";
import { strings } from "../views/strings.ts";

const s = strings("en");
/** Plain spaces for `Intl`'s no-break ones (French puts a narrow one before the unit). */
const nbsp = (t: string) => t.replace(/[  ]/g, " ");

describe("sizes", () => {
  it("are written in binary units with three digits, as the SDK's formats do", () => {
    expect(nbsp(sizeText(2019393189, s))).toBe("1.88 GB");
    expect(nbsp(sizeText(274302450, s))).toBe("262 MB");
    expect(nbsp(sizeText(3825205248, s))).toBe("3.56 GB");
    expect(nbsp(sizeText(512, s))).toBe("512 B");
    expect(nbsp(sizeText(0, s))).toBe("0 B");
  });

  it("say a dash when Ollama gave none", () => {
    expect(sizeText(null, s)).toBe("–");
  });

  it("follow the locale", () => {
    expect(nbsp(sizeText(2019393189, strings("fr-FR")))).toBe("1,88 Go");
  });

  it("add up the sizes known", () => {
    expect(totalBytes([{ size: 1 }, { size: null }, { size: 2 }])).toBe(3);
    expect(totalBytes([])).toBe(0);
  });
});

describe("a model's details", () => {
  it("join the parameters and the quantization said", () => {
    expect(detailOf({ parameterSize: "3.2B", quantization: "Q4_K_M" })).toBe("3.2B · Q4_K_M");
    expect(detailOf({ parameterSize: null, quantization: "F16" })).toBe("F16");
    expect(detailOf({ parameterSize: null, quantization: null })).toBe("");
  });
});

describe("where a loaded model sits", () => {
  it("is all on the GPU, all on the CPU, or split as ollama ps says it", () => {
    expect(processorText({ size: 100, sizeVram: 100 }, s)).toBe("100% GPU");
    expect(processorText({ size: 100, sizeVram: 0 }, s)).toBe("100% CPU");
    expect(processorText({ size: 100, sizeVram: 52 }, s)).toBe("48% CPU / 52% GPU");
    expect(processorText({ size: 1000, sizeVram: 999 }, s)).toBe("100% GPU");
    expect(processorText({ size: 1000, sizeVram: 2 }, s)).toBe("100% CPU");
  });

  it("is unknown when a size is", () => {
    expect(gpuShare({ size: null, sizeVram: 1 })).toBeNull();
    expect(gpuShare({ size: 0, sizeVram: 0 })).toBeNull();
    expect(processorText({ size: 1, sizeVram: null }, s)).toBe("–");
    expect(gpuShare({ size: 10, sizeVram: 20 })).toBe(1);
  });
});

describe("when a model unloads", () => {
  const now = Date.parse("2026-12-17T13:00:00Z");

  it("is a time to come, never, already, or not said", () => {
    expect(expiryOf("2026-12-17T14:04:00+01:00", now)).toEqual({ kind: "at", ms: now + 4 * 60_000 });
    expect(expiryOf("2318-01-01T00:00:00Z", now)).toEqual({ kind: "never" });
    expect(expiryOf(new Date(now + NEVER_AFTER_MS + 1).toISOString(), now)).toEqual({ kind: "never" });
    expect(expiryOf("2026-12-17T12:59:00Z", now)).toEqual({ kind: "past" });
    expect(expiryOf(null, now)).toEqual({ kind: "unknown" });
    expect(expiryOf("soon", now)).toEqual({ kind: "unknown" });
  });
});

describe("the server's badge", () => {
  it("has a state and a word for each server state", () => {
    expect(serverLook("up")).toEqual({ state: "succeeded", word: "up" });
    expect(serverLook("down")).toEqual({ state: "warning", word: "down" });
    expect(serverLook("refused")).toEqual({ state: "error", word: "refused" });
    expect(serverLook("error")).toEqual({ state: "warning", word: "notOllama" });
    expect(s.t("down")).toBe("Not running");
  });
});

describe("the panel's columns", () => {
  it("are the context's 1 to 4, else 1", () => {
    expect(columnsOf({ columns: 2 })).toBe(2);
    expect(columnsOf({ columns: 5 })).toBe(1);
    expect(columnsOf(null)).toBe(1);
  });
});

describe("the backend's answer", () => {
  const answer = {
    url: "http://127.0.0.1:11434", readAt: 1, server: "up", reason: null, version: "0.5.7",
    models: [{ name: "a", size: 1, modifiedAt: null, parameterSize: "7B", quantization: null, family: null, format: null }, { size: 2 }, "x"],
    modelsError: null, running: [], runningError: null,
  };

  it("is checked, a list entry that does not check dropped", () => {
    const st = stateOf(answer);
    expect(st?.server).toBe("up");
    expect(st?.models?.map((m) => m.name)).toEqual(["a"]);
    expect(st?.running).toEqual([]);
  });

  it("is refused when it is not one", () => {
    expect(stateOf(null)).toBeNull();
    expect(stateOf({ ...answer, server: "sleeping" })).toBeNull();
    expect(stateOf({ ...answer, readAt: "1" })).toBeNull();
  });

  it("reads a list that is not one as not read", () => {
    expect(stateOf({ ...answer, models: "x", modelsError: "broken" })?.models).toBeNull();
  });
});
