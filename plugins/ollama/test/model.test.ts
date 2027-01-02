// The views' model and the check of the backend's answer: sizes, a model's details, the share on
// the GPU, when a model unloads, the server's badge and an answer from another backend version.

import { describe, expect, it } from "vitest";
import { downloadOf, isFailedEvent, searchOf, stateOf, tagSizeOf } from "../shared/types.ts";
import {
  NEVER_AFTER_MS, columnsOf, detailOf, downloadLine, downloadPercent, entryDetail, expiryOf, gpuShare, localTags, parseName, processorText, rowState, serverLook, sizeRange, sizeText, totalBytes,
} from "../views/model.ts";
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

  it("reads who started the server and what is followed, an older backend's answer as nothing followed", () => {
    const old = stateOf(answer);
    expect(old).toMatchObject({ origin: null, startedAt: null, starting: false, programMissing: false, download: null, loading: [], removing: null });
    const st = stateOf({ ...answer, origin: "papote", startedAt: 5, starting: true, programMissing: true, loading: ["a", 3], removing: "b", download: { model: "m", state: "running", completed: 1, total: null } });
    expect(st).toMatchObject({ origin: "papote", startedAt: 5, starting: true, programMissing: true, loading: ["a"], removing: "b" });
    expect(st?.download).toEqual({ model: "m", update: false, state: "running", completed: 1, total: null, rate: null, remainingMs: null, reason: null });
    expect(stateOf({ ...answer, origin: "mars" })?.origin).toBeNull();
  });
});

describe("the other answers and events", () => {
  it("check a download, a search, a tag's size and a failure", () => {
    expect(downloadOf({ model: "", state: "running" })).toBeNull();
    expect(downloadOf({ model: "m", state: "paused" })).toBeNull();
    expect(downloadOf({ model: "m", state: "failed", completed: -1, reason: "no" })).toMatchObject({ completed: 0, reason: "no" });
    expect(searchOf({ state: "results", results: [{ name: "qwen3", sizes: ["8b", 1], community: 1 }, { name: "" }] })).toEqual({
      state: "results", reason: null,
      results: [{ name: "qwen3", community: false, description: null, sizes: ["8b"], capabilities: [], downloads: null, updated: null }],
    });
    expect(searchOf({ state: "maybe" })).toBeNull();
    expect(searchOf("x")).toBeNull();
    expect(tagSizeOf({ name: "a:b", found: true, size: 3, page: "p" })).toEqual({ name: "a:b", found: true, size: 3, page: "p" });
    expect(tagSizeOf({ name: "a:b", found: "yes", page: "p" })).toBeNull();
    expect(isFailedEvent({ what: "start", reason: "x" })).toBe(true);
    expect(isFailedEvent({ what: "start", reason: "" })).toBe(false);
  });
});

describe("a model's row", () => {
  const running = [{ name: "a", size: 1, sizeVram: 1, expiresAt: null, contextLength: null, parameterSize: null, quantization: null }];
  it("is loaded, on disk, loading or deleting", () => {
    expect(rowState("a", { running, loading: [], removing: null }).state).toBe("loaded");
    expect(rowState("b", { running, loading: [], removing: null })).toEqual({ state: "onDisk", running: null });
    expect(rowState("b", { running: null, loading: ["b"], removing: null }).state).toBe("loading");
    expect(rowState("a", { running, loading: [], removing: "a" }).state).toBe("deleting");
  });
});

describe("a download's line", () => {
  const d = { model: "m", update: false, state: "running" as const, completed: 2_297_000_000, total: 5_616_000_000, rate: 39_845_888, remainingMs: 61_000, reason: null };
  it("says how much, how fast and how long is left, as known", () => {
    expect(nbsp(downloadLine(d, s))).toBe("2.14 GB of 5.23 GB · 38 MB/s · about 2 min left");
    expect(nbsp(downloadLine({ ...d, total: null, rate: null, remainingMs: null }, s))).toBe("2.14 GB so far");
    expect(downloadPercent(d)).toBe(41);
    expect(downloadPercent({ completed: 1, total: null })).toBeNull();
    expect(downloadPercent({ completed: 9, total: 3 })).toBe(100);
  });
});

describe("a catalogue entry", () => {
  const now = Date.parse("2027-01-01T12:00:00Z");
  const e = { name: "qwen3", community: false, description: "Qwen models.", sizes: ["0.6b", "1.7b", "4b", "8b"], capabilities: [], downloads: 14_200_000, updated: "2026-08-01" };
  it("says what it is, its sizes, downloads and age", () => {
    expect(entryDetail(e, s, now)).toBe("Qwen models. 0.6b to 8b · 14.2M downloads · updated 5 mo. ago");
    expect(entryDetail({ ...e, description: null, sizes: ["30b", "480b"], downloads: null, updated: null }, s, now)).toBe("No description. 30b, 480b");
    expect(entryDetail({ ...e, sizes: [], downloads: null, updated: null }, s, now)).toBe("Qwen models.");
    // A description with no final full stop still stands apart from the facts.
    expect(entryDetail({ ...e, description: "Qwen models in various sizes", downloads: null, updated: null }, s, now)).toBe("Qwen models in various sizes. 0.6b to 8b");
    expect(entryDetail({ ...e, description: "Qwen models!", downloads: null, updated: null }, s, now)).toBe("Qwen models! 0.6b to 8b");
    expect(sizeRange([], s)).toBe("");
  });
});

describe("a model's name", () => {
  it("is split into the model and its tag, checked as the registry takes it", () => {
    expect(parseName(" qwen3:8b ")).toEqual({ model: "qwen3", tag: "8b", full: "qwen3:8b" });
    expect(parseName("qwen3")).toEqual({ model: "qwen3", tag: "latest", full: "qwen3:latest" });
    expect(parseName("user/model:q4_K_M")).toEqual({ model: "user/model", tag: "q4_K_M", full: "user/model:q4_K_M" });
    // `library/` is the library's own, as the backend reads it; another namespace stays.
    expect(parseName("library/qwen3:8b")).toEqual({ model: "qwen3", tag: "8b", full: "qwen3:8b" });
    expect(parseName("libraryx/qwen3")?.full).toBe("libraryx/qwen3:latest");
    for (const bad of ["", "a/b/c", "../x", "-x", "qwen3:", "qwen3:8b; rm", "a..b", "qwen3:x..y", "host.com/a/b:c"]) expect(parseName(bad)).toBeNull();
    expect([...localTags("qwen3", [{ name: "qwen3:4b" }, { name: "qwen3-coder:30b" }, { name: "bad name" }])]).toEqual(["4b"]);
  });
});
