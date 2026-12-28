// The face of a permission card (`papote.request_permission`'s gate card, a plugin's account
// request: a `confirmation` card with `grant`): the item in Papote's words with the raw item in
// mono beside it, its size as a badge, and the asker's reason quoted as their own words. The card's
// note (cardOutcomes.ts confirmNote) names the plugin as who gets it. A large item makes the card
// careful, and its Deny as easy to reach as Allow (GrantDecline): one press declines, a reason
// stays optional behind "Add a reason".

import type { ConfirmGrant } from "@bindings/ConfirmGrant";
import type { Size } from "@bindings/Size";
import type { Tone } from "@papote/plugin";
import { For, Show } from "solid-js";
import { cvt, type ConversationStringKey } from "../../state/conversationStrings";
import { Badge, Button } from "../lib";
import { GRANT_FACTS, GRANT_ITEM, GRANT_REASON, GRANT_SAYS, LINE_MUTED } from "./look";

/** Each size's badge tone and word; a size this shell does not know (a newer core) is drawn neutral, as written. */
const SIZE: Record<Size, { tone: Tone; word: ConversationStringKey }> = {
  small: { tone: "neutral", word: "card.grantSize.small" },
  medium: { tone: "warning", word: "card.grantSize.medium" },
  large: { tone: "danger", word: "card.grantSize.large" },
};

/** The size's badge tone and word. */
export function sizeLook(size: unknown): { tone: Tone; word: string } {
  if (typeof size === "string" && Object.hasOwn(SIZE, size)) {
    const look = SIZE[size as Size];
    return { tone: look.tone, word: cvt(look.word) };
  }
  return { tone: "neutral", word: typeof size === "string" ? size : "" };
}

/**
 * `says` cut at its backticks: Papote writes a program or a path in it as a code span
 * (`` Runs `powershell` as you ``). An unpaired backtick stays as written.
 */
export function codeSpans(text: string): { text: string; code: boolean }[] {
  const parts = text.split("`");
  if (parts.length % 2 === 0) return [{ text, code: false }];
  return parts.map((t, i) => ({ text: t, code: i % 2 === 1 })).filter((p) => p.text !== "");
}

/** The plugin that gets the item, by name: its manifest's name, else its id. */
export function granteeOf(grant: ConfirmGrant): string {
  const name = grant.pluginName?.trim() ?? "";
  return name === "" ? grant.plugin : name;
}

/** `who`: whose words the reason is (the agent, or the plugin on its own card). */
export function GrantFacts(props: { grant: ConfirmGrant; who: string }) {
  const size = () => sizeLook(props.grant.size);
  return (
    <div class={GRANT_FACTS} data-grant={props.grant.item} data-size={props.grant.size}>
      <p class={GRANT_ITEM}>
        <span class="sr-only">{cvt("card.grantItem")}:</span>
        <span class={GRANT_SAYS} data-grant-says="">
          <For each={codeSpans(props.grant.says.trim() || props.grant.item)}>
            {(part) => (part.code ? <code>{part.text}</code> : part.text)}
          </For>
        </span>
        <code data-grant-item="">{props.grant.item}</code>
        <Show when={size().word}>
          {(word) => <Badge tone={size().tone} title={cvt("card.grantSize", { size: word() })}>{word()}</Badge>}
        </Show>
      </p>
      <Show when={props.grant.reason.trim()}>
        {(reason) => (
          <p class={GRANT_REASON} data-grant-reason="">
            <span class={LINE_MUTED}>{cvt("card.grantSays", { who: props.who })}</span>{" "}
            <span>{cvt("card.grantQuoted", { reason: reason() })}</span>
          </p>
        )}
      </Show>
    </div>
  );
}

/**
 * A large permission's Deny, beside Allow and as heavy: one press declines (with the reason when
 * one is typed), and "Add a reason" opens the reason's field, optional.
 */
export function GrantDecline(props: { busy: boolean; reasonOpen: boolean; reasonId: string; onDeny: () => void; onReason: () => void }) {
  return (
    <>
      <Button disabled={props.busy} data-action="decline" onPress={() => { props.onDeny(); }}>
        {cvt("card.grantDeny")}
      </Button>
      <Button
        emphasis="low"
        disabled={props.busy}
        aria-expanded={props.reasonOpen}
        aria-controls={props.reasonId}
        data-action="decline-open"
        onPress={() => { props.onReason(); }}
      >
        {cvt("card.grantReason")}
      </Button>
    </>
  );
}
