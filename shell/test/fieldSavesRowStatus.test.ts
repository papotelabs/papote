// The status a field's row shows (fieldSaves.ts's `statusOf`): the field the person last changed,
// and only it. With `retryRefused`, a save tries the refused fields again; that retry does not move
// "Saved." to the row of the field tried again.

import { createRoot } from "solid-js";
import { afterEach, describe, expect, it, vi } from "vitest";
import { createFieldSaves, type FieldOutcome } from "../src/state/fieldSaves";

type Draft = Record<string, string>;
let dispose: (() => void) | undefined;
afterEach(() => { dispose?.(); dispose = undefined; });

/** Fields min and max; min is refused the first time (above max), then passes once max is saved. */
function setup() {
  let minCalls = 0;
  const save = vi.fn<(key: string) => Promise<FieldOutcome>>((key) => {
    if (key === "min" && ++minCalls === 1) return Promise.resolve({ kind: "refused", error: "above max" });
    return Promise.resolve({ kind: "saved" });
  });
  return createRoot((d) => {
    dispose = d;
    const form = createFieldSaves<Draft, string, Record<string, unknown>>({
      place: () => "here", samePlace: (x, y) => x === y, valuesOf: () => ({}),
      save: (key) => save(key), lost: () => undefined, retryRefused: true,
    });
    return { form, save };
  });
}

describe("a row's save status", () => {
  it("stays on the field changed while a refused one is tried again", async () => {
    const { form, save } = setup();
    form.edit("min", "9");
    form.commit("min");
    await vi.waitFor(() => { expect(form.error("min")).toBe("above max"); });
    expect(form.statusOf("min")).toBeNull();
    form.edit("max", "10");
    form.commit("max");
    // max saved, then min sent again and saved too.
    await vi.waitFor(() => { expect(save.mock.calls.filter(([k]) => k === "min")).toHaveLength(2); });
    await vi.waitFor(() => { expect(form.status()).toBe("saved"); });
    expect(form.statusOf("max")).toBe("saved");
    expect(form.statusOf("min")).toBeNull();
  });
});
