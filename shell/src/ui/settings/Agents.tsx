// Settings › Agents & models › Agent defaults (`/settings/agents/agent-defaults?ws=<ws>`): the
// workspace's agents grouped by where they come from (Papote's own, the workspace's
// `.papote/agents/` files, each plugin's), each with its file's description, model, effort, tools
// and warnings, and its default here (wiki: Agent protocol, The agent file and Settings › Agents;
// mockups generic/settings-agents.html and settings/redo "Settings frame (Agent defaults)"). Only
// the defaults are editable; the files are edited in the Files tab. The approval levels and the
// risk sizes are the pages after it (AgentsPages.tsx).
//
// The list is the topic `workspace/<slug>/agents` (set again whole on any change of a file). The
// defaults come from `settings.agents`, listed again when the workspace topic's `agentDefaults`
// change (here or in another window) when the loaded agents change, or when a tier is mapped again
// (Agents & models › Model tiers: each row's `tier` use is what that mapping gave). A tier warning
// two agents or more share is said once above the list; their rows, closed until opened, keep a mark.

import type { AgentDefaultView } from "@bindings/AgentDefaultView";
import type { GeneralAgentDefaultView } from "@bindings/GeneralAgentDefaultView";
import type { WorkspaceSnapshot } from "@bindings/WorkspaceSnapshot";
import { For, Match, Show, Switch, createEffect, createMemo, createSignal, on, onCleanup } from "solid-js";
import { InvestigateError } from "../InvestigateButton";
import { createStore, reconcile } from "solid-js/store";
import { groupAgents, sharedWarnings, tierWarning, type AgentGroup } from "../../state/agentEntries";
import { useAgents } from "../../state/agentList";
import { at } from "../../state/agentStrings";
import { choices, getGeneralAgentDefault, listAgentDefaults } from "../../state/choices";
import { messageOf } from "../../state/client";
import { levelName } from "../../state/levels";
import { followLink } from "../../state/router";
import { tiersVersion } from "../../state/tiers";
import { usePlugins } from "../../state/plugins";
import { pluginList } from "../../plugins/slots";
import { GeneralDefault } from "./AgentDefaults";
import { DEFAULT_APPROVAL } from "../../state/pame";
import { AgentRow, tiersHref } from "./AgentRow";
import { SettingsHead } from "./SettingsHead";
import { pageLabel } from "./settingsViewStrings";
import { Button } from "../lib";
import {
  AG_CAPTION, AG_CARD, AG_COLS, AG_GNAME, AG_GNOTE, AG_GROUP, AG_GT, AG_ORDER, AG_ORDER_L, AG_PATH, AG_STEP, AG_STEP_ON, AG_TIER_LINK, AG_TIER_WARN,
  SETTINGS_MAIN,
} from "./look";
import { LOADING_LINE, NOTICE_BAD } from "../look";

export function Agents(props: { snapshot: WorkspaceSnapshot }) {
  const ws = () => props.snapshot.workspace;
  const agents = useAgents(() => ws().slug);
  const plugins = usePlugins(() => ws().slug);
  const list = () => { const a = agents(); return a.status === "ready" ? a.data?.agents ?? [] : []; };
  const groups = createMemo(() => groupAgents(list()));
  const pluginName = (id: string) => {
    const p = plugins();
    return (p.status === "ready" ? pluginList(p.data).find((v) => v.id === id)?.name : undefined) ?? id;
  };

  const [rows, setRows] = createStore<AgentDefaultView[]>([]);
  const [defaultsError, setDefaultsError] = createSignal<string | null>(null);
  const [reload, setReload] = createSignal(0);
  const [general, setGeneral] = createSignal<GeneralAgentDefaultView | null>(null);
  const [generalError, setGeneralError] = createSignal<string | null>(null);
  // Another workspace (`?ws` changed): the previous one's defaults go at once, before the fetches
  // below, so no select shows them or saves a change built on them through the new slug.
  createEffect(on(() => ws().slug, () => {
    setRows([]);
    setGeneral(null);
    setDefaultsError(null);
    setGeneralError(null);
  }, { defer: true }));
  // The defaults as the topic has them, and which agents are loaded: a change lists the rows again.
  const topicDefaults = () => JSON.stringify(props.snapshot.agentDefaults);
  const topicGeneral = () => JSON.stringify(props.snapshot.generalAgentDefault);
  const loaded = () => list().filter((a) => a.problem === undefined).map((a) => a.name).join("\n");
  createEffect(on([() => ws().slug, topicDefaults, topicGeneral, loaded, reload, tiersVersion], ([slug]) => {
    let live = true;
    onCleanup(() => { live = false; });
    listAgentDefaults(slug).then(
      (views) => {
        if (!live) return;
        setRows(reconcile(views, { key: "name" }));
        setDefaultsError(null);
      },
      (err: unknown) => { if (live) setDefaultsError(messageOf(err)); },
    );
  }));
  // The general default, fetched again when the topic's `generalAgentDefault` changes; that also
  // lists the rows again, as their "runs on now" value depends on it.
  createEffect(on([() => ws().slug, topicGeneral, reload], ([slug]) => {
    let live = true;
    onCleanup(() => { live = false; });
    getGeneralAgentDefault(slug).then(
      (view) => {
        if (!live) return;
        setGeneral(view);
        setGeneralError(null);
      },
      (err: unknown) => { if (live) setGeneralError(messageOf(err)); },
    );
  }));
  const generalSaved = (view: GeneralAgentDefaultView) => {
    setGeneral(view);
    setReload(reload() + 1);
  };
  const defaultOf = (name: string) => rows.find((r) => r.name === name);
  /** The tier warnings two agents or more have alike: said once above the list, with the way to Model tiers. */
  const sharedTiers = createMemo(() => sharedWarnings(rows.map((r) => tierWarning(choices.options, r.tier))));
  const replace = (view: AgentDefaultView) => {
    const index = rows.findIndex((r) => r.name === view.name);
    if (index >= 0) setRows(index, reconcile(view));
  };

  return (
    <div class={SETTINGS_MAIN} data-settings-page="agents">
      <SettingsHead title={pageLabel("agents/agent-defaults")} scope="workspace" workspace={ws()} lead={at("intro", { workspace: ws().name })} />

      <div class={AG_ORDER} aria-label={at("order.label")} data-agent-order="">
        <span class={AG_ORDER_L}>{at("order.lead")}</span>
        <span class={AG_STEP}>{at("order.conversation")}</span><span class={AG_GT} aria-hidden="true">›</span>
        <span class={AG_STEP_ON}>{at("order.page")}</span><span class={AG_GT} aria-hidden="true">›</span>
        <span class={AG_STEP}>{at("order.file")}</span><span class={AG_GT} aria-hidden="true">›</span>
        <span class={AG_STEP}>{at("order.general")}</span><span class={AG_GT} aria-hidden="true">›</span>
        <span class={AG_STEP}>{at("order.launch")}</span>
      </div>
      <div class={AG_ORDER} aria-label={at("order.approval.label")} data-approval-order="">
        <span class={AG_ORDER_L}>{at("order.approval.lead")}</span>
        <span class={AG_STEP}>{at("order.conversation")}</span><span class={AG_GT} aria-hidden="true">›</span>
        <span class={AG_STEP_ON}>{at("order.page")}</span><span class={AG_GT} aria-hidden="true">›</span>
        <span class={AG_STEP}>{at("order.general")}</span><span class={AG_GT} aria-hidden="true">›</span>
        <span class={AG_STEP}>{levelName(DEFAULT_APPROVAL)}</span>
      </div>
      <p class={AG_CAPTION}>{at("caption")}</p>

      <section class={AG_CARD} aria-label={at("general.label", { workspace: ws().name })} data-general-default="">
        <div class={AG_GROUP}>
          <h2 class={AG_GNAME}>{at("general.title")}</h2>
          <span class={AG_GNOTE}>{at("general.note")}</span>
        </div>
        <Show when={generalError()}>
          {(message) => (
            <div class={NOTICE_BAD} role="alert" data-view-error="general-default">
              {at("error", { message: message() })}{" "}
              <Button onPress={() => { setReload(reload() + 1); }}>{at("retry")}</Button>
              <InvestigateError surface="settings" area="Agents: general default" message={at("error", { message: message() })} />
            </div>
          )}
        </Show>
        <GeneralDefault view={general()} workspace={ws().slug} workspaceName={ws().name} onSaved={generalSaved} />
      </section>

      <section class={AG_CARD} aria-label={at("card.label", { workspace: ws().name })}>
        <Show when={defaultsError()}>
          {(message) => (
            <div class={NOTICE_BAD} role="alert" data-view-error="agent-defaults">
              {at("error", { message: message() })}{" "}
              <Button onPress={() => { setReload(reload() + 1); }}>{at("retry")}</Button>
              <InvestigateError surface="settings" area="Agents: defaults" message={at("error", { message: message() })} />
            </div>
          )}
        </Show>
        <Switch>
          <Match when={agents().status === "error" && list().length === 0}>
            <div class={NOTICE_BAD} role="alert" data-view-error="agents">
              {at("error", { message: agents().error ?? at("error.unknown") })}{" "}
              <InvestigateError surface="settings" area="Agents" message={at("error", { message: agents().error ?? at("error.unknown") })} />
            </div>
          </Match>
          <Match when={agents().status === "loading" && list().length === 0}>
            <output class={LOADING_LINE}>{at("loading")}</output>
          </Match>
          <Match when={list().length === 0}>
            <p class="text-muted">{at("empty")}</p>
          </Match>
          <Match when={true}>
            <For each={sharedTiers()}>
              {(shared) => (
                <p class={AG_TIER_WARN} data-shared-tier={shared.count}>
                  {at("tier.shared", { count: shared.count, warning: shared.text })}{" "}
                  <a class={AG_TIER_LINK} href={tiersHref(ws().slug)} data-action="agent-tiers-link" onClick={(e) => { followLink(e, tiersHref(ws().slug)); }}>{at("tier.map")}</a>
                </p>
              )}
            </For>
            <div class={AG_COLS} aria-hidden="true"><span>{at("cols.agent")}</span><span>{at("cols.default", { workspace: ws().name })}</span></div>
            <For each={groups()}>
              {(group) => (
                <fieldset class="m-0 min-inline-0 border-0 p-0" aria-label={groupName(group, pluginName)} data-agent-group={group.key}>
                  <GroupHead group={group} name={groupName(group, pluginName)} />
                  <For each={group.agents}>
                    {(agent) => (
                      <AgentRow
                        agent={agent}
                        defaults={defaultOf(agent.name)}
                        pluginName={group.plugin === null ? null : pluginName(group.plugin)}
                        workspace={ws().slug}
                        workspaceName={ws().name}
                        inheritedApproval={general()?.approvalMode ?? DEFAULT_APPROVAL}
                        generalEffort={general()?.unavailable ? null : (general()?.effort ?? null)}
                        sharedTier={sharedTiers().some((shared) => shared.text === tierWarning(choices.options, defaultOf(agent.name)?.tier))}
                        onSaved={replace}
                      />
                    )}
                  </For>
                </fieldset>
              )}
            </For>
          </Match>
        </Switch>
      </section>
    </div>
  );
}

/** A group's name: Papote, This workspace, or the plugin's name. */
function groupName(group: AgentGroup, pluginName: (id: string) => string): string {
  if (group.plugin !== null) return pluginName(group.plugin);
  return group.key === "papote" ? at("group.papote") : at("group.workspace");
}

/** The group's head: its name, then what it holds (Papote's own, the folder, the plugin's prefix). */
function GroupHead(props: { group: AgentGroup; name: string }) {
  return (
    <div class={AG_GROUP}>
      <span class={AG_GNAME}>{props.name}</span>
      <Switch>
        <Match when={props.group.plugin}>
          {(id) => <span class={AG_GNOTE}>{at("group.plugin.note", { plugin: id() })}</span>}
        </Match>
        <Match when={props.group.key === "papote"}>
          <span class={AG_GNOTE}>{at("group.papote.note")}</span>
        </Match>
        <Match when={true}>
          <span class={AG_PATH}>{at("group.workspace.folder")}</span>
        </Match>
      </Switch>
    </div>
  );
}
