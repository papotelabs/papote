// A link a plugin's scheme owns (`file:src/main.rs#16-17`), as a chip (the mockup's `.plink`):
// its owner's `title` and `icon` once resolved; dashed with the missing plugin in its tooltip
// when no added plugin opens it; dashed and marked when the owner says it is gone or refused. The
// cache is filled by useLinkResolution: by whoever draws the text in a batch (LinkedText, a message,
// Markdown), and by the chip itself for the one it draws, so no chip stays pending unasked.
// A `show:` link is the shell's own: drawn at once, never asked (ShowChip, wiki: Show links); so
// is a `conversation:` link (ConversationChip).
//
// What a chip reads: the writer's label first, else its owner's title; until that comes, and when
// the target is missing, what the link names without its scheme (`Plan` for `wiki:Plan`); the link
// as written only when no plugin opens its scheme. Every state is an icon and the words, so nothing
// moves when a link resolves; the whole link is in the tooltip. The looks are chipLook.ts's.

import type { LinkFailure } from "@bindings/LinkFailure";
import type { ResolvedLink } from "@bindings/ResolvedLink";
import type { Emphasis } from "@papote/plugin";
import { Match, Switch, type JSX } from "solid-js";
import { followConversation } from "../../state/conversationFollow";
import { conversationAddress, parseConversationLink, type ConversationLink } from "../../state/conversationLink";
import { cvt } from "../../state/conversationStrings";
import { failedHref, linkCache, noOwnerText, openFailed, openResolved } from "../../state/links";
import { linkRest } from "../../state/linkText";
import { statusLinkRoute } from "../../state/statusLink";
import { currentSearch } from "../../state/router";
import { followShow, showHref } from "../../state/showFollow";
import { parseShow, showLabel, type ShowLink } from "../../state/showLink";
import { sl } from "../../state/showLinkStrings";
import { useLinkResolution, useLinkScope } from "./linkContext";
import { LucideIcon } from "../lib/Icon";
import { cx } from "../lib/native";
import { CHIP_BOX, CHIP_DEAD, CHIP_DEAD_LINK, CHIP_ICON, CHIP_LINK_TEXT, CHIP_LIVE, CHIP_QUIET, CHIP_TEXT, CHIP_TITLE, CHIP_WAITING } from "./chipLook";
import { chipWords, failureReason } from "./chipStrings";

export { LinkScopeContext, useLinkScope, useLinkResolution, type LinkScope } from "./linkContext";

/** The shell's own chips (`show:`, `conversation:`): always live, always among words. */
const OWN_CHIP = cx(CHIP_BOX, CHIP_TEXT, CHIP_LIVE);

/** A click the chip handles itself; a modified one (new window, menu) is the browser's. */
const plainClick = (e: MouseEvent) => e.button === 0 && !e.metaKey && !e.ctrlKey && !e.shiftKey && !e.altKey;

/**
 * What a view's `ui-link` asks of its chip, all opt-in: `low` emphasis, a chip that may shrink to
 * its box (`truncate`), and the whole text (`title`) put before the link in the resolved tooltip.
 * `link`: the chip is a view's link, not a link among words: it reads as a small link, at the
 * size a link has there (`standalone`: a view's own; `inherit`: its text's) and at a link's weight.
 * Without them a chip looks as it does in a message.
 */
export interface ChipLook { emphasis?: Emphasis | undefined; truncate?: boolean | undefined; title?: string | undefined; link?: "inherit" | "standalone" | undefined }

/** A chip's box and text by what asked for it, then its state's classes. */
function chipClass(look: ChipLook | undefined, ...state: (string | false)[]): string {
  return cx(CHIP_BOX, look?.link === undefined ? CHIP_TEXT : CHIP_LINK_TEXT[look.link], ...state);
}

type ChipProps = { link: string; label: string | null; children?: JSX.Element; onFollow?: () => void; look?: ChipLook };

/**
 * `children`, when given (a view's `ui-link`), are drawn instead of the label or the owner's title.
 * `onFollow` hears a resolved chip followed, after the shell opened it (a `ui-markdown`'s `link`).
 * A valid `show:` or `conversation:` link is the shell's own (ShowChip, ConversationChip); any other is its owner's to resolve.
 */
export function LinkChip(props: ChipProps) {
  return (
    <Switch fallback={<OwnedChip link={props.link} label={props.label} onFollow={props.onFollow} look={props.look}>{props.children}</OwnedChip>}>
      <Match when={parseShow(props.link)}>
        {(show) => <ShowChip link={props.link} show={show()} label={props.label} onFollow={props.onFollow}>{props.children}</ShowChip>}
      </Match>
      <Match when={parseConversationLink(props.link)}>
        {(to) => <ConversationChip link={props.link} to={to()} label={props.label} onFollow={props.onFollow}>{props.children}</ConversationChip>}
      </Match>
    </Switch>
  );
}

/**
 * A `conversation:` link (wiki: Automated notes, "Conversation links"): a link to the entry
 * address `/c/<id>[#m_<id>]`, so a modified click and Copy link act as a link's; a plain press
 * opens the conversation in place of the open one (state/conversationFollow.ts). Nothing is
 * fetched to draw it: its words are the writer's label, else "Conversation", and its tooltip the id.
 */
function ConversationChip(props: { link: string; to: ConversationLink; label: string | null; children?: JSX.Element; onFollow?: () => void }) {
  return (
    <a
      class={OWN_CHIP}
      href={conversationAddress(props.to)}
      data-link={props.link}
      data-link-state="conversation"
      title={props.to.id}
      onClick={(e) => {
        if (!plainClick(e)) return;
        e.preventDefault();
        followConversation(props.to);
        props.onFollow?.();
      }}
    >
      <LucideIcon name="message-square" class={CHIP_ICON} />
      <span class={CHIP_TITLE}>{props.children ?? props.label ?? cvt("link.chip")}</span>
    </a>
  );
}

/**
 * A `show:` link (wiki: Show links): a button-styled link to its route, `c` kept, the anchor as
 * fragment, so a modified click and Copy link act as a link's; a plain press opens it and rings
 * the anchor (state/showFollow.ts). Nothing is pending and no owner is asked: it is never dashed.
 */
function ShowChip(props: { link: string; show: ShowLink; label: string | null; children?: JSX.Element; onFollow?: () => void }) {
  return (
    <a
      class={OWN_CHIP}
      href={showHref(props.show, currentSearch())}
      data-link={props.link}
      data-link-state="show"
      title={sl("chip.title", { link: props.link })}
      onClick={(e) => {
        if (!plainClick(e)) return;
        e.preventDefault();
        followShow(props.show);
        props.onFollow?.();
      }}
    >
      <LucideIcon name="map-pin" class={CHIP_ICON} />
      <span class={CHIP_TITLE}>{props.children ?? props.label ?? showLabel(props.show)}</span>
    </a>
  );
}

function OwnedChip(props: ChipProps) {
  const scope = useLinkScope();
  // A chip a view draws (`ui-link`) has no text around it to ask for it; asking twice is free.
  useLinkResolution(() => [props.link]);
  const state = () => {
    const ws = scope.workspace();
    return ws === null ? undefined : linkCache.get(ws, props.link);
  };
  const resolved = () => { const s = state(); return s?.kind === "resolved" ? s.link : null; };
  const failed = () => { const s = state(); return s?.kind === "failed" ? s.failure : null; };

  const hrefOf = (f: LinkFailure) => {
    const ws = scope.workspace();
    return ws === null ? undefined : failedHref(ws, props.link, f, scope.plugins()) ?? undefined;
  };
  const openFailure = (e: MouseEvent, f: LinkFailure) => {
    if (!plainClick(e)) return;
    e.preventDefault();
    const ws = scope.workspace();
    if (ws !== null) openFailed(ws, props.link, f, scope.plugins());
  };

  return (
    <Switch
      fallback={
        // Not asked yet, asking, or outside any workspace: what the link names, with the icon a link has until its owner gives its own.
        <span
          class={chipClass(props.look, CHIP_DEAD, CHIP_WAITING)}
          data-link={props.link}
          data-link-state={scope.workspace() === null ? "no-workspace" : "pending"}
          title={scope.workspace() === null ? chipWords.t("noWorkspace.title", { link: props.link }) : props.link}
        >
          <LucideIcon name="link" class={CHIP_ICON} />
          <span class={CHIP_TITLE}>{props.children ?? props.label ?? linkRest(props.link)}</span>
        </span>
      }
    >
      <Match when={resolved()}>
        {(r) => <Resolved link={props.link} label={props.label} resolved={r()} onFollow={props.onFollow} look={props.look}>{props.children}</Resolved>}
      </Match>
      <Match when={failed()}>
        {(f) => <Failed link={props.link} label={props.label} failure={f()} href={hrefOf(f())} onOpen={(e) => { openFailure(e, f()); }} look={props.look}>{props.children}</Failed>}
      </Match>
    </Switch>
  );
}

/**
 * A chip whose link did not resolve: dashed, with a mark, and what failed said after its words for
 * a screen reader (the words first, so the accessible name starts with what is seen). `no-owner`
 * has the plugin's mark and leads to the plugin's store page; any other, an alert mark and the owner's tab.
 */
function Failed(props: { link: string; label: string | null; failure: LinkFailure; href: string | undefined; onOpen: (e: MouseEvent) => void; children?: JSX.Element; look?: ChipLook }) {
  const noOwner = () => props.failure.error === "no-owner";
  return (
    <a
      href={props.href ?? "#"}
      class={chipClass(props.look, CHIP_DEAD, CHIP_DEAD_LINK)}
      data-link={props.link}
      data-link-state={props.failure.error}
      title={noOwner() ? noOwnerText(props.link, props.failure) : chipWords.t("failed.title", { message: props.failure.message ?? chipWords.t("failed.message"), link: props.link })}
      onClick={(e) => { props.onOpen(e); }}
    >
      <LucideIcon name={noOwner() ? "puzzle" : "circle-alert"} class={CHIP_ICON} />
      <span class={CHIP_TITLE}>{props.children ?? props.label ?? (noOwner() ? props.link : linkRest(props.link))}</span>
      <span class="sr-only">{noOwner() ? chipWords.t("noOwner.said") : chipWords.t("failed.said", { reason: failureReason(props.failure.error, props.failure.message) })}</span>
    </a>
  );
}

/** A resolved chip: an in-app link to the owner's route; the label the writer gave wins over the owner's title. */
function Resolved(props: { link: string; label: string | null; resolved: ResolvedLink; children?: JSX.Element; onFollow?: (() => void); look?: ChipLook }) {
  const title = () => {
    const whole = props.look?.title;
    if (whole !== undefined) return `${whole} · ${props.link}`;
    return props.label === null ? props.link : `${props.resolved.title} · ${props.link}`;
  };
  return (
    <a
      class={chipClass(props.look, props.look?.emphasis === "low" ? CHIP_QUIET : CHIP_LIVE, props.look?.truncate === true && "min-inline-0")}
      href={statusLinkRoute(props.resolved.route) ?? undefined}
      data-link={props.link}
      data-link-state="resolved"
      title={title()}
      onClick={(e) => {
        if (!plainClick(e)) return;
        e.preventDefault();
        openResolved(props.resolved);
        props.onFollow?.();
      }}
    >
      <LucideIcon name={props.resolved.icon ?? "link"} class={CHIP_ICON} />
      <span class={CHIP_TITLE}>{props.children ?? props.label ?? props.resolved.title}</span>
    </a>
  );
}
