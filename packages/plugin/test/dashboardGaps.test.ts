// What the Dashboard needed of the contract (wiki: Dashboard plugin, "As built: the plugin"): a
// view's announcements, the framed `ui-panel`, the focused tab in a `ui-tabs` key event, and the
// cap on a `ui-slot`'s context.

import { describe, expect, expectTypeOf, it } from "vitest";
import { COMPONENTS, type ComponentEvents, type ComponentProps, type KeyPayload } from "../src/components";
import type { Tone } from "../src/contract";
import { ANNOUNCE_GAP_MS, ANNOUNCE_TEXT_MAX, type WorkerMessage } from "../src/protocol";
import { OWNED_SLOT_CONTEXT_MAX_BYTES, SLOT_CONTEXT_MAX_BYTES } from "../src/slot";
import { createView } from "../src/view/view";
import * as viewToolkit from "../src/view/index";
import * as contract from "../src/index";
import { fakePort } from "./fakePort";

describe("announce", () => {
  it("posts one line, polite unless assertive, and nothing for blank text", () => {
    const { port, posted } = fakePort();
    const view = createView(port);
    view.announce("  Runs moved\n to place 2 ");
    view.announce("Could not save", { assertive: true });
    view.announce("   ");
    view.announce("x".repeat(ANNOUNCE_TEXT_MAX + 50));
    expect(posted).toEqual([
      { t: "announce", text: "Runs moved to place 2" },
      { t: "announce", text: "Could not save", assertive: true },
      { t: "announce", text: "x".repeat(ANNOUNCE_TEXT_MAX) },
    ]);
    expect([ANNOUNCE_TEXT_MAX, ANNOUNCE_GAP_MS]).toEqual([300, 500]);
    expectTypeOf<{ t: "announce"; text: string }>().toExtend<WorkerMessage>();
    expect(typeof viewToolkit.announce).toBe("function");
  });
});

describe("ui-panel", () => {
  it("is a framed surface with children, a label, two marks and a tone, and no events", () => {
    expect(COMPONENTS["ui-panel"]).toEqual({ props: ["label", "lent", "missing", "tone"], events: [], children: true });
    expectTypeOf<ComponentProps["ui-panel"]>().toEqualTypeOf<{ label?: string; lent?: boolean; missing?: boolean; tone?: Tone }>();
    const { port } = fakePort();
    const v = createView(port);
    const frame = v.el("ui-panel", { label: "Runs, lent by Runner", lent: true }, [v.el("ui-row", { pad: 3 }, ["Runs"]), v.el("ui-divider"), v.el("ui-stack", { pad: 3 }, ["…"])]);
    expect(frame.children).toHaveLength(3);
  });
});

describe("ui-tabs key events", () => {
  it("say which tab the keys were pressed on", () => {
    expectTypeOf<ComponentEvents["ui-tabs"]["key"]["key"]>().toEqualTypeOf<string | undefined>();
    expectTypeOf<ComponentEvents["ui-tabs"]["key"]>().toExtend<KeyPayload>();
    const { port } = fakePort();
    const v = createView(port);
    v.el("ui-tabs", { label: "Dashboards", keys: ["Alt+ArrowLeft"] }, [], {
      key: (p) => { expectTypeOf(p.key).toEqualTypeOf<string | undefined>(); },
    });
  });
});

describe("a slot's context", () => {
  it("is capped at 4 KiB, and 20 KiB in a slot of the view's own plugin, both values exported", () => {
    expect([SLOT_CONTEXT_MAX_BYTES, OWNED_SLOT_CONTEXT_MAX_BYTES]).toEqual([4096, 20480]);
    expect(contract.OWNED_SLOT_CONTEXT_MAX_BYTES).toBe(20480);
    expect(viewToolkit.SLOT_CONTEXT_MAX_BYTES).toBe(4096);
  });
});
