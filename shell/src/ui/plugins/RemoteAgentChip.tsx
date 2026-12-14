// The bridge of `ui-agent-chip` (wiki: Automated notes › The panel): the shell's own agent chip
// (ui/dock/AgentChip.tsx) in a view's form, with the workspace's agents, providers, models and
// tiers (state/choices.ts), under the field's label. It is given no approval level and no
// conversation, so its panel has no Approval entry, no Tools entry and no cache note. The view's
// value is read as untrusted (state/agentChipValue.ts): one that does not read is refused with
// `bad-prop` and the chip shows the Assistant. A choice is shown at once and sent as `change`.

import type { ChoicePatch } from "@bindings/ChoicePatch";
import { Show, createEffect, createMemo, createSignal, on, onCleanup } from "solid-js";
import { textOf } from "../../plugins/components";
import { BAD_VALUE, UNREAD_VALUE, agentChipValueOf, chipBase, chosenValue, shownPame, type AgentRows } from "../../state/agentChipValue";
import { choices, listAgentDefaults } from "../../state/choices";
import { AgentChip } from "../dock/AgentChip";
import { bind, type Part } from "./remoteCtx";

/** The field's name when the view gives none. */
const LABEL = "Agent";
const LOADING = "Reading the agent's default…";

export const RemoteAgentChip: Part = (props) => {
  const id = () => props.node.id;
  const read = createMemo(() => agentChipValueOf(props.node.props.value));
  const unread = createMemo(() => read() === null);
  // Told once per value that does not read, as a frame's bad `src` is.
  createEffect(() => { if (unread()) props.ctx.rt.refuse(id(), "bad-prop", BAD_VALUE); });
  const value = () => read() ?? UNREAD_VALUE;
  /** The view's workspace, from the shell's props; null for a view drawn in none: the Assistant alone. */
  const workspace = () => (props.ctx.workspace === "" ? null : props.ctx.workspace);

  const [rows, setRows] = createSignal<AgentRows>({ status: "loading" });
  createEffect(on(workspace, (ws) => {
    if (ws === null) {
      setRows({ status: "none" });
      return;
    }
    let live = true;
    onCleanup(() => { live = false; });
    setRows({ status: "loading" });
    listAgentDefaults(ws).then(
      (agents) => { if (live) setRows({ status: "ready", rows: agents }); },
      // Without the list the chip shows Papote's default; a run still resolves the agent's own.
      () => { if (live) setRows({ status: "none" }); },
    );
  }));

  const shown = createMemo(() => shownPame(value(), chipBase(value().agent, rows(), choices.options), choices.options));
  const choose = (patch: ChoicePatch): Promise<void> => {
    const now = shown();
    if (now === null) return Promise.resolve();
    const next = chosenValue(value(), now, patch, choices.options);
    props.ctx.rt.tree.local(id(), "value", next);
    props.ctx.rt.event(id(), "change", { value: { ...next } });
    return Promise.resolve();
  };
  const labelId = () => `${props.ctx.domId}-${id()}-agent-label`;
  return (
    <div
      ref={(el) => { bind(el, id(), props.ctx); }}
      class="ui-agent-chip flex min-inline-0 flex-col items-start gap-[0.2rem]"
      role="group"
      aria-labelledby={labelId()}
      data-node={id()}
    >
      <span class="ui-field-label text-xs text-muted" id={labelId()}>{textOf(props.node.props.label) || LABEL}</span>
      <Show when={shown()} fallback={<output class="text-xs text-muted">{LOADING}</output>}>
        {(pame) => <AgentChip value={pame()} workspace={workspace()} panelId={`${props.ctx.domId}-${id()}-agent-panel`} onChoose={choose} />}
      </Show>
    </div>
  );
};
