// The robot of the top bar (AgentsMenu.tsx) on the shell's state: the conversation headers of the
// scope in force, from the topic that holds them (`workspace/<slug>`, which the workspace's page
// holds too, or `conversations`, every workspace's), held while the bar lives so its count stays
// current; the scope the person chose (state/agentsMenu.ts), every workspace outside any. One
// dropdown under the bar's end at a time: opening the bell closes this one, and this one the bell.

import { createEffect, createSignal } from "solid-js";
import { agentsScope, agentsTopic, chooseAgentsScope, scopeIn, type AgentsSnapshot } from "../../state/agentsMenu";
import { connection, useTopic, workspaces } from "../../state/client";
import { bellOpen, setBellOpen } from "../../state/notifications";
import { AgentsMenu } from "./AgentsMenu";

export function Agents(props: { workspace: string | null }) {
  const [open, setOpen] = createSignal(false);
  const scope = () => scopeIn(agentsScope(), props.workspace);
  const topic = useTopic<AgentsSnapshot>(() => agentsTopic(scope(), props.workspace));
  createEffect(() => {
    if (bellOpen()) setOpen(false);
  });
  const show = (next: boolean) => {
    if (next) setBellOpen(false);
    setOpen(next);
  };
  return (
    <AgentsMenu
      workspace={props.workspace}
      workspaces={workspaces.list}
      scope={scope()}
      onScope={chooseAgentsScope}
      status={topic().status}
      error={topic().error}
      conversations={topic().data?.conversations}
      connected={connection.status().kind === "ready"}
      open={open()}
      onOpen={show}
    />
  );
}
