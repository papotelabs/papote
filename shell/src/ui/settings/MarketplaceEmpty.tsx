// Settings › Marketplace with no card to show: nothing added to the workspace (its Plugins page),
// no plugin found anywhere, or a search and filters that match none, with what was searched and
// the way to Advanced › Sources.

import { Show } from "solid-js";
import { mx } from "../../state/marketStrings";
import { followLink } from "../../state/router";
import { EmptyFigure } from "../brand/EmptyFigure";
import { Button, ButtonLink } from "../lib";
import { MK_EMPTY, MK_EMPTY_ACTS, MK_INLINE_LINK } from "./marketLook";

/** The workspace's Plugins page, nothing added yet: the way to the whole marketplace. */
export function AddedEmpty(props: { workspaceName: string; browseHref: string }) {
  return (
    <section class={MK_EMPTY} aria-labelledby="mk-none-h" data-empty="workspace-plugins">
      <EmptyFigure name="fish" area="page" size="stacked" ground="surface" />
      <h2 id="mk-none-h">{mx("empty.added.title", { workspace: props.workspaceName })}</h2>
      <p class="text-sm text-muted">{mx("empty.added.body")}</p>
      <div class={MK_EMPTY_ACTS}>
        <ButtonLink tone="primary" size="large" href={props.browseHref} data-action="browse-marketplace-empty" onPress={(e) => { followLink(e, props.browseHref); }}>
          {mx("empty.added.browse")}
        </ButtonLink>
      </div>
    </section>
  );
}

/** No plugin found in the folders, and no source lists one. */
export function CatalogueEmpty() {
  return (
    <section class={MK_EMPTY} aria-labelledby="mk-none-h" data-empty="catalogue">
      <h2 id="mk-none-h">{mx("empty.noneTitle")}</h2>
      <p class="text-sm text-muted">{mx("empty.none")}</p>
    </section>
  );
}

/** A search or filters that match no card; `query` is the search, trimmed, or empty; `clearLabel` Clear's words for what narrows. */
export function SearchEmpty(props: { query: string; searched: string; skipped: string; onOpenSources: () => void; clearLabel: string; onClear: () => void }) {
  return (
    <section class={MK_EMPTY} aria-labelledby="mk-empty-h" data-empty="search" aria-live="polite">
      <EmptyFigure name="fish" area="page" size="stacked" ground="surface" />
      <h2 id="mk-empty-h">
        <Show when={props.query !== ""} fallback={mx("empty.filtersTitle")}>
          {mx("empty.searchTitle", { query: props.query })}
        </Show>
      </h2>
      <p class="text-sm text-muted">
        {props.searched} {props.skipped}{" "}
        {/* Drawn as a link in the sentence, so no button padding stands before its full stop. */}
        <Button emphasis="low" class={MK_INLINE_LINK} aria-controls="advanced" data-action="open-sources" onPress={() => { props.onOpenSources(); }}>
          {mx("empty.sourcesLink")}
        </Button>
        .
      </p>
      <div class={MK_EMPTY_ACTS}>
        <Button size="large" emphasis="low" icon="x" onPress={() => { props.onClear(); }}>{props.clearLabel}</Button>
      </div>
    </section>
  );
}
