// A conversation's tags (`papote.tag`), as `#tag` words after the list row's and the header's meta
// text. No mockup places them yet: they take the meta line's muted tone and ellipsize with it.
// A right-click on a tag offers Copy tag; Remove tag waits for a method that removes one (only the
// agent's `papote.tag` sets them).

import { For, Show } from "solid-js";
import { contextMenu } from "../lib/contextMenu";
import { copyText } from "../lib/textMenu";
import { tagEntries } from "./dockMenus";

export function TagList(props: { tags: readonly string[] }) {
  return (
    <Show when={props.tags.length > 0}>
      <span data-tags="">
        {" · "}
        <For each={props.tags}>
          {(tag, i) => (
            <>
              <Show when={i() > 0}>{" "}</Show>
              <span data-tag={tag} ref={(el) => { contextMenu(el, () => tagEntries(tag, (t) => { void copyText(t); })); }}>#{tag}</span>
            </>
          )}
        </For>
      </span>
    </Show>
  );
}
