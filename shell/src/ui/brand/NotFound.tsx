// What an address that names nothing shows, in the place of what it named: an unknown workspace,
// page, tab or conversation (and, for whoever needs it next, a Settings page). One drawing for all
// of them (wiki: UI guidelines › Patterns, "a situation has one drawing"): the empty state, centred
// in its place, in neutral colours, said as a status rather than an alert (nothing failed), with
// one way back. A read that failed is not this: it stays a danger notice, with the reason.

import { Show } from "solid-js";
import { codes } from "../../api/rpc";
import type { EmptyArea } from "../../state/emptyFigure";
import { followLink } from "../../state/router";
import { Button, ButtonLink } from "../lib";
import { Icon } from "../lib/Icon";
import { EmptyState } from "./EmptyState";

export interface NotFoundProps {
  /** What is not there ("There is no workspace “nope”"). */
  title: string;
  /** Why that may be, in one line. */
  line?: string;
  /** The way back, in words ("Go to Home"). */
  action: string;
  /** Where the way back leads, followed in place; without it, `onAction` runs on a press. */
  href?: string;
  onAction?: () => void;
  /** Where it stands: a page if left out. */
  area?: EmptyArea;
  /** The title's heading level; 1 if left out (a page's only heading). */
  level?: 1 | 2 | 3;
  /** What is not found (`workspace`, `tab`…), for a stable hook: `data-empty="not-found-<name>"`. */
  name: string;
}

/**
 * Whether a topic's failure says its address names nothing: there is no such thing
 * (`codes.notFound`), or the name could never be one (`codes.invalidParams`: `/c/abc`, a slug
 * with a capital). Told by the code, never by the server's words.
 */
export function namesNothing(code: number | null | undefined): boolean {
  return code === codes.notFound || code === codes.invalidParams;
}

export function NotFound(props: NotFoundProps) {
  const back = () => (
    <Show
      when={props.href}
      fallback={<Button tone="primary" size="large" data-action="not-found-back" onPress={() => { props.onAction?.(); }}>{props.action}</Button>}
    >
      {(href) => (
        <ButtonLink tone="primary" size="large" href={href()} data-action="not-found-back" onPress={(e) => { followLink(e, href()); }}>
          {props.action}
        </ButtonLink>
      )}
    </Show>
  );
  return (
    <EmptyState
      icon={<Icon name="circle-help" />}
      area={props.area ?? "page"}
      level={props.level ?? 1}
      title={props.title}
      role="status"
      actions={back()}
      name={`not-found-${props.name}`}
    >
      {props.line}
    </EmptyState>
  );
}
