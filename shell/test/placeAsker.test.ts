// What a document's client and a diff side's answer the same way (editor/placeAsker.ts): the
// results the contributors gave at a place, read as definitions or references.

import { describe, expect, it } from "vitest";
import type { AskExtra } from "../src/editor/placeAsker";
import { PlaceAsker } from "../src/editor/placeAsker";

class Asking extends PlaceAsker {
  asked: { name: string; pos: number; extra?: AskExtra }[] = [];
  constructor(private readonly results: unknown[] | null) {
    super();
  }

  protected atPlace(name: string, pos: number, extra?: AskExtra): Promise<unknown[] | null> {
    this.asked.push({ name, pos, extra });
    return Promise.resolve(this.results);
  }
}

describe("PlaceAsker", () => {
  it("asks the slot it was given, at the place", async () => {
    const asker = new Asking([]);
    await asker.places("typeDefinition", 7);
    await asker.references(3);
    expect(asker.asked).toEqual([{ name: "typeDefinition", pos: 7, extra: undefined }, { name: "references", pos: 3, extra: undefined }]);
  });

  it("answers no definition and no references when it could not be asked", async () => {
    const asker = new Asking(null);
    expect(await asker.places("definition", 0)).toEqual([]);
    expect(await asker.references(0)).toBeNull();
  });

  it("answers an empty list of references when the contributors had none", async () => {
    expect(await new Asking([]).references(0)).toEqual([]);
  });
});
