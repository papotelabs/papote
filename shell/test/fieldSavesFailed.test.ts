// A failed save is remembered: the card keeps saying so (`failed()`) and never shows "Saved." while
// the field that failed is neither sent again nor put back, whatever else is typed or saved meanwhile.

import { createRoot } from "solid-js";
import { afterEach, describe, expect, it, vi } from "vitest";
import { createFieldSaves, type FieldOutcome } from "../src/state/fieldSaves";

type Draft = Record<string, string>;
let dispose: (() => void) | undefined;
afterEach(() => { dispose?.(); dispose = undefined; });

/** A form of fields a and b; `a` fails the first time it is sent, `succeed` makes it work. */
function setup() {
  let aCalls = 0;
  const save = vi.fn<(key: string, draft: string) => Promise<FieldOutcome>>((key) => {
    if (key === "a") {
      aCalls += 1;
      if (aCalls === 1) return Promise.resolve({ kind: "failed", error: "x" });
    }
    return Promise.resolve({ kind: "saved" });
  });
  return createRoot((d) => {
    dispose = d;
    const form = createFieldSaves<Draft, string, Record<string, unknown>>({
      place: () => "here",
      samePlace: (x, y) => x === y,
      valuesOf: () => ({}),
      save: (key, draft) => save(key, draft),
      lost: () => undefined,
    });
    return { form, save };
  });
}

type Form = ReturnType<typeof setup>["form"];

async function commitAndAnswer(form: Form, key: string, text: string) {
  form.edit(key, text);
  form.commit(key);
  await vi.waitFor(() => { expect(form.status()).not.toBe("saving"); });
}

async function failFirst(form: Form) {
  await commitAndAnswer(form, "a", "1");
  await vi.waitFor(() => { expect(form.failed()).toBe("x"); });
}

describe("a failed field", () => {
  it("keeps the card failed when another field is saved", async () => {
    const { form } = setup();
    await failFirst(form);
    await commitAndAnswer(form, "b", "2");
    await vi.waitFor(() => { expect(form.status()).not.toBe("saving"); });
    expect(form.failed()).toBe("x");
    expect(form.status()).not.toBe("saved");
  });

  it("keeps the card failed while another field is typed", async () => {
    const { form } = setup();
    await failFirst(form);
    form.edit("b", "2");
    expect(form.failed()).toBe("x");
  });

  it("is sent again when committed again, and the card is clear once that works", async () => {
    const { form, save } = setup();
    await failFirst(form);
    await commitAndAnswer(form, "b", "2");
    expect(form.failed()).toBe("x");
    form.commit("a");
    await vi.waitFor(() => { expect(form.failed()).toBeNull(); });
    expect(save.mock.calls.filter(([key]) => key === "a")).toHaveLength(2);
    await vi.waitFor(() => { expect(form.status()).toBe("saved"); });
  });

  it("is cleared when it is put back", async () => {
    const { form } = setup();
    await failFirst(form);
    expect(form.revert("a")).toBe(true);
    expect(form.failed()).toBeNull();
  });
});
