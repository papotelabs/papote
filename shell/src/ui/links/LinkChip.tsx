// A link a plugin's scheme owns (`file:src/main.rs#16-17`), as a chip (the mockup's `.plink`):
// its owner's `title` and `icon` once resolved; greyed with the missing plugin in its tooltip
// when no added plugin opens it; marked when the owner says it is gone or refused. The cache
// is filled by useLinkResolution: by whoever draws the text in a batch (LinkedText, a message,
// Markdown), and by the chip itself for the one it draws, so no chip stays pending unasked.
// A `show:` link is the shell's own: drawn at once, never asked (ShowChip, wiki: Show links); so
// is a `conversation:` link (ConversationChip).

import type { LinkFailure } from "@bindings/LinkFailure";
import type { ResolvedLink } from "@bindings/ResolvedLink";
import type { Emphasis } from "@papote/plugin";
import { Match, Show, Switch, type JSX } from "solid-js";
import { followConversation } from "../../state/conversationFollow";
import { conversationAddress, parseConversationLink, type ConversationLink } from "../../state/conversationLink";
import { cvt } from "../../state/conversationStrings";
import { failedHref, linkCache, noOwnerText, openFailed, openResolved } from "../../state/links";
import { linkScheme } from "../../state/linkText";
import { statusLinkRoute } from "../../state/statusLink";
import { currentSearch } from "../../state/router";
import { followShow, showHref } from "../../state/showFollow";
import { parseShow, showLabel, type ShowLink } from "../../state/showLink";
import { sl } from "../../state/showLinkStrings";
import { useLinkResolution, useLinkScope } from "./linkContext";
import { Icon } from "../lib/Icon";
import { cx } from "../lib/native";

export { LinkScopeContext, useLinkScope, useLinkResolution, type LinkScope } from "./linkContext";

const CHIP =
  "link-chip inline-flex max-inline-full items-center gap-1 rounded-[4px] border px-[0.4rem] align-baseline no-underline text-[0.92em] font-medium leading-normal whitespace-nowrap " +
  "focus-visible:outline-2 focus-visible:outline-offset-1 focus-visible:outline-accent";
const LIVE = "cursor-pointer border-accent-line bg-accent-soft text-accent-text hover:border-accent";
const DEAD = "cursor-pointer border-dashed border-border-strong bg-surface-2 text-muted hover:border-accent";
const KIND = "font-mono text-xs leading-none font-semibold uppercase text-muted";
const CHIP_ICON = "inline-[0.95em] block-[0.95em]";
const TITLE = "min-inline-0 truncate";

/** A click the chip handles itself; a modified one (new window, menu) is the browser's. */
const plainClick = (e: MouseEvent) => e.button === 0 && !e.metaKey && !e.ctrlKey && !e.shiftKey && !e.altKey;

/** What the person reads while resolving, and for a link that did not: its own label, else the link. */
const shown = (link: string, label: string | null) => label ?? link;

/** A quiet resolved chip (a `ui-link`'s `emphasis: "low"`): muted, no fill or border until hovered. */
const QUIET_LIVE = "cursor-pointer border-transparent bg-transparent text-muted hover:text-text hover:border-accent-line focus-visible:text-text";

/**
 * What a view's `ui-link` asks of its chip, all opt-in: `low` emphasis, a chip that may shrink to
 * its box (`truncate`), and the whole text (`title`) put before the link in the resolved tooltip.
 * Without them a chip looks as it always did.
 */
export interface ChipLook { emphasis?: Emphasis | undefined; truncate?: boolean | undefined; title?: string | undefined }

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
      class={cx(CHIP, LIVE)}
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
      <Icon name="message-square" class={CHIP_ICON} />
      <span class={TITLE}>{props.children ?? props.label ?? cvt("link.chip")}</span>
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
      class={cx(CHIP, LIVE)}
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
      <Icon name="map-pin" class={CHIP_ICON} />
      <span class={TITLE}>{props.children ?? props.label ?? showLabel(props.show)}</span>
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
  const scheme = () => linkScheme(props.link) ?? "link";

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
        // Not asked yet, asking, or outside any workspace: the label, waiting.
        <span class={cx(CHIP, DEAD, "cursor-default")} data-link={props.link} data-link-state={scope.workspace() === null ? "no-workspace" : "pending"} title={scope.workspace() === null ? `Opens in a workspace. ${props.link}` : props.link}>
          <span class={KIND} aria-hidden="true">{scheme()}</span>
          <span class={TITLE}>{props.children ?? shown(props.link, props.label)}</span>
        </span>
      }
    >
      <Match when={resolved()}>
        {(r) => <Resolved link={props.link} label={props.label} resolved={r()} onFollow={props.onFollow} look={props.look}>{props.children}</Resolved>}
      </Match>
      <Match when={failed()}>
        {(f) => (
          <a
            href={hrefOf(f()) ?? "#"}
            class={cx(CHIP, DEAD)}
            data-link={props.link}
            data-link-state={f().error}
            title={f().error === "no-owner" ? noOwnerText(props.link, f()) : `${f().message ?? "This link cannot be opened."} ${props.link}`}
            onClick={(e) => { openFailure(e, f()); }}
          >
            <span class={KIND} aria-hidden="true">{scheme()}</span>
            <span class={TITLE}>{props.children ?? shown(props.link, props.label)}</span>
            <Show when={f().error === "no-owner"}><span class="sr-only"> (no plugin here opens it)</span></Show>
            <Show when={f().error !== "no-owner"}><span class="sr-only"> (cannot be opened: {f().message ?? f().error})</span></Show>
          </a>
        )}
      </Match>
    </Switch>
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
      class={cx(CHIP, props.look?.emphasis === "low" ? QUIET_LIVE : LIVE, props.look?.truncate === true && "min-inline-0")}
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
      <Icon name={props.resolved.icon ?? "link"} class={CHIP_ICON} />
      <span class={TITLE}>{props.children ?? props.label ?? props.resolved.title}</span>
    </a>
  );
}
