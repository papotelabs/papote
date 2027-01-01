// One list of the agent chip's panel (mockup: pame/Proposal 6): a column of the wide panel (its
// name and search in a head, the list scrolling under it, a line at its end), or a step of the
// narrow one (the back arrow, the name, the search, the list, the line). The head and the line stay
// put; only the list scrolls.

import { Show, type JSX } from "solid-js";
import type { PanelLayout } from "../../state/agentPanel";
import { pm } from "../../state/pameStrings";
import { IconButton } from "../lib";
import * as P from "./agentPanelLook";

export function PanelColumn(props: {
  layout: PanelLayout;
  /** The id of its name, which labels its list. */
  labelId: string;
  label: string;
  /** `data-pp`: agent, provider, model. */
  pp: string;
  /** Its search field, when it has one. */
  search?: JSX.Element;
  /** Narrow: drawn at the head's end (the Model step's provider). */
  headEnd?: JSX.Element;
  /** Narrow: the back arrow's press (Escape does the same, AgentChip.tsx). */
  onBack?: () => void;
  /** Under the list, outside what scrolls. */
  end?: JSX.Element;
  children: JSX.Element;
}) {
  return (
    <Show
      when={props.layout === "narrow"}
      fallback={
        <div class={P.COL} data-pp={props.pp}>
          <div class={P.COL_HEAD}>
            <span id={props.labelId}>{props.label}</span>
            <Show when={props.search}>{(s) => <div class={P.COL_SEARCH}>{s()}</div>}</Show>
          </div>
          <div class={P.LIST}>{props.children}</div>
          {props.end}
        </div>
      }
    >
      <div class="flex min-block-0 flex-1 flex-col" data-pp={props.pp} data-pp-step={props.pp}>
        <div class={P.STEP_HEAD}>
          <IconButton icon="arrow-left" label={pm("panel.back")} data-pp-back="" onPress={() => { props.onBack?.(); }} />
          <h3 class={P.STEP_TITLE} id={props.labelId}>{props.label}</h3>
          {props.headEnd}
        </div>
        <Show when={props.search}>{(s) => <div class={P.STEP_SEARCH}>{s()}</div>}</Show>
        <div class={P.STEP_LIST}>{props.children}</div>
        {props.end}
      </div>
    </Show>
  );
}
