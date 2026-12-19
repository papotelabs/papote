// `ui-date-field` and `ui-time-field` (src/dateTime.ts), and `ui-image`'s opt-in pointer events
// (src/image.ts): their entries in COMPONENTS, the types a view's nodes and events take, and the
// checks of a day and a time of day.

import { describe, expect, expectTypeOf, it } from "vitest";
import { COMPONENTS, type ComponentEvents, type ComponentProps } from "../src/components";
import { isDateValue, isTimeValue } from "../src/dateTime";
import { IMAGE_DRAG_EVERY_MS, IMAGE_DRAG_THRESHOLD, IMAGE_WHEEL_EVERY_MS, type ImageClick, type ImageDrag, type ImageWheel } from "../src/image";
import { createView, type Port } from "../src/view/view";

const port: Port = { postMessage: () => undefined, addEventListener: () => undefined };

describe("the date and time fields", () => {
  it("are listed with a label, a hint, an error and a change", () => {
    for (const tag of ["ui-date-field", "ui-time-field"] as const) {
      expect(COMPONENTS[tag].children).toBe(false);
      expect(COMPONENTS[tag].props).toEqual(["label", "labelHidden", "value", "min", "max", "disabled", "hint", "error"]);
      expect(COMPONENTS[tag].events).toEqual(["change"]);
    }
    expectTypeOf<ComponentEvents["ui-date-field"]["change"]>().toEqualTypeOf<{ value: string }>();
    expectTypeOf<ComponentEvents["ui-time-field"]["change"]>().toEqualTypeOf<{ value: string }>();
    expectTypeOf<ComponentProps["ui-date-field"]["value"]>().toEqualTypeOf<string | undefined>();
  });

  it("are taken as nodes", () => {
    const v = createView(port);
    const day = v.el("ui-date-field", { label: "Day", value: "2026-12-19", min: "2026-01-01", hint: "The day of the event" }, [], { change: () => undefined });
    const time = v.el("ui-time-field", { label: "Starts", value: "14:30", error: "Before the end" });
    expect([day.tag, time.tag]).toEqual(["ui-date-field", "ui-time-field"]);
  });

  it("tell a real day written YYYY-MM-DD", () => {
    expect(isDateValue("2026-12-19")).toBe(true);
    expect(isDateValue("2024-02-29")).toBe(true);
    expect(isDateValue("2026-02-29")).toBe(false);
    expect(isDateValue("2026-13-01")).toBe(false);
    expect(isDateValue("2026-00-10")).toBe(false);
    expect(isDateValue("2026-01-00")).toBe(false);
    expect(isDateValue("0000-01-01")).toBe(false);
    expect(isDateValue("19/12/2026")).toBe(false);
    expect(isDateValue(20261219)).toBe(false);
  });

  it("tell a time of day written HH:MM, 24-hour", () => {
    expect(isTimeValue("00:00")).toBe(true);
    expect(isTimeValue("23:59")).toBe(true);
    expect(isTimeValue("24:00")).toBe(false);
    expect(isTimeValue("9:05")).toBe(false);
    expect(isTimeValue("09:60")).toBe(false);
    expect(isTimeValue("09:05:00")).toBe(false);
    expect(isTimeValue(null)).toBe(false);
  });
});

describe("ui-image's pointer events", () => {
  it("are listed beside load and error, with their payloads typed", () => {
    expect(COMPONENTS["ui-image"].events).toEqual(["load", "error", "click", "drag", "dragend", "wheel"]);
    expectTypeOf<ComponentEvents["ui-image"]["click"]>().toEqualTypeOf<ImageClick>();
    expectTypeOf<ComponentEvents["ui-image"]["drag"]>().toEqualTypeOf<ImageDrag>();
    expectTypeOf<ComponentEvents["ui-image"]["dragend"]>().toEqualTypeOf<ImageDrag>();
    expectTypeOf<ComponentEvents["ui-image"]["wheel"]>().toEqualTypeOf<ImageWheel>();
    expectTypeOf<ImageWheel["deltaY"]>().toEqualTypeOf<-1 | 1>();
    expect([IMAGE_DRAG_THRESHOLD, IMAGE_DRAG_EVERY_MS, IMAGE_WHEEL_EVERY_MS]).toEqual([4, 50, 100]);
  });

  it("are listened to on a node", () => {
    const v = createView(port);
    const img = v.el("ui-image", { label: "Map of Lyon", source: "map.render" }, [], {
      click: (e) => { expectTypeOf(e.x).toEqualTypeOf<number>(); },
      dragend: (e) => { expectTypeOf(e.dx).toEqualTypeOf<number>(); },
      wheel: (e) => { expectTypeOf(e.deltaY).toEqualTypeOf<-1 | 1>(); },
    });
    expect(img.tag).toBe("ui-image");
  });
});
