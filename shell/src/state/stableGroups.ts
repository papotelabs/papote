// The conversations list's groups with a stable identity: one object per group key (its slug),
// kept while the group stays in the list, whose `name` and `rows` follow the source. The list
// draws each group once (SelectList keys its groups by object), so a conversation's update
// redraws that row alone, not every row of the list.

import { createMemo, createRoot, onCleanup, type Accessor } from "solid-js";
import type { Conversation } from "@bindings/Conversation";
import type { ConversationGroup } from "./conversationGroups";

const sameRows = (a: readonly Conversation[], b: readonly Conversation[]): boolean =>
  a === b || (a.length === b.length && a.every((c, i) => c === b[i]));

/**
 * The source's groups as stable objects, in the source's order. A group that leaves the source is
 * forgotten; one that returns is a new object. Call it in a component or a root.
 */
export function createStableGroups(source: Accessor<readonly ConversationGroup[]>): Accessor<ConversationGroup[]> {
  const bySlug = createMemo(() => new Map(source().map((g) => [g.slug, g])));
  const holders = new Map<string | null, { group: ConversationGroup; dispose: () => void }>();
  const make = (slug: string | null, first: ConversationGroup) => createRoot((dispose) => {
    let last = first;
    const current = createMemo(() => { last = bySlug().get(slug) ?? last; return last; });
    const name = createMemo(() => current().name);
    const rows = createMemo(() => current().rows, first.rows, { equals: sameRows });
    const group: ConversationGroup = {
      slug,
      get name() { return name(); },
      get rows() { return rows(); },
    };
    return { group, dispose };
  });
  onCleanup(() => { for (const h of holders.values()) h.dispose(); holders.clear(); });
  return createMemo<ConversationGroup[]>((prev) => {
    const now = source();
    const keep = new Set(now.map((g) => g.slug));
    for (const [slug, h] of holders) {
      if (!keep.has(slug)) { h.dispose(); holders.delete(slug); }
    }
    const out = now.map((g) => {
      let h = holders.get(g.slug);
      if (!h) { h = make(g.slug, g); holders.set(g.slug, h); }
      return h.group;
    });
    return prev.length === out.length && prev.every((g, i) => g === out[i]) ? prev : out;
  }, []);
}
