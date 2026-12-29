// A conversation's tags (`papote.tag`, or the person's Edit tags…), each a small pill (the tag
// input's, lib/look.ts's TAG_PILL) reading `#tag`, cut with an ellipsis when long: on a line of
// their own under a list row's meta text and under an open conversation's chip (`class` lays them
// out; the tags that do not fit the line are left out, and the line's tooltip names them all). A
// right-click on a tag offers Copy tag and Remove tag; Remove tag sends the list without it to
// `conversation.setTags` (state/conversationTagsToast.ts), disabled with why while a turn runs or a
// card waits, and on a hidden automated run. With `onPick` (Home's list) a click on a tag picks it
// in the list's tag filter rather than select the row; the tag is then a button the keyboard
// reaches too (Tab, then Enter or Space), besides the filter's own picker (ListTools.tsx).

import type { Conversation } from "@bindings/Conversation";
import { For, Show } from "solid-js";
import { clt } from "../../state/conversationListStrings";
import { tagsWhy } from "../../state/conversationTags";
import { removeTagWithToast } from "../../state/conversationTagsToast";
import { contextMenu } from "../lib/contextMenu";
import { TAG_PILL } from "../lib/look";
import { cx } from "../lib/native";
import { copyText } from "../lib/textMenu";
import { tagEntries } from "./dockMenus";

/** A pill: a thin border, one line of the meta text's size, at most 10rem wide and never wider than its line. */
const PILL = cx(TAG_PILL, "box-border max-inline-[min(10rem,100%)] block-[1.25rem] border border-border px-[0.45rem] align-middle font-normal");
const PILL_PICK = "cursor-pointer hover:border-accent hover:text-accent-text";

export function TagList(props: {
  conversation: Pick<Conversation, "id" | "tags" | "state"> & Partial<Pick<Conversation, "automation">>;
  /** The line's layout, in a list row; none: the pills follow the text they are in. */
  class?: string;
  /** A click on a tag calls it with the tag, and is the tag's alone: it neither selects nor opens a row. */
  onPick?: (tag: string) => void;
}) {
  const tags = () => props.conversation.tags;
  const pick = (e: MouseEvent, tag: string) => {
    const onPick = props.onPick;
    if (onPick === undefined) return;
    e.stopPropagation();
    if (e.type === "click") onPick(tag);
  };
  return (
    <Show when={tags().length > 0}>
      <span class={props.class} data-tags="" title={tags().map((tag) => `#${tag}`).join(" ")}>
        <For each={tags()}>
          {(tag) => (
            <>
              {" "}
              <span
                class={cx(PILL, props.onPick !== undefined && PILL_PICK)}
                data-tag={tag}
                title={props.onPick === undefined ? `#${tag}` : clt("tag.pick", { tag: `#${tag}` })}
                onClick={(e) => { pick(e, tag); }}
                onDblClick={(e) => { pick(e, tag); }}
                role={props.onPick === undefined ? undefined : "button"}
                tabIndex={props.onPick === undefined ? undefined : 0}
                onKeyDown={(e) => {
                  const onPick = props.onPick;
                  if (onPick === undefined || (e.key !== "Enter" && e.key !== " ")) return;
                  // The tag's alone: the row around it neither selects nor opens.
                  e.preventDefault();
                  e.stopPropagation();
                  onPick(tag);
                }}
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
                <span class="min-inline-0 truncate">#{tag}</span>
              </span>
            </>
          )}
        </For>
      </span>
    </Show>
  );
}
