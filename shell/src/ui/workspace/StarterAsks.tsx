// What each starter plugin ticked in the New workspace dialog asks for, before anything is created
// (state/newWorkspaceFlow.ts, step 2), drawn by the Marketplace's own GrantList as its Add dialog
// draws a plan (ui/settings/PluginChangeDialog.tsx): every requested item with its size and a
// checkbox, the optional ones unticked, and the sentence on what ticking grants. Also step 3's
// ask of a plugin whose request changed, to confirm again.

import { For } from "solid-js";
import type { Declined } from "../../state/requests";
import type { Asked } from "../../state/starterAdd";
import { backendOf, programFlagsOf } from "../../state/sandboxLines";
import { hostFlagsOf } from "../../state/hostLines";
import { unusableList } from "../../state/unusable";
import { GrantList } from "../plugins/GrantList";
import { BADGE_NON } from "../settings/look";

/** One plugin's ask, its items untickable. */
export function AskedGrants(props: { asked: Asked; declined: Declined; onToggle: (plugin: string, item: string, ticked: boolean) => void }) {
  return (
    <GrantList
      plugin={props.asked.id}
      name={props.asked.name}
      permissions={props.asked.permissions}
      unusable={unusableList(props.asked.unusableHere)}
      backend={backendOf(props.asked.backend)}
      ui={props.asked.ui}
      programFlags={programFlagsOf(props.asked.programFlags)}
      hostFlags={hostFlagsOf(props.asked.hostFlags)}
      requests={props.asked.requests}
      tools={props.asked.tools}
      declined={props.declined[props.asked.id] ?? []}
      onToggle={(item, ticked) => { props.onToggle(props.asked.id, item, ticked); }}
      title={<>{props.asked.name} <span class={BADGE_NON}>{props.asked.version}</span></>}
    />
  );
}

/** Every ticked starter's ask, in order. */
export function StarterAsks(props: { asked: readonly Asked[]; declined: Declined; onToggle: (plugin: string, item: string, ticked: boolean) => void }) {
  return (
    <div class="flex flex-col gap-2" data-part="starter-asks" data-plan={props.asked.map((a) => a.id).join(" ")}>
      <For each={props.asked}>{(a) => <AskedGrants asked={a} declined={props.declined} onToggle={props.onToggle} />}</For>
    </div>
  );
}
