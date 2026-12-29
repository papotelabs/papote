// The `working-folder-failed` card, as core-cards.html's #k-working-folder-failed draws it: the
// plugin that fills the conversation's working folder could not make it (or found it gone after a
// restart), so the turn waits before it starts. Try again asks once more; Work in the workspace folder
// goes on without one, for this conversation only (wiki: Core tools and cards).

import type { Card } from "@bindings/Card";
import type { WorkingFolderChoice } from "@bindings/WorkingFolderChoice";
import { Show } from "solid-js";
import { nameIn } from "../../state/pluginAdmin";
import { usePlugins } from "../../state/plugins";
import { cx } from "../lib/native";
import { Button, Glyph } from "../lib";
import { ACTIONS, CODE_BLOCK, LINE, REQ_BAD } from "./look";
import { AnswerError, CardTitle, Settled, createAnswer } from "./parts";
import { cw, workingFolderSettled } from "./cardWords";
import { InvestigateButton } from "../InvestigateButton";
import { conversationRef } from "../../state/investigate";

type WorkingFolderRecord = Extract<Card, { kind: "working-folder-failed" }>;

export function WorkingFolderFailedCard(props: { card: WorkingFolderRecord; workspace: string | null }) {
  const line = () => workingFolderSettled(props.card);
  return (
    <Show when={line()} fallback={<Pending card={props.card} workspace={props.workspace} />}>
      {(l) => <Settled tone={l().tone}>{l().text}</Settled>}
    </Show>
  );
}

function Pending(props: { card: WorkingFolderRecord; workspace: string | null }) {
  const answer = createAnswer(() => props.card);
  const plugins = usePlugins(() => props.workspace);
  const data = () => props.card.data;
  const plugin = () => nameIn(plugins().data, data().plugin);
  const title = () => (data().gone === true ? cw("wf.titleGone") : cw("wf.title"));
  const press = (choice: WorkingFolderChoice) => void answer.send({ kind: "working-folder-failed", choice });
  return (
    <fieldset class={cx(REQ_BAD, "min-inline-0")} aria-label={title()} data-plugin={data().plugin}>
      <CardTitle icon={<Glyph name="folder" />} kind="working-folder-failed">
        <span>{title()}</span>
      </CardTitle>
      <p class={LINE}>{cw("wf.from", { plugin: plugin() })}</p>
      <Show when={data().message}><div class={CODE_BLOCK}>{data().message}</div></Show>
      <p class={LINE}>{data().gone === true ? cw("wf.gone") : cw("wf.notStarted")}</p>
      <div class={ACTIONS}>
        <Button
          tone="primary"
          disabled={answer.busy()}
          data-action="retry"
          title={cw("wf.retryTitle", { plugin: plugin() })}
          onPress={() => { press("retry"); }}
        >
          {cw("wf.retry")}
        </Button>
        <Button
          disabled={answer.busy()}
          data-action="workspace-folder"
          title={cw("wf.workspaceTitle")}
          onPress={() => { press("workspace-folder"); }}
        >
          {cw("wf.workspace")}
        </Button>
        <InvestigateButton
          context={() => ({
            surface: "working-folder-failed",
            message: data().message || title(),
            conversation: conversationRef(props.card.conversationId),
            plugin: data().plugin,
            code: data().gone === true ? "gone" : "not-made",
            details: { "Card kind": props.card.kind, ...(props.workspace === null ? {} : { Workspace: props.workspace }) },
            at: props.card.createdAt,
          })}
        />
      </div>
      <AnswerError error={answer.error()} />
    </fieldset>
  );
}
