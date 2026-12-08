// The sign-in a conversation offers for an MCP link (mockup mcp-links/notice.html, card.html): the
// settled `link-mcp` card of a link saved with OAuth, and a `notification` the core raised about a
// link (`data.mcpLink`). Both read the link from the topic `mcpLinks` and offer what its status
// needs: **Sign in** (the flow of Settings, McpSignIn.tsx, with its waiting line and Cancel),
// **Set token…** or **Review** (links to the link's page). A link not in the topic offers nothing.

import type { McpLinkView } from "@bindings/McpLinkView";
import type { McpLinksSnapshot } from "@bindings/McpLinksSnapshot";
import { Match, Show, Switch, type Accessor, type JSX } from "solid-js";
import { useTopic } from "../../state/client";
import { noticeActionOf } from "../../state/mcpSignIn";
import { followLink, mcpHref } from "../../state/router";
import { escapeHidden } from "../../state/escapeHidden";
import { Button, ButtonLink } from "../lib";
import { MCP_EDIT_ANCHOR } from "../settings/mcp/McpEdit";
import { SignInError, SignInWaiting, signIns, startSignIn } from "../settings/mcp/McpSignIn";
import { lmc } from "./linkMcpWords";

/** The link `id` as the topic has it, while `id` is set; undefined before it loads or when gone. */
function useLinkView(id: Accessor<string | null>): Accessor<McpLinkView | undefined> {
  const topic = useTopic<McpLinksSnapshot>(() => (id() === null ? null : "mcpLinks"));
  return () => {
    const link = id();
    return link === null ? undefined : topic().data?.links.find((l) => l.id === link);
  };
}

function SignInButton(props: { link: McpLinkView; workspaceName: string }) {
  const running = () => signIns.running(props.link.id);
  return (
    <Button
      size="small"
      tone="primary"
      disabled={running()}
      aria-busy={running()}
      data-action="mcp-sign-in"
      onPress={() => { startSignIn(props.link, props.workspaceName); }}
    >
      {lmc("signIn")}
    </Button>
  );
}

/** The waiting line and a failure in words, under the line that offered Sign in. */
function SignInFollow(props: { link: McpLinkView }) {
  return (
    <>
      <SignInWaiting link={props.link} text={lmc("signInWaiting", { name: escapeHidden(props.link.name) })} />
      <SignInError link={props.link.id} />
    </>
  );
}

/**
 * A linked card's line: `children` gets the Sign in button when the link signs in with OAuth and
 * needs it (null otherwise), and the waiting line follows.
 */
export function LinkedOauth(props: { link: string; workspaceName: string; children: (signIn: JSX.Element | null) => JSX.Element }) {
  const view = useLinkView(() => props.link);
  const needs = () => { const v = view(); return v !== undefined && noticeActionOf(v) === "signIn" ? v : null; };
  return (
    <div class="flex flex-col gap-1">
      <Show when={needs()} fallback={props.children(null)}>
        {(v) => (
          <>
            {props.children(<SignInButton link={v()} workspaceName={props.workspaceName} />)}
            <SignInFollow link={v()} />
          </>
        )}
      </Show>
    </div>
  );
}

/** The button of a notice about a link, by its status; nothing when it needs nothing. */
export function McpNoticeAction(props: { link: string; workspace: string | null; workspaceName: string }) {
  const view = useLinkView(() => props.link);
  const action = () => noticeActionOf(view());
  const pageHref = () => mcpHref({ page: "link", link: props.link }, props.workspace);
  const editHref = () => `${pageHref()}#${MCP_EDIT_ANCHOR}`;
  return (
    <Switch>
      <Match when={action() === "signIn" ? view() : undefined}>
        {(v) => <SignInButton link={v()} workspaceName={props.workspaceName} />}
      </Match>
      <Match when={action() === "setToken"}>
        <ButtonLink size="small" tone="primary" href={editHref()} data-action="mcp-set-token" onPress={(e) => { followLink(e, editHref()); }}>{lmc("notice.setToken")}</ButtonLink>
      </Match>
      <Match when={action() === "review"}>
        <ButtonLink size="small" href={pageHref()} data-action="mcp-review" onPress={(e) => { followLink(e, pageHref()); }}>{lmc("notice.review")}</ButtonLink>
      </Match>
    </Switch>
  );
}

/** The notice's waiting line and failure, below its line. */
export function McpNoticeFollow(props: { link: string }) {
  const view = useLinkView(() => props.link);
  return <Show when={view()}>{(v) => <SignInFollow link={v()} />}</Show>;
}
