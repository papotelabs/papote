// A notice Papote wrote when a conversation this one started changed state (papoteNotice.ts), drawn
// where a sent message is (IncomingBubble.tsx) but neutral, with Papote's mark: a header ("Papote ·
// «title» · what happened", the title a link that opens that conversation), then the body quoted
// from that conversation, as Markdown. That Papote wrote it, not the person, is said on the mark's
// tooltip and to screen readers; the marker line is never shown. The body keeps
// `data-message-text`, so the message menu's Copy text reads it. A queued one (QueuedMessages.tsx)
// draws the same content.

import { Logo } from "../brand/Logo";
import { SourceLink } from "./IncomingBubble";
import { MessageMarkdown } from "./MessageMarkdown";
import type { NoticeEvent, PapoteNotice } from "./papoteNotice";
import * as L from "./look";

export const NOTICE_NOTE = "Written by Papote, not by you";

/** What happened, in the header's words. */
export const NOTICE_EVENT: Record<NoticeEvent, string> = {
  "turn-ended": "turn ended",
  stopped: "stopped",
  "needs-answer": "needs your answer",
  closed: "closed",
};

/** The header and body of `notice`, inside its bubble or a queued one. */
export function NoticeContent(props: { notice: PapoteNotice }) {
  return (
    <>
      <p class={L.MSG_NOTICE_HEAD} data-notice-event={props.notice.event}>
        <span title={NOTICE_NOTE} class="inline-flex flex-none" data-notice-note="">
          <Logo size={14} />
          <span class="sr-only">{NOTICE_NOTE}. </span>
        </span>
        <span class="flex-none">Papote ·</span>
        <span class="min-inline-0 truncate">
          «<SourceLink to={props.notice.conversationId} title={props.notice.title} class={L.MSG_NOTICE_LINK} hook="notice" />»
        </span>
        <span class="flex-none">· {NOTICE_EVENT[props.notice.event]}</span>
      </p>
      <MessageMarkdown text={props.notice.body} />
    </>
  );
}

/** The bubble of `notice`; `id` is the message's anchor and `ref` receives the bubble (its right-click menu is declared there). */
export function NoticeBubble(props: { notice: PapoteNotice; id: string; ref: (el: HTMLElement) => void }) {
  return (
    <div ref={props.ref} class={L.MSG_NOTICE} id={props.id} tabindex="-1" data-message={props.id} data-role="notice">
      <NoticeContent notice={props.notice} />
    </div>
  );
}
