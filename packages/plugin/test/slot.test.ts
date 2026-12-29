// `ui-slot` hosting a plugin's view slot: its props and its `config` event as data, and the
// hosted view's `saveConfig`, answered by a `result` of the same count as `call`'s.

import { describe, expect, expectTypeOf, it } from "vitest";
import { COMPONENTS, type ComponentEvents, type ComponentProps } from "../src/components";
import type { WidgetCommands } from "../src/diff";
import { SLOT_HEADING_OFFSET_MAX } from "../src/slot";
import * as viewToolkit from "../src/view/index";
import { CallError, createView } from "../src/view/view";
import { fakePort } from "./fakePort";

const init = { t: "init", api: 1, slot: "dashboard.panel", context: { config: {} }, theme: { mode: "light", tokens: {} }, locale: "en", size: "regular" } as const;

describe("ui-slot", () => {
  it("names one contribution and sends config, answered by the config-result command", () => {
    expect(COMPONENTS["ui-slot"]).toEqual({ props: ["slot", "contribution", "context", "layout", "fallback", "headingOffset"], events: ["config"], children: false });
    expectTypeOf<ComponentEvents["ui-slot"]["config"]>().toEqualTypeOf<{ request: string; config: Record<string, unknown> }>();
    expectTypeOf<WidgetCommands["ui-slot"]["config-result"]>().toEqualTypeOf<{ request: string; error?: string }>();
    const { port, posted } = fakePort();
    const v = createView(port);
    const slot = v.el("ui-slot", { slot: "dashboard.panel", contribution: "runner.runs", context: { instance: "p_1", config: {} } }, [], { config: () => undefined });
    v.command(slot, "config-result", { request: "r1", error: "Too large: at most 16 KB." });
    expect(posted.at(-1)).toEqual({ t: "command", node: slot.id, name: "config-result", args: { request: "r1", error: "Too large: at most 16 KB." } });
  });
});

describe("ui-slot's headingOffset", () => {
  it("is a number the owner's node carries, at most SLOT_HEADING_OFFSET_MAX, exported to views too", () => {
    expectTypeOf<ComponentProps["ui-slot"]["headingOffset"]>().toEqualTypeOf<number | undefined>();
    expect(SLOT_HEADING_OFFSET_MAX).toBe(4);
    expect(viewToolkit.SLOT_HEADING_OFFSET_MAX).toBe(4);
    const { port } = fakePort();
    const v = createView(port);
    const slot = v.el("ui-slot", { slot: "dashboard.panel", contribution: "runner.runs", headingOffset: 2 });
    expect(slot.props.headingOffset).toBe(2);
  });
});

describe("saveConfig", () => {
  it("posts config with the next call id and resolves on an ok result", async () => {
    const { port, posted, shell } = fakePort();
    const v = createView(port);
    shell(init);
    const first = v.call("x");
    const saved = v.saveConfig({ text: "Hi" });
    expect(posted.slice(-2)).toEqual([{ t: "call", id: 1, handler: "x", args: {} }, { t: "config", id: 2, config: { text: "Hi" } }]);
    shell({ t: "result", id: 2, ok: true, value: null });
    await expect(saved).resolves.toBeUndefined();
    shell({ t: "result", id: 1, ok: true, value: 3 });
    await expect(first).resolves.toBe(3);
  });

  it("rejects with the host's refusal, and with disposed once the view is gone", async () => {
    const { port, shell } = fakePort();
    const v = createView(port);
    shell(init);
    const refused = v.saveConfig({ text: "x".repeat(10) });
    shell({ t: "result", id: 1, ok: false, error: { code: "refused", message: "Too large: at most 16 KB." } });
    await expect(refused).rejects.toEqual(new CallError("refused", "Too large: at most 16 KB."));
    const waiting = v.saveConfig({});
    shell({ t: "dispose" });
    await expect(waiting).rejects.toMatchObject({ code: "disposed" });
    await expect(v.saveConfig({})).rejects.toMatchObject({ code: "disposed" });
  });
});
