// The views' side of the backend (backend/src/plugin.rs): each handler called, its answer checked
// (shared/types.ts) before anything is drawn from it. A failure is the backend's own sentence
// ("another page is already named …"), shown as it is.

import { call } from "@papote/plugin/view";
import { asListing, asRecord, asSearchResults, type DocRecord, type Listing, type SearchResults, type Source } from "../shared/types.ts";

/** How a call ended: its checked value, or why not. */
export type Outcome<T> = { ok: true; value: T } | { ok: false; reason: string };

function reasonOf(e: unknown): string {
  return e instanceof Error ? e.message : String(e);
}

async function ask<T>(handler: string, args: Record<string, unknown>, check: (v: unknown) => T | null, unreadable: string): Promise<Outcome<T>> {
  try {
    const value = check(await call(handler, args));
    return value === null ? { ok: false, reason: unreadable } : { ok: true, value };
  } catch (e) {
    return { ok: false, reason: reasonOf(e) };
  }
}

const anything = (v: unknown): unknown => v ?? {};

/** The fields of a page that `create` and `update` take. */
export interface PageFields {
  name?: string;
  description?: string;
  dir?: string;
  sources?: Source[];
}

export class Backend {
  private readonly unreadable: string;

  constructor(unreadable: string) {
    this.unreadable = unreadable;
  }

  list(): Promise<Outcome<Listing>> {
    return ask("list", {}, asListing, this.unreadable);
  }

  get(id: string): Promise<Outcome<DocRecord>> {
    return ask("get", { id }, asRecord, this.unreadable);
  }

  create(fields: PageFields): Promise<Outcome<DocRecord>> {
    return ask("create", { ...fields }, asRecord, this.unreadable);
  }

  update(id: string, fields: PageFields): Promise<Outcome<DocRecord>> {
    return ask("update", { id, ...fields }, asRecord, this.unreadable);
  }

  remove(id: string): Promise<Outcome<unknown>> {
    return ask("delete", { id }, anything, this.unreadable);
  }

  adopt(page: string): Promise<Outcome<DocRecord>> {
    return ask("adopt", { page }, asRecord, this.unreadable);
  }

  deleteOrphan(page: string): Promise<Outcome<unknown>> {
    return ask("deleteOrphan", { page }, anything, this.unreadable);
  }

  search(q: string): Promise<Outcome<SearchResults>> {
    return ask("search", { q }, asSearchResults, this.unreadable);
  }
}
