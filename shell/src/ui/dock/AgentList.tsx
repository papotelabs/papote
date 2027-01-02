// The agent chip panel's Agent column, or its narrow Agent step (AgentPanel.tsx; mockup:
// pame/Proposal 6): a search, then Recently used (the last three chosen in this workspace, still
// offered) and every agent A to Z, one list the arrows cross. The search matches label and name
// whatever the case and accents; Escape in a filled search empties it before the next one goes back
// or closes the panel, which forgets it. The chosen agent stays listed whatever the search, checked
// on its Recently used row when it has one. Outside a workspace: the Assistant alone, greyed, and why.

import type { AgentOption } from "@bindings/AgentOption";
import { Show, createMemo, createSignal } from "solid-js";
import { agentOfRow, agentRows, type PanelLayout } from "../../state/agentPanel";
import { pm } from "../../state/pameStrings";
import { recentAgentsOf } from "../../state/recentAgents";
import { AgentAvatar } from "../brand/Avatar";
import { Listbox, TextField } from "../lib";
import * as P from "./agentPanelLook";
import { PanelColumn } from "./PanelColumn";

/** The groups' headings, drawn only when Recently used has a row. */
const HEADINGS = [
  { key: "recent", label: pm("agents.recent") },
  { key: "all", label: pm("agents.all") },
];

export function AgentList(props: {
  layout: PanelLayout;
  id: string;
  value: string;
  workspace: string | null;
  agents: readonly AgentOption[];
  outside: boolean;
  disabled: boolean;
  onBack?: () => void;
  onChange: (agent: string) => void;
}) {
  const [query, setQuery] = createSignal("");
  const listed = createMemo(() => agentRows(props.agents, recentAgentsOf(props.workspace), query(), props.value));
  const hasRecent = () => listed().rows.some((r) => r.group === "recent");
  const search = (
    <TextField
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
  );
  return (
    <PanelColumn
      layout={props.layout}
      labelId={`${props.id}-agent`}
      label={pm("panel.agent")}
      pp="agent"
      search={props.outside ? undefined : search}
      onBack={props.onBack}
    >
      <Listbox
        aria-labelledby={`${props.id}-agent`}
        data-pp-choices="agent"
        value={listed().selected}
        options={listed().rows.map((r) => ({ value: r.value, label: r.agent.label, group: r.group }))}
        groups={hasRecent() ? HEADINGS : []}
        disabled={props.outside || props.disabled}
        lead={(o) => <AgentAvatar name={agentOfRow(o.value)} workspace={props.workspace} size={16} />}
        onChange={(row) => { props.onChange(agentOfRow(row)); }}
      />
      <Show when={listed().none}><p class={P.LINE} role="status" data-pp="no-agent">{pm("agents.none")}</p></Show>
      <Show when={props.outside}><p class={P.LINE}>{pm("agents.outside")}</p></Show>
    </PanelColumn>
  );
}
