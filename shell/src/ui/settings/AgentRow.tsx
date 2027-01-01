// One agent of Settings › Agents (wiki: Agent protocol, Settings › Agents; mockup
// generic/settings-agents.html `.ag-row`): its name, description, where its file is (Show me
// opens a workspace file in the Files tab; Papote's own and a plugin's are customized through an
// override in `.papote/agents/overrides/`, written from the original on the first Customize),
// the file's model, effort and tools, what a new conversation of it runs on now, the
// things its file had that Papote ignored, and on the right its default here. A file that is not
// loaded shows why instead, with no default to set.

import type { AgentDefaultView } from "@bindings/AgentDefaultView";
import type { AgentEntry } from "@bindings/AgentEntry";
import type { ApprovalMode } from "@bindings/ApprovalMode";
import type { Effort } from "@bindings/Effort";
import type { ResolvedChoice } from "@bindings/ResolvedChoice";
import type { TierUse as TierUseView } from "@bindings/TierUse";
import { For, Match, Show, Switch, createSignal, createUniqueId, type JSX } from "solid-js";
import { InvestigateError } from "../InvestigateButton";
import { agentDisplayName, capitalised, fileAction, ignoredCount, modelText, overridePathOf, tierWarning, toolsText } from "../../state/agentEntries";
import { openAgentFile } from "../../state/agentList";
import { fileEffort, resolvedText } from "../../state/agentDefaultEdit";
import { at, atCount } from "../../state/agentStrings";
import { choices } from "../../state/choices";
import { messageOf } from "../../state/client";
import { keptRead, keptStore } from "../../state/kept";
import { modelLabel, providerDot, providerLabel } from "../../state/pame";
import { followLink, settingsHref } from "../../state/router";
import { tierName } from "../../state/tiers";
import { Button, Glyph } from "../lib";
import { AgentAvatar } from "../brand/Avatar";
import { provDot } from "../dock/look";
import { AgentDefaults } from "./AgentDefaults";
import {
  AG_DESC, AG_DETAILS, AG_TIER, AG_TIER_LINK, AG_TIER_MARK, AG_TIER_WARN, AG_ERR, AG_ID, AG_INH, AG_K, AG_KV, AG_MAIN, AG_META, AG_MONO, AG_NAME, AG_OWN, AG_PROBLEM, AG_PROBLEM_LEAD,
  AG_ROW, AG_ROW_SET, AG_SHOW, AG_SRC, AG_SRC_PATH, AG_WARN, AG_WARNS, AG_WARN_NAME,
} from "./look";

/** Agents & models › Model tiers, at its Tiers card. */
export const tiersHref = (workspace: string) => `${settingsHref("agents/model-tiers", workspace)}#tiers`;

/** An agent's row opened, and its ignored things opened, by `<workspace>/<agent>`. */
const agentRowOpen = keptStore("settings.agents.open", false, keptRead.boolean, { scope: "workspace" });
const agentWarnsOpen = keptStore("settings.agents.warns", false, keptRead.boolean, { scope: "workspace" });

export function AgentRow(props: {
  agent: AgentEntry;
  /** Its default here; undefined for a file not loaded, or while the defaults load. */
  defaults: AgentDefaultView | undefined;
  /** The plugin's name, for a plugin's agent. */
  pluginName: string | null;
  workspace: string;
  workspaceName: string;
  /** The general default's approval level, which an agent setting none follows. */
  inheritedApproval: ApprovalMode;
  /** The general default's effort, which an agent whose default and file set none follows; null: none. */
  generalEffort: Effort | null;
  /** Its tier warning is said once above the list, other agents having the same: the row keeps a short mark. */
  sharedTier?: boolean;
  onSaved: (view: AgentDefaultView) => void;
}) {
  const label = () => agentDisplayName(props.agent, props.defaults?.label ?? props.agent.name);
  const set = () => (props.defaults?.default ?? null) !== null;
  // Whether its warnings and its details are open, kept per workspace and agent.
  const rowId = () => `${props.workspace}/${props.agent.name}`;
  const warnsOpen = () => agentWarnsOpen.get(rowId());
  const setWarnsOpen = (v: boolean) => { agentWarnsOpen.set(rowId(), v); };
  const warnsId = `ag-warns-${createUniqueId()}`;
  // Closed, the row is its name, its marks and what a new conversation runs on (look.ts, AG_ROW).
  const open = () => agentRowOpen.get(rowId());
  const setOpen = (v: boolean) => { agentRowOpen.set(rowId(), v); };
  return (
    <div class={set() ? AG_ROW_SET : AG_ROW} data-agent={props.agent.name} data-agent-problem={props.agent.problem ? "" : undefined} data-open={open() ? "" : undefined}>
      <div class={AG_MAIN}>
        <AgentName agent={props.agent} label={label()} workspace={props.workspace}>
          <Show when={set()}><span class={AG_OWN} data-own-default="">{at("ownDefault")}</span></Show>
          <Show when={tierWarning(choices.options, props.defaults?.tier)}>
            {(warning) => <span class={AG_TIER_MARK} title={warning()} data-agent-tier={props.sharedTier === true ? "shared" : "mark"}>{at("tier.mark")}</span>}
          </Show>
          <WarningsToggle agent={props.agent} open={warnsOpen()} controls={warnsId} onToggle={() => { setWarnsOpen(!warnsOpen()); }} />
          <Button class={AG_DETAILS} emphasis="low" aria-expanded={open()} aria-label={at("details.aria", { agent: label() })} data-action="agent-details" onPress={() => { setOpen(!open()); }}>
            {at("details")} <span aria-hidden="true">{open() ? "▴" : "▾"}</span>
          </Button>
        </AgentName>
        <Show when={props.agent.description !== ""}>
          <p class={AG_DESC}>{props.agent.description}</p>
        </Show>
        <Show when={props.agent.problem}>
          {(p) => (
            <p class={AG_PROBLEM} data-agent-problem-message="">
              <span class={AG_PROBLEM_LEAD}>{p().field === undefined ? at("problem") : at("problem.field", { field: p().field ?? "" })}</span>{" "}
              {p().message}
            </p>
          )}
        </Show>
        <Show when={props.agent.overrideProblem}>
          {(p) => (
            <p class={AG_PROBLEM} data-agent-override-problem="">
              <span class={AG_PROBLEM_LEAD}>{at("override.problem", { path: props.agent.overridePath ?? "" })}</span>{" "}
              {p().message}
            </p>
          )}
        </Show>
        <div class={AG_META}>
          <AgentSource agent={props.agent} pluginName={props.pluginName} workspace={props.workspace} />
          <Show when={!props.agent.problem}>
            <span class={AG_KV} data-file="model">
              <span class={AG_K}>{at("k.model")}</span>
              <span class={props.agent.model === undefined ? AG_INH : AG_MONO}>{modelText(props.agent.model)}</span>
            </span>
            <span class={AG_KV} data-file="effort">
              <span class={AG_K}>{at("k.effort")}</span>
              <span class={props.agent.effort === undefined ? AG_INH : undefined}>{props.agent.effort === undefined ? at("inherits") : capitalised(props.agent.effort)}</span>
            </span>
            <span class={AG_KV} data-file="tools">
              <span class={AG_K}>{at("k.tools")}</span>
              <span>{toolsText(props.agent, props.workspaceName)}</span>
            </span>
          </Show>
          <Show when={props.defaults}>
            {(d) => (
              <span class={AG_KV} data-resolved="">
                <span class={AG_K}>{at("k.runs")}</span>
                <span class={provDot(providerDot(d().resolved.provider))} aria-hidden="true" />
                {resolvedText(choices.options, d().resolved)}
              </span>
            )}
          </Show>
        </div>
        <Show when={props.sharedTier === true ? undefined : props.defaults?.tier}>
          {(use) => <TierUse use={use()} resolved={props.defaults?.resolved} workspace={props.workspace} />}
        </Show>
        <WarningsList agent={props.agent} open={warnsOpen()} id={warnsId} />
      </div>
      <Show when={props.defaults}>
        {(d) => (
          <AgentDefaults
            row={d()}
            workspace={props.workspace}
            workspaceName={props.workspaceName}
            inheritedApproval={props.inheritedApproval}
            fallbackEffort={fileEffort(choices.options, props.agent) ?? props.generalEffort}
            onSaved={props.onSaved}
          />
        )}
      </Show>
    </div>
  );
}

/** The face, the name (its id beside it when they differ), then `children`: the ignored-things toggle. */
function AgentName(props: { agent: AgentEntry; label: string; workspace: string; children: JSX.Element }) {
  return (
    <div class={AG_NAME}>
      <AgentAvatar name={props.agent.name} workspace={props.workspace} size={24} />
      <b>{props.label}</b>
      <Show when={props.label !== props.agent.name}>
        <span class={AG_ID}>{props.agent.name}</span>
      </Show>
      {props.children}
    </div>
  );
}

/** The tooltip of the file button, by what it does. */
const FILE_ACTION_TITLE = { open: "showMe.title", override: "override.title", customize: "customize.title" } as const;

/**
 * Where the agent comes from (Papote, or its file's path), its override when the workspace has
 * one, and its file button: Show me opens a workspace agent's file or the override in the Files
 * tab; Customize first copies Papote's or a plugin's agent into the workspace as its override.
 */
function AgentSource(props: { agent: AgentEntry; pluginName: string | null; workspace: string }) {
  const [error, setError] = createSignal<string | null>(null);
  const action = () => fileAction(props.agent);
  /** The workspace file the button opens. */
  const target = (): string =>
    props.agent.overridePath ?? (props.agent.origin.kind === "workspace" ? props.agent.path ?? "" : overridePathOf(props.agent.name));
  const open = async () => {
    setError(null);
    try {
      await openAgentFile(props.workspace, props.agent.name);
    } catch (err) {
      setError(at("showMe.failed", { path: target(), message: messageOf(err) }));
    }
  };
  return (
    <span class={AG_SRC_PATH} data-source={props.agent.origin.kind}>
      <Show when={props.agent.path} fallback={<span class={AG_SRC} data-source="papote">{at("source.papote")}</span>}>
        {(path) => <span>{path()}</span>}
      </Show>
      <Show when={props.agent.origin.kind === "plugin" ? props.pluginName : null}>
        {(name) => <span class={AG_SRC}>{at("source.plugin", { plugin: name() })}</span>}
      </Show>
      <Show when={props.agent.overridePath}>
        {(path) => <span class={AG_SRC} data-agent-override="">{at("override.by", { path: path() })}</span>}
      </Show>
      <Show when={action()}>
        {(a) => (
          <Button
            emphasis="low"
            class={AG_SHOW}
            title={at(FILE_ACTION_TITLE[a()], { path: target() })}
            data-action={a() === "customize" ? "customize-agent" : "show-agent-file"}
            onPress={() => { void open(); }}
          >
            {at(a() === "customize" ? "customize" : "showMe")}
          </Button>
        )}
      </Show>
      <Show when={error()}>
        {(text) => <><span class={AG_ERR} role="alert">{text()}</span><InvestigateError surface="settings" area="Agents: agent file" message={text()} /></>}
      </Show>
    </span>
  );
}

/**
 * What the file's tier came to on the provider a new conversation runs on: the model it asks for, or
 * why another tier stood in, or that none is mapped (with the way to Tiers). Shown once Details
 * opens the row: a warning is marked beside the name meanwhile, and one other agents share is
 * said whole above the list instead.
 */
function TierUse(props: { use: TierUseView; resolved: ResolvedChoice | undefined; workspace: string }) {
  const provider = () => providerLabel(choices.options, props.use.provider);
  const asked = () => tierName(props.use.asked);
  return (
    <Switch>
      <Match when={props.use.used === null}>
        <p class={AG_TIER_WARN} data-agent-tier="none">
          {at("tier.none", { provider: provider() })}{" "}
          <a class={AG_TIER_LINK} href={tiersHref(props.workspace)} data-action="agent-tiers-link" onClick={(e) => { followLink(e, tiersHref(props.workspace)); }}>
            {at("tier.map")}
          </a>
        </p>
      </Match>
      <Match when={props.use.used !== props.use.asked}>
        <p class={AG_TIER_WARN} data-agent-tier="stands-in">
          {at("tier.standsIn", { asked: asked(), provider: provider(), used: tierName(props.use.used ?? props.use.asked) })}{" "}
          <a class={AG_TIER_LINK} href={tiersHref(props.workspace)} data-action="agent-tiers-link" onClick={(e) => { followLink(e, tiersHref(props.workspace)); }}>
            {at("tier.map")}
          </a>
        </p>
      </Match>
      <Match when={props.resolved}>
        {(r) => <p class={AG_TIER} data-agent-tier="same">{at("tier.same", { asked: asked(), model: modelLabel(choices.options, r().provider, r().model) })}</p>}
      </Match>
    </Switch>
  );
}

/** A warning icon, "2 ignored ▾" beside the name, opening the list under the row's meta. */
function WarningsToggle(props: { agent: AgentEntry; open: boolean; controls: string; onToggle: () => void }) {
  const count = () => ignoredCount(props.agent);
  return (
    <Show when={count() > 0}>
      <Button
        class={AG_WARN}
        aria-expanded={props.open}
        aria-controls={props.controls}
        title={atCount("warn.title", count())}
        data-action="agent-warnings"
        onPress={props.onToggle}
      >
        <Glyph name="triangle-alert" /> {atCount("warn.toggle", count())} <span aria-hidden="true">{props.open ? "▴" : "▾"}</span>
      </Button>
    </Show>
  );
}

/** The bad values (a field's, in the core's words), the unknown keys and the tools without an equivalent, each with why it was ignored. */
function WarningsList(props: { agent: AgentEntry; open: boolean; id: string }) {
  return (
    <Show when={ignoredCount(props.agent) > 0}>
      <ul class={AG_WARNS} id={props.id} hidden={!props.open} data-agent-warnings="">
        <Show when={props.agent.ignoredModel}>
          {(model) => <li data-agent-ignored="model">{at("warn.model", { model: model() })}</li>}
        </Show>
        <For each={props.agent.ignoredValues ?? []}>
          {(value) => (
            <li data-agent-ignored="value" data-field={value.field}>
              <Show when={value.field}>{(field) => <><span class={AG_WARN_NAME}>{field()}</span>{" "}</>}</Show>
              {value.message}
            </li>
          )}
        </For>
        <For each={props.agent.ignored}>
          {(key) => <li><span class={AG_WARN_NAME}>{key}</span> {at("warn.key")}</li>}
        </For>
        <For each={props.agent.unmappedTools}>
          {(tool) => <li><span class={AG_WARN_NAME}>{tool}</span> {at("warn.tool")}</li>}
        </For>
      </ul>
    </Show>
  );
}
