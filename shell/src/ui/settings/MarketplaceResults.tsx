// Settings › Marketplace's cards: the count line (how many, from where, how sorted, or what a
// search matched), Clear while narrowed, the Updates strip, then one card per plugin: a found one
// (MarketplaceCard) or one only a source lists (MarketplaceRemoteCard).

import { For, Show } from "solid-js";
import type { MarketItem } from "../../state/marketplace";
import { Button } from "../lib";
import { MarketplaceCard } from "./MarketplaceCard";
import { MarketplaceRemoteCard } from "./MarketplaceRemoteCard";
import { MK_COUNT, MK_RESULTS, PLUG_GRID } from "./marketLook";
import { UpdatesStrip } from "./UpdatesStrip";

export function MarketplaceResults(props: {
  items: readonly MarketItem[];
  /** The count line's head, and the line under it. */
  count: string;
  detail: string;
  narrowed: boolean;
  /** Clear's words: "Clear search", "Clear filters" or both. */
  clearLabel: string;
  onClear: () => void;
  workspace: string;
  workspaceName: string;
  /** The `q` a card's link carries. */
  query: string | null;
  nameOf: (id: string) => string;
  /** A card's name, found or only listed by a source. */
  cardName: (id: string) => string;
}) {
  return (
    <section class={MK_RESULTS} aria-labelledby="mk-count-h">
      <div class={MK_COUNT} aria-live="polite">
        <b id="mk-count-h">{props.count}</b>
        <span class="text-xs text-muted">{props.detail}</span>
        <Show when={props.narrowed}>
          <span class="flex-1" />
          <Button emphasis="low" icon="x" onPress={() => { props.onClear(); }}>{props.clearLabel}</Button>
        </Show>
      </div>
      <UpdatesStrip nameOf={(id) => props.cardName(id)} />
      <div class={PLUG_GRID} id="mk-grid">
        <For each={props.items}>
          {(item) => (
            <Show
              when={item.kind === "remote" ? item.remote : null}
              fallback={
                <MarketplaceCard
                  item={item}
                  workspace={props.workspace}
                  workspaceName={props.workspaceName}
                  query={props.query}
                  nameOf={(id) => props.nameOf(id)}
                />
              }
            >
              {(remote) => (
                <MarketplaceRemoteCard
                  item={item}
                  remote={remote()}
                  workspace={props.workspace}
                  workspaceName={props.workspaceName}
                  query={props.query}
                />
              )}
            </Show>
          )}
        </For>
      </div>
    </section>
  );
}
