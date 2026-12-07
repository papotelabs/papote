// The views' side of the backend (backend/src/plugin.rs): each handler called, its answer checked
// (shared/types.ts) before anything is drawn from it. A failure is the backend's own sentence,
// shown as it is.

import { ask, type Outcome } from "@papote/plugin/view";
import type { Kind } from "../shared/format.ts";
import { asListing, asRecord, asSummary, type Listing, type MockupRecord, type MockupSummary } from "../shared/types.ts";

/** How a call ended: its checked value, or why not (the SDK's `Outcome`). */
export type { Outcome };

export class Backend {
  private readonly unreadable: string;

  constructor(unreadable: string) {
    this.unreadable = unreadable;
  }

  list(): Promise<Outcome<Listing>> {
    return ask("list", {}, asListing, this.unreadable);
  }

  get(id: string): Promise<Outcome<MockupRecord>> {
    return ask("get", { id }, asRecord, this.unreadable);
  }

  create(name: string, dir: string, kind: Kind): Promise<Outcome<MockupSummary>> {
    return ask("create", { name, dir, kind }, asSummary, this.unreadable);
  }

  move(id: string, name: string, dir: string): Promise<Outcome<MockupSummary>> {
    return ask("move", { id, name, dir }, asSummary, this.unreadable);
  }

  remove(id: string): Promise<Outcome<unknown>> {
    return ask("delete", { id }, (v) => v ?? {}, this.unreadable);
  }
}
