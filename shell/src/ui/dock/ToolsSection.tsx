// The agent chip panel's Tools entry, under Approval (wiki: Conversations and agents › Tools of a
// conversation): `Tools · 2 changed`, opening the tools the conversation has, grouped by plugin,
// with Remove, and the workspace's tools it lacks, with Add (disabled, with why, where the level
// denies calls of one). "Also in the agent's file" is offered only where that file can be written.
// An open conversation's only: not part of PAME, so not in the New-conversation form.

import type { Conversation } from "@bindings/Conversation";
import type { ConversationTools } from "@bindings/ConversationTools";
import type { ToolEntry } from "@bindings/ToolEntry";
import { For, Show, createEffect, createSignal, on } from "solid-js";
import { agentsOf } from "../../state/choices";
import { connection, messageOf } from "../../state/client";
import {
  FILE_WARNING,
  actionFor,
  appliesLine,
  changeTool,
  listTools,
  originLine,
  toolGroups,
  toolsEntryLabel,
  type ToolsCalls,
  type ToolsScope,
} from "../../state/conversationTools";
import { levelName } from "../../state/levels";
import { agentLabel } from "../../state/pame";
import { Button, Segmented, TextField } from "../lib";
import { cx } from "../lib/native";
import { FORM_ERROR } from "../look";
import * as L from "./look";
import { InvestigateError } from "../InvestigateButton";

const calls: ToolsCalls = {
  list: (conversation) => connection.request("conversation.tools", { conversation }),
  set: (params) => connection.request("conversation.setTools", params),
};

const SCOPES = [
  { value: "conversation", label: "For this conversation" },
  { value: "file", label: "Also in the agent's file" },
];

const ROW = "flex items-start gap-2 px-2 py-1";
const NAME = "min-inline-0 flex-1";
const TOOL = "block truncate font-mono text-xs";
const LINE = "block truncate text-xs text-muted";
const SIZE = "flex-none rounded-pill bg-surface-2 px-[0.4rem] text-[0.7rem] text-muted";
const OWNER = "m-0 px-2 pbs-1 text-[0.7rem] font-bold uppercase tracking-wide text-muted";
const GROUP = "m-0 px-2 pbs-2 text-xs font-bold";
const LIST = "max-bs-[22rem] overflow-y-auto";

export function ToolsSection(props: { id: string; conversation: Conversation }) {
  const [open, setOpen] = createSignal(false);
  return (
    <div class={L.PP_SEC_NEXT} data-pp="tools">
      <Button
        emphasis="low"
        class={L.PP_BUTTON}
        icon={open() ? "chevron-down" : "chevron-right"}
        aria-expanded={open()}
        aria-controls={`${props.id}-tools`}
        data-action="tools-toggle"
        onPress={() => setOpen(!open())}
      >
        <span data-tools-label>{toolsEntryLabel(props.conversation.toolChanges)}</span>
      </Button>
      <Show when={open()}>
        <ToolsList id={`${props.id}-tools`} conversation={props.conversation} />
      </Show>
    </div>
  );
}

function ToolsList(props: { id: string; conversation: Conversation }) {
  const [view, setView] = createSignal<ConversationTools | null>(null);
  const [error, setError] = createSignal<string | null>(null);
  const [busy, setBusy] = createSignal(false);
  const [query, setQuery] = createSignal("");
  const [scope, setScope] = createSignal<ToolsScope>("conversation");
  const conv = () => props.conversation;
  const level = () => levelName(conv().approvalMode);
  const ended = () => conv().state === "ended";
  const name = (agent: string) => agentLabel(agent, agentsOf(conv().workspace));
  // Listed when opened, and again when the agent changes or a change made elsewhere (an agent's request) reaches the conversation.
  createEffect(on(() => [conv().id, conv().agent, conv().toolChanges?.length ?? 0] as const, ([id]) => {
    void listTools(calls, id, messageOf).then((o) => {
      if (o.kind === "done") { setView(o.view); setError(null); } else setError(o.error);
    });
  }));
  const press = async (tool: string, action: "add" | "remove") => {
    const v = view();
    if (v === null || busy()) return;
    setBusy(true);
    setError(null);
    const o = await changeTool(calls, v, conv().id, tool, action, v.fileWritable ? scope() : "conversation", level(), messageOf);
    if (o.kind === "done") setView(o.view); else setError(o.error);
    setBusy(false);
  };
  const row = (entry: ToolEntry, offered: boolean) => {
    const act = () => actionFor(entry, offered, level());
    const why = () => { const a = act(); return a.kind === "denied" ? a.why : null; };
    return (
      <li class={ROW} data-tool={entry.name} data-tool-call={entry.call}>
        <span class={NAME} title={entry.description}>
          <code class={TOOL}>{entry.name}</code>
          <span class={LINE}>{offered ? originLine(entry, name) : entry.description}</span>
          <Show when={why()}>{(w) => <span class={cx(LINE, "whitespace-normal")} data-tool-why>{w()}</span>}</Show>
        </span>
        <span class={SIZE} title={`Size: ${entry.size}`}>{entry.size}</span>
        <Show when={act().kind !== "none"}>
          <Button
            data-action={offered ? "tool-remove" : "tool-add"}
            disabled={busy() || ended() || act().kind === "denied" || conv().workspace === null}
            label={`${offered ? "Remove" : "Add"} ${entry.name}`}
            onPress={() => void press(entry.name, offered ? "remove" : "add")}
          >
            {offered ? "Remove" : "Add"}
          </Button>
        </Show>
      </li>
    );
  };
  const groups = (entries: readonly ToolEntry[], offered: boolean) => (
    <For each={toolGroups(entries, query())}>
      {(g) => (
        <>
          <li><p class={OWNER}>{g.owner}</p></li>
          <For each={g.tools}>{(e) => row(e, offered)}</For>
        </>
      )}
    </For>
  );
  return (
    <div id={props.id} class="flex flex-col gap-1" aria-busy={busy()} data-tools-list>
      <Show when={view()} fallback={<Show when={error() === null}><output class={L.PP_WHY}>Listing the tools…</output></Show>}>
        {(v) => (
          <>
            <p class={L.PP_WHY} data-tools-applies={v().applies}>{appliesLine(v().applies)}</p>
            <Show when={ended()}><p class={L.PP_WHY}>This conversation has ended: its tools no longer change.</p></Show>
            <Show when={conv().workspace === null}><p class={L.PP_WHY}>Outside a workspace, a conversation keeps the tools it has.</p></Show>
            <Show when={v().fileWritable}>
              <Segmented
                class={L.PP_SEGMENTED}
                label="Where a change goes"
                data-tools-scope
                value={scope()}
                options={SCOPES}
                disabled={busy()}
                onChange={(s) => setScope(s === "file" ? "file" : "conversation")}
              />
              <Show when={scope() === "file"}><p class={L.PP_WHY} data-tools-file-warning>{FILE_WARNING}</p></Show>
            </Show>
            <div class="mx-2">
              <TextField search label="Find a tool" labelHidden placeholder="Find a tool" value={query()} onInput={(q) => setQuery(q)} />
            </div>
            <div class={LIST}>
              <p class={GROUP}>In this conversation ({v().offered.length})</p>
              <ul class="m-0 list-none p-0" data-tools-group="offered">{groups(v().offered, true)}</ul>
              <p class={GROUP}>Not in this conversation ({v().notOffered.length})</p>
              <Show when={v().notOffered.length > 0} fallback={<p class={L.PP_WHY}>Nothing more to add here.</p>}>
                <ul class="m-0 list-none p-0" data-tools-group="not-offered">{groups(v().notOffered, false)}</ul>
              </Show>
            </div>
          </>
        )}
      </Show>
      <Show when={error()}>{(m) => <><p class={cx(FORM_ERROR, L.PP_ERROR)} role="alert" data-tools-error>{m()}</p><InvestigateError class={L.PP_INVESTIGATE} surface="conversation-panel" area="Tools section" message={m()} details={{ Conversation: props.conversation.id }} /></>}</Show>
    </div>
  );
}
