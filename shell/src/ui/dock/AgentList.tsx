// The agent chip panel's agents (AgentPanel.tsx). Past 8 of them a filter stands above, matching
// their label and id whatever the case and accents; Escape in a filled filter empties it before a
// second one closes the panel, which forgets it. The chosen agent stays listed whatever the filter.
// The list scrolls past about 8 rows, so Provider and Model below stay in reach.

import { Show, createSignal, type JSX } from "solid-js";
import { foldText } from "../../state/conversationQuery";
import { pm } from "../../state/pameStrings";
import { Listbox, TextField, type FullChoice } from "../lib";
import * as L from "./look";

/** Past this many agents, the filter stands above them. */
export const FILTER_FROM = 8;

/** Whether an agent's label or id holds `query`, folded. */
export function agentMatches(agent: FullChoice, query: string): boolean {
  return foldText(`${agent.label}\n${agent.value}`).includes(foldText(query.trim()));
}

export function AgentList(props: {
  labelledBy: string;
  value: string;
  options: readonly FullChoice[];
  disabled: boolean;
  lead: (option: FullChoice) => JSX.Element;
  onChange: (agent: string) => void;
}) {
  const [query, setQuery] = createSignal("");
  const shown = () => props.options.filter((a) => a.value === props.value || agentMatches(a, query()));
  const none = () => !props.options.some((a) => agentMatches(a, query()));
  return (
    <>
      <Show when={props.options.length > FILTER_FROM}>
        <TextField
          class={L.PP_FILTER}
          search
          label={pm("agents.filter")}
          labelHidden
          placeholder={pm("agents.filter")}
          value={query()}
          data-pp-filter=""
          // overlay.ts's OWN_ESCAPE: the panel leaves this Escape to the field.
          data-own-escape={query() === "" ? "false" : "true"}
          onInput={setQuery}
          onKeyDown={(e) => {
            if (e.key !== "Escape" || query() === "") return;
            e.preventDefault();
            setQuery("");
          }}
        />
      </Show>
      <Listbox
        aria-labelledby={props.labelledBy}
        data-pp-choices="agent"
        class={L.PP_AGENTS}
        value={props.value}
        options={shown()}
        disabled={props.disabled}
        lead={props.lead}
        onChange={props.onChange}
      />
      <Show when={none()}><p class={L.PP_WHY} role="status" data-pp="no-agent">{pm("agents.none")}</p></Show>
    </>
  );
}
