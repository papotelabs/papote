// The robot's popover body (AgentsMenu.tsx): the scope toggle (This workspace, All workspaces; none
// outside a workspace, where every workspace shows), then the conversations in two groups, Needs
// you and Working, one link per conversation: its state's mark, its title (whole, wrapped), and
// under it its workspace when every workspace shows. A working one that waits for a free process
// place says so under its title, its mark still. A press opens the conversation. Also the loading,
// error, not connected and empty states.

import type { Conversation } from "@bindings/Conversation";
import { For, Match, Show, Switch, createMemo } from "solid-js";
import type { AgentsGroups, AgentsScope } from "../../state/agentsMenu";
import { agt } from "../../state/agentsStrings";
import { titleOrUntitled } from "../../state/conversationStrings";
import { PLACE_LABEL, STATE_LABEL, waitsForPlace } from "../../state/format";
import { Loader } from "../brand/Loader";
import { InvestigateError } from "../InvestigateButton";
import { Chip, Glyph } from "../lib";
import { FORM_ERROR } from "../look";
import * as L from "./agentsLook";
import { POP_DAY, POP_EMPTY, POP_EMPTY_ICO } from "./bellLook";

/** The two states the popover lists. */
type Listed = "needs-you" | "working";

/** A row in the popover, for the keys and the tests. */
export const AGENT_ROWS = "a[data-conversation]";

export interface AgentsListProps {
  groups: AgentsGroups;
  /** The workspace on screen; null outside any: no toggle, every workspace shows. */
  workspace: string | null;
  /** A workspace's name by its slug. */
  workspaceName: (slug: string) => string;
  /** The scope in force. */
  scope: AgentsScope;
  onScope: (scope: AgentsScope) => void;
  /** The headers' topic: loading until its first snapshot, or why it failed. */
  status: "loading" | "ready" | "error";
  error: string | null;
  /** Whether the backend is connected: when not, the headers shown may be out of date. */
  connected: boolean;
  hrefOf: (c: Conversation) => string;
  /** A row was pressed. */
  onOpen: (e: MouseEvent, href: string) => void;
}

const sameIds = (a: readonly string[], b: readonly string[]) => a.length === b.length && a.every((id, i) => id === b[i]);

/** ↓ and ↑ move among the popover's rows, around its ends; Home and End reach the first and last. */
export function rowKeys(e: KeyboardEvent & { currentTarget: HTMLElement }): void {
  const rows = [...e.currentTarget.querySelectorAll<HTMLElement>(AGENT_ROWS)];
  if (rows.length === 0) return;
  const at = rows.indexOf(document.activeElement as HTMLElement);
  let to: number;
  switch (e.key) {
    case "ArrowDown":
      to = at + 1;
      break;
    case "ArrowUp":
      to = at < 0 ? -1 : at - 1;
      break;
    case "Home":
      to = 0;
      break;
    case "End":
      to = -1;
      break;
    default:
      return;
  }
  e.preventDefault();
  rows[(to + rows.length) % rows.length]?.focus();
}

export function AgentsList(props: AgentsListProps) {
  const none = () => props.groups.needsYou.length === 0 && props.groups.working.length === 0;
  const where = (c: Conversation): string | null => {
    if (props.scope !== "all") return null;
    return c.workspace === null ? agt("outside") : props.workspaceName(c.workspace);
  };
  const failure = () => agt("error", { error: props.error ?? "" });
  return (
    <>
      <Show when={props.workspace !== null}>
        <fieldset class={L.SCOPE} aria-label={agt("scope")}>
          <Chip selected={props.scope === "workspace"} onPress={() => { props.onScope("workspace"); }} data-scope="workspace">{agt("scope.workspace")}</Chip>
          <Chip selected={props.scope === "all"} onPress={() => { props.onScope("all"); }} data-scope="all">{agt("scope.all")}</Chip>
        </fieldset>
      </Show>
      <Show when={!props.connected}>
        <p class={L.NOTE} data-part="agents-offline">{agt("offline")}</p>
      </Show>
      <Switch>
        <Match when={props.status === "loading"}>
          <output class="flex items-center gap-2 p-4 text-sm text-muted" data-part="agents-loading"><Loader size={16} decorative /> {agt("loading")}</output>
        </Match>
        <Match when={props.status === "error"}>
          <div class="flex flex-col items-start gap-2 p-4" role="alert" data-part="agents-error">
            <p class={FORM_ERROR}>{failure()}</p>
            <InvestigateError surface="conversation-panel" area="Agents popover (top bar)" message={failure()} />
          </div>
        </Match>
        <Match when={none()}>
          <div class={POP_EMPTY} data-part="agents-empty">
            <span class={POP_EMPTY_ICO}><Glyph name="bot" /></span>
            <b>{agt("empty.title")}</b>
            <p>
              <Show when={props.scope === "workspace" && props.workspace} fallback={agt("empty.all")}>
                {(slug) => <>{agt("empty.workspace", { workspace: props.workspaceName(slug()) })}</>}
              </Show>
            </p>
          </div>
        </Match>
        <Match when={true}>
          <Group state="needs-you" rows={props.groups.needsYou} where={where} hrefOf={props.hrefOf} onOpen={props.onOpen} />
          <Group state="working" rows={props.groups.working} where={where} hrefOf={props.hrefOf} onOpen={props.onOpen} />
        </Match>
      </Switch>
    </>
  );
}

/** One state's conversations under its heading and count; a line when it has none. */
function Group(props: {
  state: Listed;
  rows: readonly Conversation[];
  where: (c: Conversation) => string | null;
  hrefOf: (c: Conversation) => string;
  onOpen: (e: MouseEvent, href: string) => void;
}) {
  // Rows are kept by id: a header that changes while its turn runs (its cost, its time) is the same row.
  const ids = createMemo(() => props.rows.map((c) => c.id), [], { equals: sameIds });
  const byId = (id: string) => props.rows.find((c) => c.id === id);
  const headId = () => `agents-group-${props.state}`;
  return (
    <section aria-labelledby={headId()} data-group={props.state}>
      <h4 class={POP_DAY} id={headId()}>{agt(`group.${props.state}`, { count: props.rows.length })}</h4>
      <Show when={props.rows.length > 0} fallback={<p class={L.GROUP_NONE} data-part="agents-none">{agt(`none.${props.state}`)}</p>}>
        <ul class={L.ROWS}>
          <For each={ids()}>
            {(id) => (
              <Show when={byId(id)}>
                {(c) => <Row conversation={c()} state={props.state} where={props.where(c())} href={props.hrefOf(c())} onOpen={props.onOpen} />}
              </Show>
            )}
          </For>
        </ul>
      </Show>
    </section>
  );
}

function Row(props: { conversation: Conversation; state: Listed; where: string | null; href: string; onOpen: (e: MouseEvent, href: string) => void }) {
  /** In the Working group, it waits for a free process place: its own mark, still, and the words that say so. */
  const waits = () => props.state === "working" && waitsForPlace(props.conversation);
  return (
    <li class={L.ROW_ITEM}>
      <a
        class={L.ROW}
        href={props.href}
        data-conversation={props.conversation.id}
        data-state={props.state}
        data-waiting={waits() ? "place" : undefined}
        onClick={(e) => { props.onOpen(e, props.href); }}
      >
        <span class={L.ROW_MARK[props.state]} aria-hidden="true">
          <Show when={waits()} fallback={<span class={props.state === "working" ? L.ROW_SPIN : undefined}>{STATE_LABEL[props.state].mark}</span>}>
            <span>{PLACE_LABEL.mark}</span>
          </Show>
        </span>
        <span class={L.ROW_TEXT}>
          <span class={L.ROW_TITLE} title={titleOrUntitled(props.conversation.title)}>{titleOrUntitled(props.conversation.title)}</span>
          {" "}
          <Show when={waits()}><span class={L.ROW_NOTE} data-part="agents-waiting">{PLACE_LABEL.text}</span>{" "}</Show>
          <Show when={props.where}>{(w) => <span class={L.ROW_WORKSPACE}>{w()}</span>}</Show>
        </span>
      </a>
    </li>
  );
}
