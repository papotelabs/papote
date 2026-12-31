// A card in a conversation. `owner` decides how `kind` is read: the core's kinds for `papote`,
// the plugin's own otherwise (a plugin may reuse a core kind's name). A core kind this shell
// does not draw shows its plain-text fallback: never an error, never nothing. A right-click on the
// frame offers Copy text, after a settled card's answer items, disabled (cardMenus.ts). While
// plugin code shares the window, a consent card that waits (and a secret card) is drawn by the
// consent layer, and the transcript keeps its frame with one line pointing there (ui/consent).
// Explain's "?" sits in the card's own row (ExplainButton.tsx), its block under the card. A card
// that waits is marked `data-show-top` (ScrollEnds.tsx SHOW_TOP): taller than the view, it comes
// into view from its top (a question card's first question), not scrolled to its end.

import type { Card } from "@bindings/Card";
import type { Turn } from "@bindings/Turn";
import type { WorkspaceSettings } from "@bindings/WorkspaceSettings";
import { Match, Show, Switch } from "solid-js";
import { consentLayerOn, waitsInLayer } from "../consent/consentMode";
import { workspaces } from "../../state/client";
import { cutName } from "../../state/textCut";
import { buildCardText, cardKey } from "../../state/explain";
import { ExplainOpen } from "../ExplainBlock";
import { ExplainButton, ExplainContext, createExplain } from "../ExplainButton";
import { AddPluginCard } from "./AddPluginCard";
import { AgentCallCard } from "./AgentCallCard";
import { LinkMcpCard } from "./LinkMcpCard";
import { CARD_FRAME, LINE_MUTED } from "./look";
import { BudgetPausedCard } from "./BudgetPausedCard";
import { ConfirmationCard } from "./ConfirmationCard";
import { FileCard } from "./FileCard";
import { LessonsCard } from "./LessonsCard";
import { NotificationCard } from "./NotificationCard";
import { SecretCard } from "./SecretCard";
import { PermissionRefusedCard } from "./PermissionRefusedCard";
import { FallbackCard, PluginCardView } from "./PluginCardView";
import { QuestionCard } from "./QuestionCard";
import { TurnFailedCard } from "./TurnFailedCard";
import { WorkingFolderFailedCard } from "./WorkingFolderFailedCard";
import { contextMenu } from "../lib/contextMenu";
import { copyText } from "../lib/textMenu";
import { cardFrameEntries } from "./cardMenus";

type CoreKind =
  | "question"
  | "confirmation"
  | "notification"
  | "secret"
  | "file"
  | "turn-failed"
  | "working-folder-failed"
  | "budget-paused"
  | "add-plugin"
  | "link-mcp"
  | "permission-refused"
  | "lessons"
  | "agent-call";

/** The card as a core card of `kind`, or null: a plugin's card never passes, whatever its kind. */
function core<K extends CoreKind>(card: Card, kind: K): Extract<Card, { kind: K }> | null {
  return card.owner === "papote" && card.kind === kind ? (card as Extract<Card, { kind: K }>) : null;
}

/**
 * `workspace` and `settings` are those of the conversation's workspace; null for one outside
 * any workspace, which has no plugins (a plugin's card shows its fallback) and the default cap.
 */
export function CardView(props: {
  card: Card;
  settings: WorkspaceSettings | null;
  workspace: string | null;
  /** The conversation's turns: an `agent-call` card reads its nested run from them. */
  turns?: Record<string, Turn | undefined>;
  /** Drawn by the consent layer itself: never the line pointing to it. */
  inLayer?: boolean;
}) {
  // The workspace's display name, for the cards that say it ("Add the Dice plugin to Dev?"), cut
  // as a sentence shows a name so a very long one never floods the card.
  const workspaceName = () =>
    cutName(workspaces.list.find((w) => w.slug === props.workspace)?.name ?? props.workspace ?? "this workspace");
  // In the transcript, a card the consent layer draws: its frame stays, with the line only (a
  // secret card's value is then never in the transcript).
  const elsewhere = () => props.inLayer !== true && waitsInLayer(props.card) && consentLayerOn();
  const explain = createExplain(() => props.card.conversationId, () => cardKey(props.card), () => buildCardText(props.card));
  return (
    <div
      ref={(el) => { contextMenu(el, () => cardFrameEntries(props.card, (t) => { void copyText(t); })); }}
      class={CARD_FRAME}
      id={props.card.id}
      data-card={props.card.id}
      data-kind={props.card.kind}
      data-owner={props.card.owner}
      data-card-status={props.card.status ?? "none"}
      data-show-top={props.card.status === "pending" ? "" : undefined}
    >
      <Show when={!elsewhere()} fallback={<p class={LINE_MUTED} data-consent-placeholder="">Answer below in Papote's consent panel.</p>}>
        {/* The card's parts draw Explain's "?" in their own row (ExplainHere); for a card none of whose parts does, it sits beside it. */}
        <ExplainContext.Provider value={explain}>
          <div class="flex items-start gap-1">
            <div class="flex min-inline-0 flex-1 flex-col gap-2">
              <CardBody card={props.card} settings={props.settings} workspace={props.workspace} workspaceName={workspaceName()} turns={props.turns} />
            </div>
            <Show when={explain.unplaced()}>
              <ExplainButton control={explain} />
            </Show>
          </div>
        </ExplainContext.Provider>
        <ExplainOpen
          control={explain}
          conversation={props.card.conversationId}
          id={cardKey(props.card)}
          area={`Explain: ${props.card.kind} card`}
          text={() => buildCardText(props.card)}
        />
      </Show>
    </div>
  );
}

/** The card itself, by owner and kind. */
function CardBody(props: {
  card: Card;
  settings: WorkspaceSettings | null;
  workspace: string | null;
  workspaceName: string;
  turns: Record<string, Turn | undefined> | undefined;
}) {
  return (
    <Switch fallback={<FallbackCard card={props.card} />}>
      <Match when={props.card.owner !== "papote" && props.workspace}>
        {(ws) => <PluginCardView card={props.card} workspace={ws()} />}
      </Match>
      <Match when={props.card.owner !== "papote"}>
        <FallbackCard card={props.card} />
      </Match>
      <Match when={core(props.card, "question")}>{(c) => <QuestionCard card={c()} />}</Match>
      <Match when={core(props.card, "confirmation")}>{(c) => <ConfirmationCard card={c()} workspaceName={props.workspaceName} />}</Match>
      <Match when={core(props.card, "notification")}>
        {(c) => <NotificationCard card={c()} workspace={props.workspace} workspaceName={props.workspaceName} />}
      </Match>
      <Match when={core(props.card, "secret")}>{(c) => <SecretCard card={c()} />}</Match>
      <Match when={core(props.card, "file")}>{(c) => <FileCard card={c()} />}</Match>
      <Match when={core(props.card, "turn-failed")}>{(c) => <TurnFailedCard card={c()} />}</Match>
      <Match when={core(props.card, "working-folder-failed")}>
        {(c) => <WorkingFolderFailedCard card={c()} workspace={props.workspace} />}
      </Match>
      <Match when={core(props.card, "add-plugin")}>
        {(c) => <AddPluginCard card={c()} workspace={props.workspace} workspaceName={props.workspaceName} />}
      </Match>
      <Match when={core(props.card, "link-mcp")}>
        {(c) => <LinkMcpCard card={c()} workspace={props.workspace} workspaceName={props.workspaceName} />}
      </Match>
      <Match when={core(props.card, "permission-refused")}>
        {(c) => <PermissionRefusedCard card={c()} workspace={props.workspace} workspaceName={props.workspaceName} />}
      </Match>
      <Match when={core(props.card, "lessons")}>
        {(c) => <LessonsCard card={c()} workspace={props.workspace} />}
      </Match>
      <Match when={core(props.card, "agent-call")}>
        {(c) => <AgentCallCard card={c()} turns={props.turns ?? {}} />}
      </Match>
      <Match when={core(props.card, "budget-paused")}>
        {(c) => <BudgetPausedCard card={c()} settings={props.settings} />}
      </Match>
    </Switch>
  );
}
