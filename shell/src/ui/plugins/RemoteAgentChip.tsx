// The bridge of `ui-agent-chip` (wiki: Automated notes › The panel): the shell's own agent chip
// (ui/dock/AgentChip.tsx) in a view's form, with the workspace's agents, providers, models and
// tiers (state/choices.ts), under the field's label; the agents' defaults follow the workspace's,
// as Settings › Agents does. It is given no approval level and no
// conversation, so its panel has no Approval entry, no Tools entry and no cache note. The view's
// value is read as untrusted (state/agentChipValue.ts): one that does not read is refused with
// `bad-prop` and the chip shows the Assistant. A choice is shown at once and sent as `change`.

import type { ChoicePatch } from "@bindings/ChoicePatch";
import { Match, Show, Switch, createEffect, createMemo, createSignal, on, onCleanup } from "solid-js";
import { textOf } from "../../plugins/components";
import { BAD_VALUE, UNREAD_VALUE, agentChipValueOf, chipBase, chosenValue, fileTier, shownPame, valueTier, type AgentRows, type TierMaps } from "../../state/agentChipValue";
import { useAgents } from "../../state/agentList";
import { choices, listAgentDefaults, listTiers, loadChoices } from "../../state/choices";
import { messageOf, useWorkspace } from "../../state/client";
import { tiersVersion } from "../../state/tiers";
import { AgentChip } from "../dock/AgentChip";
import { Button } from "../lib";
import { FORM_ERROR } from "../look";
import { InvestigateError } from "../InvestigateButton";
import { bind, type Part } from "./remoteCtx";

/** The field's name when the view gives none. */
const LABEL = "Agent";
const LOADING = "Reading the agent's default…";
/** The options could not be listed: said, with the way to list them again (the panel's own Try again is in the chip). */
const CHOICES_FAILED = "The choices could not be listed:";
const RETRY = "Try again";
/** The agent's default, or the model its tier maps to, could not be read: never another shown in its place. */
const DEFAULT_FAILED = "What this agent runs on could not be read.";
/** A choice whose model name is longer than a chip keeps. */
const CANNOT_KEEP = "This model's name is too long to keep here: choose another.";
/** No provider is offered: no model can be shown, nor chosen. */
const NO_PROVIDER = "No AI provider is available, so no model can be chosen.";

export const RemoteAgentChip: Part = (props) => {
  const id = () => props.node.id;
  const read = createMemo(() => agentChipValueOf(props.node.props.value));
  const unread = createMemo(() => read() === null);
  // Told once per value that does not read, as a frame's bad `src` is.
  createEffect(() => { if (unread()) props.ctx.rt.refuse(id(), "bad-prop", BAD_VALUE); });
  const value = () => read() ?? UNREAD_VALUE;
  /** The view's workspace, from the shell's props; null for a view drawn in none: the Assistant alone. */
  const workspace = () => (props.ctx.workspace === "" ? null : props.ctx.workspace);

  // The agents' defaults, listed again as Settings › Agents lists them: when the workspace's
  // defaults change (here or in another window), when its loaded agents change, or when a tier is
  // mapped again. The rows shown stay until the new ones come; another workspace's never do.
  const workspaceTopic = useWorkspace(workspace);
  const agentsTopic = useAgents(workspace);
  const topicDefaults = () => {
    const t = workspaceTopic();
    return t.status === "ready" ? JSON.stringify([t.data?.agentDefaults, t.data?.generalAgentDefault]) : "";
  };
  const loaded = () => {
    const t = agentsTopic();
    return t.status === "ready" ? (t.data?.agents ?? []).filter((a) => a.problem === undefined).map((a) => a.name).join("\n") : "";
  };
  const [rows, setRows] = createSignal<AgentRows>({ status: "loading" });
  /** Counts the person's Try again after a read failed: each reads the defaults and tiers again. */
  const [again, setAgain] = createSignal(0);
  /** The last read's failure, for Investigate (the chip says only that it could not read). */
  const [failedWhy, setFailedWhy] = createSignal("");
  let rowsOf: string | null = null;
  createEffect(on([workspace, topicDefaults, loaded, tiersVersion, again], ([ws]) => {
    if (ws === null) {
      rowsOf = null;
      setRows({ status: "none" });
      return;
    }
    let live = true;
    onCleanup(() => { live = false; });
    if (rowsOf !== ws || rows().status === "failed") setRows({ status: "loading" });
    rowsOf = ws;
    listAgentDefaults(ws).then(
      (agents) => { if (live) setRows({ status: "ready", rows: agents }); },
      // Not known: said, with Try again, rather than another model shown as the agent's.
      (err: unknown) => { if (live) { setFailedWhy(messageOf(err)); setRows({ status: "failed" }); } },
    );
  }));

  // The tiers' models, read only when the value shows one: a provider named without a model, for an
  // agent whose file asks for a tier, or a tier named as the model; read again when a tier's mapping
  // changes in Settings.
  const [maps, setMaps] = createSignal<TierMaps>({ status: "loading" });
  const asked = createMemo(() => fileTier(value().agent, rows()));
  const needsTiers = createMemo(() => valueTier(value().model) !== null || (value().provider !== undefined && value().model === undefined && asked() !== null));
  createEffect(on([needsTiers, tiersVersion, again], ([needed]) => {
    if (!needed) return;
    let live = true;
    onCleanup(() => { live = false; });
    // The mapping read before may be stale: no model is shown until this read answers.
    setMaps({ status: "loading" });
    listTiers().then(
      (view) => { if (live) setMaps({ status: "ready", view }); },
      // Not known: said, with Try again; a tier named as the model shows its own name meanwhile.
      (err: unknown) => { if (live) { setFailedWhy(messageOf(err)); setMaps({ status: "failed" }); } },
    );
  }));

  const shown = createMemo(() => shownPame(value(), chipBase(value().agent, rows(), choices.options), choices.options, { asked: asked(), maps: maps() }));
  const choose = (patch: ChoicePatch): Promise<void> => {
    const now = shown();
    if (now === null) return Promise.resolve();
    const next = chosenValue(value(), now, patch, choices.options);
    // A choice the chip could not keep (a model name over its limit) is refused in its panel,
    // never sent for the view to refuse.
    if (agentChipValueOf(next) === null) return Promise.reject(new Error(CANNOT_KEEP));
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
      <Show when={shown()} fallback={
        <Switch fallback={<output class="text-xs text-muted">{LOADING}</output>}>
          <Match when={choices.status === "error" && choices.options === null}>
            <span class="flex flex-wrap items-center gap-2 text-xs">
              <span class={FORM_ERROR} role="alert">{CHOICES_FAILED} {choices.error ?? "unknown error"}.</span>
              <Button data-action="agent-chip-retry" onPress={() => { loadChoices(); }}>{RETRY}</Button>
              <InvestigateError surface="view-failed" area="Agent chip in a plugin view" message={`${CHOICES_FAILED} ${choices.error ?? "unknown error"}.`} plugin={props.ctx.plugin} />
            </span>
          </Match>
          <Match when={rows().status === "failed" || maps().status === "failed"}>
            <span class="flex flex-wrap items-center gap-2 text-xs">
              <span class={FORM_ERROR} role="alert">{DEFAULT_FAILED}</span>
              <Button data-action="agent-chip-again" onPress={() => setAgain((n) => n + 1)}>{RETRY}</Button>
              <InvestigateError
                surface="view-failed"
                area="Agent chip in a plugin view"
                message={[DEFAULT_FAILED, failedWhy()].filter((s) => s !== "").join("\n")}
                plugin={props.ctx.plugin}
                details={{ Agent: value().agent, Read: rows().status === "failed" ? "agent defaults" : "tiers" }}
              />
            </span>
          </Match>
          <Match when={choices.status === "ready" && rows().status !== "loading" && choices.options?.providers.length === 0}>
            <output class="text-xs text-muted">{NO_PROVIDER}</output>
          </Match>
        </Switch>
      }>
        {(pame) => <AgentChip value={pame()} workspace={workspace()} panelId={`${props.ctx.domId}-${id()}-agent-panel`} onChoose={choose} />}
      </Show>
    </div>
  );
};
