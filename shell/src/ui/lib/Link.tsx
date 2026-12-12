// `ui-link`. An in-app route (checked as a status item's link is) is followed in place, and so is
// a page of the view's own workspace written `papote:<route>` (state/workspaceLink.ts); an
// `https://` address opens outside Papote. A link of a plugin's scheme (`file:…`) resolves through
// its owner (`shell.link`) as a message's links do, drawn as a link chip with the view's words,
// when the view stands in a workspace; anything else is drawn as text, never as a link.

import { Match, Switch, splitProps, type JSX } from "solid-js";
import type { Tone } from "@papote/plugin";
import { externalTitle, onExternalClick } from "../../state/external";
import { followLink } from "../../state/router";
import { statusLinkRoute } from "../../state/statusLink";
import { workspaceLinkRoute } from "../../state/workspaceLink";
import { linkScheme } from "../../state/linkText";
import { safeHttpsUrl } from "../../state/storePage";
import { LinkChip, useLinkScope } from "../links/LinkChip";
import { lib } from "./libStrings";
import { classes, cx, toneAttr, type Native } from "./native";

const LINK = "ui-link underline underline-offset-2";
/** `danger` is the only tone a link takes on; the rest are the accent's. */
const LINK_TONE: Record<Tone, string> = {
  neutral: "text-accent-text",
  primary: "text-accent-text",
  success: "text-accent-text",
  warning: "text-accent-text",
  danger: "text-bad-text",
};
const UNRESOLVED = "ui-link text-muted underline decoration-dotted cursor-not-allowed";
/**
 * A view's link (`standalone`): the size of the `ui-text` or `ui-heading` it stands in, and the
 * body text's (a `ui-text`'s) outside one, in a row or a stack, rather than the page's root size.
 */
export const LINK_STANDALONE = "text-sm in-[.ui-text]:text-[length:inherit] in-[.ui-heading]:text-[length:inherit]";

export interface LinkProps extends Omit<Native<HTMLElement>, "ref"> {
  href: string;
  tone?: Tone;
  /** A link a plugin's view placed: sized as LINK_STANDALONE says. The shell's own links take their text's size. */
  standalone?: boolean;
  children?: JSX.Element;
}

export function Link(props: LinkProps) {
  const [own, rest] = splitProps(props, ["href", "tone", "standalone", "children", "class", "title"]);
  /** The shell's own links take their text's size; a view's, LINK_STANDALONE. */
  const sized = (look: string) => cx(look, own.standalone === true ? LINK_STANDALONE : "text-[length:inherit]");
  const scope = useLinkScope();
  const route = () => statusLinkRoute(own.href) ?? workspaceLinkRoute(own.href, scope.workspace());
  const external = () => safeHttpsUrl(own.href);
  const owned = () => scope.workspace() !== null && route() === null && external() === null && linkScheme(own.href) !== null;
  return (
    <Switch
      fallback={
        <span {...rest} class={classes(sized(UNRESOLVED), own.class)} data-link-state="unresolved" title={lib("link.unresolved")}>
          {own.children}
        </span>
      }
    >
      <Match when={route()}>
        {(r) => (
          <a {...rest} title={own.title} class={classes(sized(cx(LINK, LINK_TONE[toneAttr(own.tone)])), own.class)} href={r()} data-tone={toneAttr(own.tone)} onClick={(e) => { followLink(e, r()); }}>
            {own.children}
          </a>
        )}
      </Match>
      <Match when={owned()}>
        <LinkChip link={own.href} label={null}>{own.children}</LinkChip>
      </Match>
      <Match when={external()}>
        {(u) => (
          <a
            {...rest}
            class={classes(sized(cx(LINK, LINK_TONE[toneAttr(own.tone)])), own.class)}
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
