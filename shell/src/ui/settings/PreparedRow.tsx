// One preset of Settings › Prepared conversations (wiki: Prepared conversations › Screens › 4):
// its icon, name, a badge per place it shows at, "changed by you" and "hidden" marks, the template
// on one line, its setup, source and Variables (env in the warning tone, Papote, inputs, from
// `uses`); flagged under it when its setup names what the workspace lacks. On the
// right: the show/hide switch, Edit, and Delete (the person's own) or Reset (a plugin's they
// changed). A change of a preset whose plugin is gone is a dimmed row with Forget only.

import type { ChoiceOptions } from "@bindings/ChoiceOptions";
import type { ChoicePatch } from "@bindings/ChoicePatch";
import type { GonePreset } from "@bindings/GonePreset";
import type { PreparedPreset } from "@bindings/PreparedPreset";
import { For, Show } from "solid-js";
import { ASSISTANT, agentLabel, effortLabel, providerLabel, shownModel } from "../../state/pame";
import { listText } from "../../state/catalog";
import { OWN, WAND } from "../../state/preparedMenu";
import { missingText, placesOfPreset } from "../../state/preparedSettings";
import { pst, pstCount } from "../../state/preparedSettingsStrings";
import { Badge, Button, Glyph, IconButton, SwitchControl } from "../lib";
import {
  PC_ACTS, PC_BADGES, PC_FLAG, PC_ICO, PC_MAIN, PC_META, PC_MOD, PC_NAME, PC_PLACE, PC_ROW, PC_ROW_OFF, PC_TAG, PC_TPL,
} from "./preparedLook";

/** "Agent", then "Provider · Model · effort" as set; the workspace's defaults when nothing is. */
export function setupParts(choice: ChoicePatch | undefined, options: ChoiceOptions | null): { agent: string; run: string } {
  // No agent named: the conversation opens with the Assistant (pame.ts `defaults`), named as such.
  const agent = agentLabel(choice?.agent ?? ASSISTANT, options?.agents);
  const run: string[] = [];
  if (choice?.provider !== undefined) run.push(providerLabel(options, choice.provider));
  if (choice?.provider !== undefined && choice.model !== undefined) run.push(shownModel(options, { provider: choice.provider, model: choice.model }));
  else if (choice?.model !== undefined) run.push(choice.model);
  if (choice?.effort !== undefined && choice.effort !== null) run.push(effortLabel(choice.effort));
  return { agent, run: run.length === 0 ? pst("row.defaults") : run.join(" · ") };
}

/** The Variables badges: env (the person's own only, in the warning tone), Papote, inputs; none when it uses none. */
function Variables(props: { preset: PreparedPreset }) {
  const uses = () => props.preset.uses;
  const env = () => (props.preset.plugin === OWN ? uses().env : []);
  return (
    <Show when={env().length + uses().papote.length + uses().input.length > 0}>
      <span class={PC_BADGES} role="group" aria-label={pst("row.vars")} data-part="variables">
        <Show when={env().length > 0}>
          <Badge tone="warning" title={pst("row.vars.env.title", { names: listText(env()) })}>{pst("row.vars.env", { count: env().length })}</Badge>
        </Show>
        <Show when={uses().papote.length > 0}>
          <Badge title={pst("row.vars.papote.title", { names: listText(uses().papote) })}>{pst("row.vars.papote", { count: uses().papote.length })}</Badge>
        </Show>
        <Show when={uses().input.length > 0}>
          <Badge title={pst("row.vars.inputs.title", { names: listText(uses().input) })}>{pstCount("row.vars.inputs", uses().input.length)}</Badge>
        </Show>
      </span>
    </Show>
  );
}

export function PresetRow(props: {
  preset: PreparedPreset;
  /** The plugin's name; null for the person's own. */
  pluginName: string | null;
  /** A place in words (preparedSettingsPlaces.ts). */
  placeName: (place: string) => string;
  options: ChoiceOptions | null;
  busy: boolean;
  onShow: (shown: boolean) => void;
  onEdit: () => void;
  onDelete: () => void;
  onReset: () => void;
}) {
  const own = () => props.preset.plugin === OWN;
  const setup = () => setupParts(props.preset.choice, props.options);
  return (
    <div
      class={props.preset.hidden ? PC_ROW_OFF : PC_ROW}
      data-preset={props.preset.id}
      data-preset-hidden={props.preset.hidden ? "" : undefined}
      data-preset-flagged={props.preset.missing.length > 0 ? "" : undefined}
    >
      <span class={PC_ICO} aria-hidden="true"><Glyph name={props.preset.icon ?? WAND} /></span>
      <div class={PC_MAIN}>
        <div class={PC_NAME}>
          <b>{props.preset.title}</b>
          <span class={PC_BADGES} role="list" aria-label={pst("row.places")}>
            <For each={placesOfPreset(props.preset)}>
              {(place) => <span role="listitem" class={PC_PLACE} data-part="place" title={place}>{props.placeName(place)}</span>}
            </For>
          </span>
          <Show when={props.preset.edited}><span class={PC_MOD} data-part="edited">{pst("row.edited")}</span></Show>
          <Show when={props.preset.hidden}><span class={PC_TAG}>{pst("row.hidden")}</span></Show>
        </div>
        <span class={PC_TPL} title={props.preset.prompt}>{props.preset.prompt}</span>
        <div class={PC_META}>
          <span>{setup().agent}</span>
          <span>{setup().run}</span>
          <Show when={props.pluginName}>{(name) => <span class={PC_TAG}>{name()}</span>}</Show>
          <Variables preset={props.preset} />
        </div>
        <For each={props.preset.missing}>
          {(m) => <p class={PC_FLAG} data-preset-missing={m.field}><Glyph name="triangle-alert" /> {missingText(m)}</p>}
        </For>
      </div>
      <div class={PC_ACTS} data-part="acts">
        <SwitchControl
          label={pst("row.show", { title: props.preset.title })}
          labelHidden
          checked={!props.preset.hidden}
          disabled={props.busy}
          data-action="preset-show"
          onChange={props.onShow}
        />
        <Button label={pst("row.edit.aria", { title: props.preset.title })} disabled={props.busy} data-action="preset-edit" onPress={props.onEdit}>
          {pst("row.edit")}
        </Button>
        <Show when={own()}>
          <IconButton icon="trash-2" label={pst("row.delete", { title: props.preset.title })} disabled={props.busy} aria-haspopup="dialog" data-action="preset-delete" onPress={props.onDelete} />
        </Show>
        <Show when={!own() && props.preset.edited}>
          <Button
            emphasis="low"
            title={pst("row.reset.title", { plugin: props.pluginName ?? props.preset.plugin })}
            disabled={props.busy}
            data-action="preset-reset"
            onPress={props.onReset}
          >
            {pst("row.reset")}
          </Button>
        </Show>
      </div>
    </div>
  );
}

/** A change kept for a preset no plugin of the workspace ships now: dimmed, with Forget. */
export function GoneRow(props: { gone: GonePreset; busy: boolean; onForget: () => void }) {
  const plugin = () => props.gone.id.split(".")[0] ?? props.gone.id;
  return (
    <div class={PC_ROW_OFF} data-preset-gone={props.gone.id}>
      <span class={PC_ICO} aria-hidden="true"><Glyph name={props.gone.change.icon ?? WAND} /></span>
      <div class={PC_MAIN}>
        <div class={PC_NAME}>
          <b>{props.gone.change.title ?? props.gone.id}</b>
          <span class={PC_TAG}>{props.gone.id}</span>
        </div>
        <span class={PC_META}>{pst("row.gone", { plugin: plugin() })}</span>
      </div>
      <div class={PC_ACTS} data-part="acts">
        <IconButton icon="trash-2" label={pst("row.gone.delete", { id: props.gone.id })} disabled={props.busy} aria-haspopup="dialog" data-action="preset-forget" onPress={props.onForget} />
      </div>
    </div>
  );
}
