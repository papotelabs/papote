// The views' model and the checks of what the backend answers.

import { describe, expect, it } from "vitest";
import { cardDataOf, jobOf, jobsEventOf, literalsOf, stateOf, workflowListOf } from "../shared/types.ts";
import { activeImage, defaultProblem, firstLine, idFromName, imageRoute, imageStateText, looksAbsolute, parseDefault, phaseOf, shortPrompt, sizeText, startFolder, vramText } from "../views/model.ts";
import { strings } from "../views/strings.ts";
import { DOWN, UP, image, job, list } from "./fixtures.ts";

const s = strings("en");

describe("the answers' checks", () => {
  it("read the state, and refuse what is not one", () => {
    const st = stateOf(UP)!;
    expect(st).toMatchObject({ up: true, version: "0.50.0", found: "C:\\Comfy", workflowsOn: 1, workflowsTotal: 2, run: null, startForAgents: true });
    expect(stateOf({ ...UP, run: { id: "r1", state: "failed", live: false, exitCode: 1, lastLines: ["a", 2] } })!.run).toEqual({ id: "r1", state: "failed", live: false, exitCode: 1, lastLines: ["a"] });
    expect(stateOf(null)).toBeNull();
    expect(stateOf({ comfy: {} })).toBeNull();
    expect(stateOf({ comfy: { up: false } })).toMatchObject({ address: "127.0.0.1:8188", queue: null, workflowsOn: 0 });
  });

  it("read a run and drop an image of an unknown state", () => {
    const j = jobOf(job({ images: [image(), { id: "x", state: "lost" }, 3] }))!;
    expect(j.images).toHaveLength(1);
    expect(j.images[0]).toMatchObject({ filename: "papote_00001_.png", seed: 42 });
    expect(jobOf({ id: "r", prompt: 1, images: [] })).toBeNull();
    expect(jobsEventOf({ jobs: [job(), null] })).toHaveLength(1);
    expect(jobsEventOf(null)).toEqual([]);
  });

  it("read the workflows, their inputs and the literals", () => {
    const l = workflowListOf(list())!;
    expect(l.workflows.map((w) => w.id)).toEqual(["z-image-turbo", "sdxl"]);
    expect(workflowListOf({ workflows: [{ id: "a", name: "A", inputs: [{ name: "x", kind: "list" }], problems: null, lastTest: { ok: true, at: 5 } }] })!.workflows[0]).toMatchObject({ inputs: [], problems: null, lastTest: { ok: true, at: 5, seconds: null } });
    expect(workflowListOf({})).toBeNull();
    expect(literalsOf({ literals: [{ node: "3", field: "cfg", kind: "number", label: "3 KSampler › cfg" }, { node: 1 }] })).toEqual([{ node: "3", field: "cfg", kind: "number", label: "3 KSampler › cfg" }]);
    expect(literalsOf([])).toBeNull();
  });

  it("read a card's data, or none for another version's", () => {
    expect(cardDataOf({ job: "rabc1234", prompt: "a fox", workflow: "z", seeds: [1, null], received: "Made 1 image." })).toMatchObject({ workflowName: "z", seeds: [1, null], received: "Made 1 image." });
    expect(cardDataOf({ v: 2 })).toBeNull();
  });
});

describe("the model", () => {
  it("tells where ComfyUI is and what Start uses", () => {
    expect(phaseOf(stateOf(UP)!)).toBe("up");
    expect(phaseOf(stateOf(DOWN)!)).toBe("down");
    expect(phaseOf(stateOf({ ...DOWN, run: { id: "r1", state: "running", live: true } })!)).toBe("starting");
    expect(startFolder(stateOf(DOWN)!)).toBe("C:\\Comfy");
    expect(startFolder(stateOf({ ...DOWN, folder: "D:\\X" })!)).toBe("D:\\X");
    expect(vramText(stateOf(UP)!, s)).toBe("VRAM 4 GB / 16 GB");
    expect(vramText(stateOf(DOWN)!, s)).toBeNull();
  });

  it("words an image's place", () => {
    const at = (over: Record<string, unknown>) => imageStateText(jobOf(job({ images: [image(over)] }))!.images[0]!, s);
    expect(at({ state: "waiting" })).toBe("Waiting for ComfyUI to start");
    expect(at({ state: "queued", ahead: 2 })).toBe("Waiting in ComfyUI's queue, 2 ahead");
    expect(at({ state: "queued", ahead: 0 })).toBe("Waiting in ComfyUI's queue");
    expect(at({ state: "running" })).toBe("Generating");
    expect(at({ state: "cancelled" })).toBe("Cancelled");
    expect(at({ state: "failed", error: "oom" })).toBe("No image: oom");
    expect(at({ state: "done" })).toBe("");
    expect(activeImage(jobOf(job({ images: [image(), image({ id: "rabc1234-2", state: "queued" })] }))!)?.id).toBe("rabc1234-2");
  });

  it("small helpers", () => {
    expect(shortPrompt("a  long\nprompt", 8)).toBe("a long…");
    expect(sizeText(1, 2)).toBe("1 × 2");
    expect(sizeText(null, 2)).toBeNull();
    expect(firstLine("one\ntwo")).toBe("one");
    expect([looksAbsolute("C:\\x"), looksAbsolute("/opt"), looksAbsolute("x")]).toEqual([true, true, false]);
    expect(idFromName("Flux Portrait — v2!")).toBe("flux-portrait-v2");
    expect(imageRoute(["image", "rabc1234", "2"])).toEqual({ run: "rabc1234", n: 2 });
    expect(imageRoute(["image", "../x", "1"])).toBeNull();
    expect(imageRoute(["image", "rabc1234", "9"])).toBeNull();
    expect(imageRoute(["workflows"])).toBeNull();
    expect([parseDefault("text", " a "), parseDefault("boolean", "true"), parseDefault("boolean", "x"), parseDefault("integer", "3"), parseDefault("integer", "3.5"), parseDefault("number", "1.5"), parseDefault("number", ""), parseDefault("number", "x")])
      .toEqual([" a ", true, null, 3, null, 1.5, null, null]);
    // Plain decimal notation only: nothing else is read as some other number.
    expect(["-3", "0x10", "1e3", "99999999999999999999", " 7 "].map((t) => parseDefault("integer", t))).toEqual([-3, null, null, null, 7]);
    expect(["1e3", ".5", "5.", "Infinity", "0x1", "-2.5e-1"].map((t) => parseDefault("number", t))).toEqual([1000, 0.5, 5, null, null, -0.25]);
    expect([defaultProblem("integer", "42x"), defaultProblem("integer", ""), defaultProblem("integer", "42"), defaultProblem("number", "1,5"), defaultProblem("boolean", "yes"), defaultProblem("text", "anything")])
      .toEqual(["notWhole", null, null, "notNumber", "notBoolean", null]);
  });

  it("makes an id from a name, the dashes at its ends left out", () => {
    expect([idFromName("--Flux--"), idFromName("!!"), idFromName("a"), idFromName(" Flux 2 ")]).toEqual(["flux", "", "a", "flux-2"]);
    expect(idFromName(`${"!".repeat(10_000)}x-y${"?".repeat(10_000)}`)).toBe("x-y");
    expect(idFromName("a".repeat(60))).toHaveLength(40);
    expect(s.seconds(2.5)).toBe("2.5 s");
  });
});
