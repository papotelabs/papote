// A message another conversation's agent sent with `papote.send_message` (incomingMessage.ts), drawn
// in a warning-tinted bubble on the person's side: a header (bot icon, "Agent <name> · from «title»",
// the title a link that opens that conversation), then the body only, as Markdown (an agent wrote it). That the person did not write
// it is said on the icon's tooltip and to screen readers. The body keeps `data-message-text`, so the
// message menu's Copy text reads it. A queued one (QueuedMessages.tsx) draws the same content.

import { followConversation } from "../../state/conversationFollow";
import { conversationAddress, type ConversationLink } from "../../state/conversationLink";
import { Icon } from "../lib/Icon";
import type { IncomingMessage } from "./incomingMessage";
import { MessageMarkdown } from "./MessageMarkdown";
import * as L from "./look";

const NOTE = "Sent by an agent; you did not write it";

/** The title of conversation `to` as a link that opens it on a plain click; `hook` names its test attribute. */
export function SourceLink(props: { to: string; title: string; class: string; hook: "incoming" | "notice" }) {
  const link = (): ConversationLink => ({ id: props.to, message: null });
  return (
    <a
      class={props.class}
      href={conversationAddress(link())}
      data-incoming-source={props.hook === "incoming" ? props.to : undefined}
      data-notice-source={props.hook === "notice" ? props.to : undefined}
      onClick={(e) => {
        if (e.button !== 0 || e.metaKey || e.ctrlKey || e.shiftKey || e.altKey) return;
        e.preventDefault();
        followConversation(link());
      }}
    >{props.title}</a>
  );
}

/** The header and body of `message`, inside its bubble or a queued one. */
export function IncomingContent(props: { message: IncomingMessage }) {
  return (
    <>
      <p class={L.MSG_INCOMING_HEAD}>
        <span title={NOTE} class="inline-flex flex-none" data-incoming-note="">
          <Icon name="bot" class="inline-[1em] block-[1em]" />
          <span class="sr-only">{NOTE}. </span>
        </span>
        <span class="min-inline-0 truncate">
          Agent {props.message.agent} · from «
          <SourceLink to={props.message.conversationId} title={props.message.title} class={L.MSG_INCOMING_LINK} hook="incoming" />
          »
        </span>
      </p>
      <MessageMarkdown text={props.message.body} />
    </>
  );
}

/** The bubble of `message`; `id` is the message's anchor and `ref` receives the bubble (its right-click menu is declared there). */
export function IncomingBubble(props: { message: IncomingMessage; id: string; ref: (el: HTMLElement) => void }) {
  return (
    <div ref={props.ref} class={L.MSG_INCOMING} id={props.id} tabindex="-1" data-message={props.id} data-role="incoming">
      <IncomingContent message={props.message} />
    </div>
  );
}
