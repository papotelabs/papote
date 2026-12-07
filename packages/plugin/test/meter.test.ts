// The meters and status family (packages/plugin/src/meter.ts): their entries in COMPONENTS, the
// types a view's nodes take, and the one state vocabulary with its tone and icon maps.

import { describe, expect, expectTypeOf, it } from "vitest";
import { COMPONENTS, type ComponentProps } from "../src/components";
import { MAX_SEGMENTS, STATE_ICON, STATE_TONE, STATUS_STATES, TIME_MODES, iconOfState, isStatusState, toneOfState, type StatusState } from "../src/meter";
import { createView, type Port } from "../src/view/view";

const port: Port = { postMessage: () => undefined, addEventListener: () => undefined };

describe("the meters and status components", () => {
  it("are leaves without events, each with its props", () => {
    for (const tag of ["ui-meter", "ui-gauge", "ui-status-dot", "ui-status", "ui-time"] as const) {
      expect(COMPONENTS[tag].events).toEqual([]);
      expect(COMPONENTS[tag].children).toBe(tag === "ui-status");
    }
    expect(COMPONENTS["ui-progress"].props).toEqual(["label", "value", "max", "tone", "threshold", "segments", "valueText"]);
    expect(COMPONENTS["ui-time"].props).toEqual(["at", "mode", "until", "done", "precision"]);
    expect(COMPONENTS["ui-status"].props).toEqual(["state", "detail", "icon"]);
  });

  it("build typed nodes", () => {
    const v = createView(port);
    const nodes = [
      v.el("ui-progress", { label: "Memory", value: 6, max: 16, threshold: 12, segments: [{ value: 2, tone: "danger" }] }),
      v.el("ui-meter", { label: "CPU", value: 40, text: "40%", threshold: 80, size: "small" }),
      v.el("ui-gauge", { label: "Disk", value: 0.3, max: 1, text: "30%", showLabel: true, size: "large" }),
      v.el("ui-status-dot", { label: "Running", state: "running" }),
      v.el("ui-status", { state: "failed", detail: "exit 1" }, ["Failed"]),
      v.el("ui-time", { at: 0, mode: "countdown", done: "Now" }),
    ];
    expect(nodes.map((n) => n.tag)).toEqual(["ui-progress", "ui-meter", "ui-gauge", "ui-status-dot", "ui-status", "ui-time"]);
    expectTypeOf<ComponentProps["ui-status"]["state"]>().toEqualTypeOf<StatusState>();
    expectTypeOf<ComponentProps["ui-time"]["mode"]>().toEqualTypeOf<"relative" | "duration" | "countdown" | undefined>();
  });
});

describe("the state vocabulary", () => {
  it("gives every state a tone and an icon", () => {
    expect(Object.keys(STATE_TONE)).toEqual([...STATUS_STATES]);
    expect(Object.keys(STATE_ICON)).toEqual([...STATUS_STATES]);
    expect(STATE_TONE).toMatchObject({ running: "primary", succeeded: "success", failed: "danger", stopped: "neutral", pending: "warning", error: "danger" });
    expect(STATE_ICON).toMatchObject({ running: "loader", succeeded: "circle-check", failed: "circle-x", stopped: "circle-stop" });
  });

  it("reads a word that is no state as neutral", () => {
    expect(isStatusState("running")).toBe(true);
    expect(isStatusState("constructor")).toBe(false);
    expect(toneOfState("failed")).toBe("danger");
    expect(toneOfState("exploded")).toBe("neutral");
    expect(iconOfState("exploded")).toBe("circle");
  });

  it("keeps the other constants", () => {
    expect(MAX_SEGMENTS).toBe(12);
    expect(TIME_MODES).toEqual(["relative", "duration", "countdown"]);
  });
});
