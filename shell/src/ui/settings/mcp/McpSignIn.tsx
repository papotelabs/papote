// The OAuth sign-in as every surface draws it (mockups mcp-links/detail.html `#signing-in`,
// notice.html `#n-wait`): the one flow (state/mcpSignIn.ts) with its words, the line that waits for
// the browser with Cancel, and a failure in words. Settings' row and page, the `link-mcp` card and
// a conversation's notice all read the same per-link state, so a sign-in started in one shows in
// the others. The topic `mcpLinks` is held only while a sign-in runs, to see it end.

import type { McpLinkView } from "@bindings/McpLinkView";
import type { McpLinksSnapshot } from "@bindings/McpLinksSnapshot";
import { Show, createEffect, createRoot } from "solid-js";
import { InvestigateError } from "../../InvestigateButton";
import { messageOf, useTopic } from "../../../state/client";
import { openInSystemBrowser } from "../../../state/external";
import { cancelSignIn, signInLink } from "../../../state/mcpLinks";
import { createSignInFlow } from "../../../state/mcpSignIn";
import { secretsRefusalOf } from "../../../state/secretRules";
import { askUnlock } from "../../../state/unlockPrompt";
import { Button, Glyph, Spinner } from "../../lib";
import { RichText } from "../WithPart";
import { SIGN_IN_WAIT } from "./look";
import { mcx } from "./mcpStrings";

export const signIns = createSignInFlow({
  signIn: signInLink,
  cancel: cancelSignIn,
  // An OAuth sign-in page: the system browser always, never the Browser tab, whose profile agents share.
  open: openInSystemBrowser,
  locked: (error, workspace) => {
    if (secretsRefusalOf(error) !== "locked") return false;
    askUnlock({ workspace });
    return true;
  },
  messageOf,
  words: {
    notOauth: mcx("signIn.notOauth"),
    notFound: mcx("refusal.notFound"),
    refused: mcx("signIn.refused"),
    openFailed: mcx("signIn.openFailed"),
    failed: (message) => mcx("signIn.failed", { message }),
  },
});

// For the app's life: the topic is held while a sign-in runs, and each change may end one.
createRoot(() => {
  const topic = useTopic<McpLinksSnapshot>(() => (signIns.anyRunning() ? "mcpLinks" : null));
  createEffect(() => {
    const links = topic().data?.links;
    if (links !== undefined) signIns.observe(links);
  });
});

/** Starts the sign-in of `link`; `workspace` names where the unlock prompt is asked from. */
export function startSignIn(link: McpLinkView, workspace: string): void {
  void signIns.start(link, workspace);
}

/**
 * The line while a sign-in runs, with Cancel; `text` holds `{lead}`, the bold "Waiting…" (its other
 * values filled by the caller). Nothing is drawn when none runs.
 */
export function SignInWaiting(props: { link: McpLinkView; text: string; class?: string }) {
  const phase = () => signIns.entry(props.link.id).phase;
  return (
    <Show when={phase() !== "idle"}>
      <output class={`${SIGN_IN_WAIT} ${props.class ?? ""}`} data-mcp-sign-in={phase()}>
        <Spinner />
        <span class="min-inline-0 flex-1">
          <Show when={phase() === "waiting"} fallback={<b>{mcx("signIn.starting")}</b>}>
            <RichText text={props.text} parts={{ lead: () => <b>{mcx("signIn.waiting")}</b> }} />
          </Show>
        </span>
        <Button
          size="small"
          aria-label={mcx("signIn.cancelLabel", { name: props.link.name })}
          data-action="mcp-sign-in-cancel"
          onPress={() => { void signIns.cancel(props.link.id); }}
        >
          {mcx("signIn.cancel")}
        </Button>
      </output>
    </Show>
  );
}

/** Why the last sign-in of `link` could not start or open; nothing when none failed. */
export function SignInError(props: { link: string; class?: string }) {
  return (
    <Show when={signIns.entry(props.link).error}>
      {(m) => <><p class={`m-0 text-xs text-bad-text ${props.class ?? ""}`} role="alert" data-sign-in-error=""><Glyph name="circle-alert" /> {m()}</p><InvestigateError class={`inline-flex flex-wrap items-center gap-2 ${props.class ?? ""}`} surface="settings" area="MCP servers: sign in" message={m()} details={{ Link: props.link }} /></>}
    </Show>
  );
}
