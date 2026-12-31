// The agent chip panel's Provider and Model columns, or its narrow Provider and Model steps
// (AgentPanel.tsx; mockup: pame/Proposal 6). Provider: those set up, as rows; then one line for the
// others, "5 not set up", whose tooltip and accessible description say why each one is, and a link
// to set them up. Model: the chosen provider's models only, a search past eight; the current model
// first and greyed when the provider no longer offers it; the plan's usage under the list.

import type { ChoiceOptions } from "@bindings/ChoiceOptions";
import type { PlanUsage } from "@bindings/PlanUsage";
import { For, Show, createSignal } from "solid-js";
import { MODEL_FILTER_FROM, modelRows, unusableLines, type PanelLayout } from "../../state/agentPanel";
import { modelOffered, providerDot, providerLabel, providerOf, type Pame } from "../../state/pame";
import { pm, pmCount } from "../../state/pameStrings";
import { providerRows, unusableRows } from "../../state/providerRows";
import { followLink, settingsHref } from "../../state/router";
import { Listbox, TextField } from "../lib";
import * as L from "./look";
import * as P from "./agentPanelLook";
import { PanelColumn } from "./PanelColumn";
import { PlanLine } from "./ProviderNotes";

export function ProviderColumn(props: {
  layout: PanelLayout;
  id: string;
  options: ChoiceOptions;
  value: Pame;
  disabled: boolean;
  onBack?: () => void;
  onChange: (provider: string) => void;
  /** The Set up link was followed: the chip closes. */
  onLeave: () => void;
}) {
  const unusable = () => unusableLines(unusableRows(props.options, providerRows.view));
  const href = () => settingsHref("agents/providers");
  const end = (
    <Show when={unusable().length > 0}>
      <div class={props.layout === "narrow" ? `${P.OFF} border-bs border-border` : P.OFF} data-pp="provider-unusable">
        <span class={P.OFF_TEXT} title={unusable().map((u) => u.text).join("\n")} aria-hidden="true">
          {pmCount("providers.notSetUp", unusable().length)}
        </span>
        <a
          class={P.OFF_LINK}
          href={href()}
          aria-label={pm("providers.setUpLabel")}
          aria-describedby={`${props.id}-unusable`}
          data-action="provider-setup"
          onClick={(e) => { followLink(e, href()); props.onLeave(); }}
        >
          {pm("providers.setUpLink")}
        </a>
        <ul class="sr-only" id={`${props.id}-unusable`}>
          <li>{pmCount("providers.notSetUp", unusable().length)}:</li>
          <For each={unusable()}>{(u) => <li data-unusable={u.id}>{u.text}</li>}</For>
        </ul>
      </div>
    </Show>
  );
  return (
    <PanelColumn layout={props.layout} labelId={`${props.id}-provider`} label={pm("panel.provider")} pp="provider" onBack={props.onBack} end={end}>
      <Listbox
        aria-labelledby={`${props.id}-provider`}
        data-pp-choices="provider"
        value={props.value.provider}
        options={props.options.providers.map((p) => ({ value: p.id, label: p.label, group: "set-up" }))}
        groups={[{ key: "set-up", label: pm("providers.setUp") }]}
        disabled={props.disabled}
        lead={(o) => <span class={L.provDot(providerDot(o.value))} aria-hidden="true" />}
        onChange={(provider) => { props.onChange(provider); }}
      />
    </PanelColumn>
  );
}

export function ModelColumn(props: {
  layout: PanelLayout;
  id: string;
  options: ChoiceOptions;
  value: Pame;
  disabled: boolean;
  /** The plan's usage on an outside agent (null: none reported yet); undefined where it does not apply. */
  plan?: PlanUsage | null;
  onBack?: () => void;
  onChange: (model: string) => void;
}) {
  const [query, setQuery] = createSignal("");
  const provider = () => providerOf(props.options, props.value.provider);
  const gone = () => !modelOffered(props.options, props.value);
  const all = () => modelRows(props.options, props.value, "");
  const rows = () => modelRows(props.options, props.value, query());
  // Drawn once and kept, so typing in it never draws it again (and takes its focus away).
  const field = (
    <TextField
      search
      label={pm("models.filter")}
      labelHidden
      placeholder={pm("models.filter")}
      value={query()}
      data-pp-filter="model"
      data-own-escape={query() === "" ? "false" : "true"}
      onInput={setQuery}
      onKeyDown={(e) => {
        if (e.key !== "Escape" || query() === "") return;
        e.preventDefault();
        setQuery("");
      }}
    />
  );
  const headEnd = (
    <span class={P.STEP_PROVIDER} data-pp="model-provider">
      <span class={L.provDot(providerDot(props.value.provider))} aria-hidden="true" />
      {providerLabel(props.options, props.value.provider)}
    </span>
  );
  const plan = (
    <Show when={props.plan !== undefined}>
      <div class={P.PLAN}><PlanLine plan={props.plan ?? null} /></div>
    </Show>
  );
  /** A search that leaves none but the current model, which is always kept. */
  const none = () => query().trim() !== "" && !rows().some((r) => r.value !== props.value.model);
  return (
    <PanelColumn
      layout={props.layout}
      labelId={`${props.id}-model`}
      label={pm("panel.model")}
      pp="model"
      search={all().length > MODEL_FILTER_FROM ? field : undefined}
      headEnd={headEnd}
      onBack={props.onBack}
      end={plan}
    >
      <Show when={provider() || gone()} fallback={<p class={P.LINE}>{pm("models.providerGone")}</p>}>
        <div class={P.GROUP} data-pp="model-count">{pmCount("models.count", provider()?.models.length ?? 0)}</div>
        <Listbox
          aria-labelledby={`${props.id}-model`}
          data-pp-choices="model"
          value={props.value.model}
          options={rows()}
          disabled={props.disabled}
          onChange={(model) => { if (model !== props.value.model) props.onChange(model); }}
        />
        <Show when={none()}><p class={P.LINE} role="status" data-pp="no-model">{pm("models.none")}</p></Show>
      </Show>
      <Show when={gone() && provider()}><p class={P.LINE}>{pm("models.gone")}</p></Show>
    </PanelColumn>
  );
}
