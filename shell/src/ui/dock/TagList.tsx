// A conversation's tags (`papote.tag`, or the person's Edit tags…), as `#tag` words after the list
// row's and the header's meta text. No mockup places them yet: they take the meta line's muted tone
// and ellipsize with it. A right-click on a tag offers Copy tag and Remove tag; Remove tag sends the
// list without it to `conversation.setTags` (state/conversationTagsToast.ts), disabled with why
// while a turn runs or a card waits, and on a hidden automated run.

import type { Conversation } from "@bindings/Conversation";
import { For, Show } from "solid-js";
import { tagsWhy } from "../../state/conversationTags";
import { removeTagWithToast } from "../../state/conversationTagsToast";
import { contextMenu } from "../lib/contextMenu";
import { copyText } from "../lib/textMenu";
import { tagEntries } from "./dockMenus";

export function TagList(props: { conversation: Pick<Conversation, "id" | "tags" | "state"> & Partial<Pick<Conversation, "automation">> }) {
  const tags = () => props.conversation.tags;
  return (
    <Show when={tags().length > 0}>
      <span data-tags="">
        {" · "}
        <For each={tags()}>
          {(tag, i) => (
            <>
              <Show when={i() > 0}>{" "}</Show>
              <span
                data-tag={tag}
                ref={(el) => {
                  // Read as the menu opens, so it acts on the conversation's tags and state of now.
                  contextMenu(el, () => {
                    const c = props.conversation;
                    return tagEntries(tag, (t) => { void copyText(t); }, {
                      why: tagsWhy(c),
                      run: () => { void removeTagWithToast(c.id, c.tags, tag); },
                    });
                  });
                }}
              >
                #{tag}
              </span>
            </>
          )}
        </For>
      </span>
    </Show>
  );
}
