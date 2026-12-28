// The robot in the top bar, just before the bell: which conversations wait on the person and which
// work now. On it, one dot and no number (the bell and the pane bar hold the counts): red while any
// needs the person, else the working dot while any works; none when there is none. Its name says
// both counts. It opens a dropdown under it, the bell's (a
// sheet the bar's width on a phone): the head with Close, then the list (AgentsList.tsx) with its
// scope toggle. Escape or a press outside closes it and gives focus back to the robot; ↓ ↑ Home
// End move among its rows; a row pressed opens its conversation and closes it.
//
// It takes what it shows as props (Agents.tsx reads the topics): the counts and the list are of
// the scope in force.
//
// No slot: it lists Papote's own conversations and their states, as the conversation list does.

import type { Conversation } from "@bindings/Conversation";
import type { Workspace } from "@bindings/Workspace";
import { Show, createMemo } from "solid-js";
import { agentHref, agentsGroups, workspaceNameOf, type AgentsScope } from "../../state/agentsMenu";
import { agentsLabel, agt } from "../../state/agentsStrings";
import { currentAddress, followLink, framedWorkspace } from "../../state/router";
import { IconButton } from "../lib";
import { focusFirst, useOverlay } from "../lib/overlay";
import { AgentsList, rowKeys } from "./AgentsList";
import { AGENTS_DOT, AGENTS_NEED, HEAD_TITLE } from "./agentsLook";
import { BELL_ANCHOR, BELL_BUTTON, BELL_WRAP, POP, POP_BODY, POP_HEAD } from "./bellLook";

/** The dropdown's id, which the robot controls. */
export const AGENTS_POP_ID = "agents-pop";

export interface AgentsMenuProps {
  /** The workspace on screen; null outside any (Home, Settings): every workspace shows, with no toggle. */
  workspace: string | null;
  /** The workspaces, for their names. */
  workspaces: readonly Pick<Workspace, "slug" | "name">[];
  /** The scope in force (state/agentsMenu.ts's `scopeIn`). */
  scope: AgentsScope;
  onScope: (scope: AgentsScope) => void;
  /** The scope's headers, from their topic: its status, why it failed, and the headers once known. */
  status: "loading" | "ready" | "error";
  error: string | null;
  conversations: Readonly<Record<string, Conversation | null>> | undefined;
  /** Whether the backend is connected. */
  connected: boolean;
  open: boolean;
  onOpen: (open: boolean) => void;
}

export function AgentsMenu(props: AgentsMenuProps) {
  let button: HTMLButtonElement | undefined;
  let panel: HTMLElement | undefined;

  useOverlay({
    open: () => props.open,
    panel: () => panel,
    anchor: () => button,
    close: () => { props.onOpen(false); },
    focusIn: focusFirst,
  });

  const groups = createMemo(() => agentsGroups(props.conversations, props.scope, props.workspace));
  const need = () => groups().needsYou.length;
  const working = () => groups().working.length;
  const hrefOf = (c: Conversation) => agentHref(c, currentAddress(), framedWorkspace());
  const openRow = (e: MouseEvent, href: string) => {
    followLink(e, href);
    // A press the browser keeps for itself (a new tab, a new window) leaves the dropdown open.
    if (e.defaultPrevented) props.onOpen(false);
  };

  return (
    <div class={BELL_WRAP}>
      {/* The button with its count and dot, placed on it; the dropdown is placed on the wrapper. */}
      <span class={BELL_ANCHOR}>
        <IconButton
          ref={button}
          icon="bot"
          label={agentsLabel(need(), working())}
          class={BELL_BUTTON}
          id="agents"
          aria-haspopup="dialog"
          aria-expanded={props.open}
          aria-controls={props.open ? AGENTS_POP_ID : undefined}
          data-action="open-agents"
          data-needs-you={need()}
          data-working={working()}
          onPress={() => { props.onOpen(!props.open); }}
        />
        {/* One dot, no number (the bell and the pane bar count): the need tone while any waits, else the working one. */}
        <Show when={need() > 0}>
          <span class={AGENTS_NEED} aria-hidden="true" data-part="agents-need" />
        </Show>
        <Show when={need() === 0 && working() > 0}>
          <span class={AGENTS_DOT} aria-hidden="true" data-part="agents-working" />
        </Show>
      </span>
      <Show when={props.open}>
        <section ref={panel} class={POP} id={AGENTS_POP_ID} role="dialog" aria-label={agt("title")} data-overlay="" onKeyDown={rowKeys}>
          <div class={POP_HEAD}>
            <h3 class={HEAD_TITLE}>{agt("title")}</h3>
            <span class="flex-1" />
            <IconButton icon="x" label={agt("close")} data-action="agents-close" onPress={() => { props.onOpen(false); }} />
          </div>
          <div class={POP_BODY}>
            <AgentsList
              groups={groups()}
              workspace={props.workspace}
              workspaceName={(slug) => workspaceNameOf(slug, props.workspaces)}
              scope={props.scope}
              onScope={props.onScope}
              status={props.status}
              error={props.error}
              connected={props.connected}
              hrefOf={hrefOf}
              onOpen={openRow}
            />
          </div>
        </section>
      </Show>
    </div>
  );
}
