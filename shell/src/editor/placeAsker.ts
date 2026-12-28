// What a document's client (extensionClient.ts) and a diff side's (sideClient.ts) answer the same
// way once their own `atPlace` has asked the contributors.

import type { EDITOR_PLACED_SLOTS, EditorExtendParams } from "@papote/plugin";
import { definitionsOf, referencesOf, type Definition, type PlaceSlot, type Reference } from "./extensionItems";

/** What a place's ask adds to the slot's `position`. */
export type AskExtra = Partial<Pick<EditorExtendParams, "trigger" | "newName" | "range" | "only" | "options">>;

export abstract class PlaceAsker {
  /** The contributors' results of the placed slot `name` at `pos`; null when it could not be asked or the text moved. */
  protected abstract atPlace(name: (typeof EDITOR_PLACED_SLOTS)[number], pos: number, extra?: AskExtra): Promise<unknown[] | null>;

  /** The `definition`, `typeDefinition` or `implementation` slot at `pos`. */
  async places(name: PlaceSlot, pos: number): Promise<Definition[]> {
    const results = await this.atPlace(name, pos);
    return results ? definitionsOf(results, name) : [];
  }

  /** The `references` slot at `pos`; null when it could not be asked (the text moved, a failure). */
  async references(pos: number): Promise<Reference[] | null> {
    const results = await this.atPlace("references", pos);
    return results ? referencesOf(results) : null;
  }
}
