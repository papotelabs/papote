// `ui-link`. An in-app route (checked as a status item's link is) is followed in place, and so is
// a page of the view's own workspace written `papote:<route>` (state/workspaceLink.ts); an
// `https://` address opens as a web link (state/external.ts: the Browser tab or the system
// browser). A link of a plugin's scheme (`file:…`) resolves through
// its owner (`shell.link`) as a message's links do, drawn as a link chip with the view's words,
// at a link's size and weight, when the view stands in a workspace; anything else is drawn as
// text, never as a link.

import { Match, Switch, splitProps, type JSX } from "solid-js";
import type { Emphasis, Tone } from "@papote/plugin";
import { externalTitle, onExternalClick } from "../../state/external";
import { followLink } from "../../state/router";
import { statusLinkRoute } from "../../state/statusLink";
import { workspaceLinkRoute } from "../../state/workspaceLink";
import { linkScheme } from "../../state/linkText";
import { safeHttpsUrl } from "../../state/storePage";
import { LinkChip, useLinkScope } from "../links/LinkChip";
import { lib } from "./libStrings";
import { LINK_SOFT_LINE, LINK_UNDERLINE } from "./linkLook";
import { classes, cx, toneAttr, type Native } from "./native";

/** linkLook.ts's words look: the soft underline, or none as a row's title (ROW_LINKS). */
const LINK = cx("ui-link ui-text-link", LINK_UNDERLINE);
/** `danger` is the only tone a link takes on, underlined in its colour; the rest are in the text's own, over the soft line. */
const LINK_TONE: Record<Tone, string> = {
  neutral: cx("text-[inherit]", LINK_SOFT_LINE),
  primary: cx("text-[inherit]", LINK_SOFT_LINE),
  success: cx("text-[inherit]", LINK_SOFT_LINE),
  warning: cx("text-[inherit]", LINK_SOFT_LINE),
  danger: "text-bad-text decoration-current",
};
/**
 * `emphasis` `low`: muted and not underlined at rest; the text's own colour and the underline come
 * back on hover and on keyboard focus (the ring is base.css's, as every link's). A `danger` link
 * keeps its colour.
 */
const QUIET = "ui-link underline-offset-2 no-underline hover:underline focus-visible:underline";
const QUIET_TONE: Record<Tone, string> = {
  neutral: "text-muted hover:text-text focus-visible:text-text",
  primary: "text-muted hover:text-text focus-visible:text-text",
  success: "text-muted hover:text-text focus-visible:text-text",
  warning: "text-muted hover:text-text focus-visible:text-text",
  danger: "text-bad-text",
};
/** `truncate`: one line, cut with an ellipsis where its box ends; the text stays whole in the DOM. */
const TRUNCATE = "inline-block max-inline-full min-inline-0 truncate align-bottom";
const UNRESOLVED = "ui-link text-muted underline decoration-dotted cursor-not-allowed";

/** A followed link's classes: its look by emphasis and tone, and the ellipsis when asked. */
export function linkLook(tone: Tone | undefined, emphasis: Emphasis | undefined, truncate: boolean | undefined): string {
  const t = toneAttr(tone);
  return cx(emphasis === "low" ? cx(QUIET, QUIET_TONE[t]) : cx(LINK, LINK_TONE[t]), truncate === true ? TRUNCATE : "");
}
/**
 * A view's link (`standalone`): the size of the `ui-text` or `ui-heading` it stands in, and the
 * body text's (a `ui-text`'s) outside one, in a row or a stack, rather than the page's root size.
 */
export const LINK_STANDALONE = "text-sm in-[.ui-text]:text-[length:inherit] in-[.ui-heading]:text-[length:inherit]";

export interface LinkProps extends Omit<Native<HTMLElement>, "ref"> {
  href: string;
  tone?: Tone;
  /** `low`: a quiet link, muted with no underline until hovered or focused (QUIET). `high` is the default look. */
  emphasis?: Emphasis;
  /** One line with an ellipsis; give the whole text as `title` so a cut one can be read on hover. */
  truncate?: boolean;
  /** A link a plugin's view placed: sized as LINK_STANDALONE says. The shell's own links take their text's size. */
  standalone?: boolean;
  children?: JSX.Element;
}

export function Link(props: LinkProps) {
  const [own, rest] = splitProps(props, ["href", "tone", "emphasis", "truncate", "standalone", "children", "class", "title"]);
  const look = () => linkLook(own.tone, own.emphasis, own.truncate);
  /** The shell's own links take their text's size; a view's, LINK_STANDALONE. */
  const sized = (look: string) => cx(look, own.standalone === true ? LINK_STANDALONE : "text-[length:inherit]");
  const scope = useLinkScope();
  const route = () => statusLinkRoute(own.href) ?? workspaceLinkRoute(own.href, scope.workspace());
  const external = () => safeHttpsUrl(own.href);
  const owned = () => scope.workspace() !== null && route() === null && external() === null && linkScheme(own.href) !== null;
  /** A cut link's whole text stays readable on hover, before why it cannot be followed. */
  const unresolvedTitle = () => (own.truncate === true && own.title !== undefined ? `${own.title} · ${lib("link.unresolved")}` : lib("link.unresolved"));
  return (
    <Switch
      fallback={
        <span {...rest} class={classes(sized(cx(UNRESOLVED, own.truncate === true && TRUNCATE)), own.class)} data-link-state="unresolved" title={unresolvedTitle()}>
          {own.children}
        </span>
      }
    >
      <Match when={route()}>
        {(r) => (
          <a {...rest} title={own.title} class={classes(sized(look()), own.class)} href={r()} data-tone={toneAttr(own.tone)} onClick={(e) => { followLink(e, r()); }}>
            {own.children}
          </a>
        )}
      </Match>
      <Match when={owned()}>
        {/* A link still: its size and weight here, not a chip's among words (chipLook.ts's CHIP_LINK_TEXT). */}
        <LinkChip link={own.href} label={null} look={{ emphasis: own.emphasis, truncate: own.truncate, title: own.title, link: own.standalone === true ? "standalone" : "inherit" }}>{own.children}</LinkChip>
      </Match>
      <Match when={external()}>
        {(u) => (
          <a
            {...rest}
            class={classes(sized(look()), own.class)}
            href={u()}
            title={externalTitle(u(), own.title)}
            target="_blank"
            rel="noopener noreferrer"
            data-tone={toneAttr(own.tone)}
            onClick={(e) => { onExternalClick(e, u()); }}
            onAuxClick={(e) => { onExternalClick(e, u()); }}
          >
            {own.children}
            <span class="sr-only">{" "}{lib("link.outside")}</span>
          </a>
        )}
      </Match>
    </Switch>
  );
}
