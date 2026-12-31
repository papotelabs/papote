// The conversation list's split ＋ New button (wiki: Prepared conversations › Screens › 1A): the ＋
// part opens the New-conversation form, as before; the ▾ part opens the presets whose places
// include the New menu (ShellMenu.tsx's wand list at `new-menu`: icon, title, setup, how it starts,
// then Configure prepared conversations…). No ▾ part outside a workspace (Home's list), when no
// visible preset lists the place, or when Settings switched the place's button off.

import { Show, createMemo } from "solid-js";
import { usePlugins, workFacts } from "../../state/plugins";
import { NEW_MENU, presetsAt } from "../../state/preparedMenu";
import { usePresets, wandHiddenAt } from "../../state/preparedPresets";
import { prt } from "../../state/preparedStrings";
import { openShellMenu } from "../../state/shellMenu";
import { Button, IconButton } from "../lib";
import { belowOf } from "../plugins/remoteCtx";

export function NewButton(props: {
  /** The list's workspace; null on Home: no presets. */
  workspace: string | null;
  onNew: () => void;
}) {
  const plugins = usePlugins(() => props.workspace);
  const presets = usePresets(() => props.workspace);
  const offered = createMemo(() => {
    const workspace = props.workspace;
    if (workspace === null || wandHiddenAt(workspace, NEW_MENU)) return false;
    const data = plugins().data;
    return presetsAt(presets(), data, { workspace, place: NEW_MENU, context: {}, file: workFacts(data, workspace).file }).length > 0;
  });
  const openMenu = (e: MouseEvent & { currentTarget: HTMLButtonElement }) => {
    const workspace = props.workspace;
    if (workspace === null) return;
    openShellMenu({
      workspace,
      place: NEW_MENU,
      context: {},
      owner: null,
      at: belowOf(e.currentTarget),
      returnFocus: e.currentTarget,
      only: "prepared",
    });
  };
  return (
    <Show
      when={offered()}
      fallback={<Button tone="primary" data-action="new-conversation" onPress={() => { props.onNew(); }}>＋ New</Button>}
    >
      <span class="inline-flex flex-none items-stretch" role="group" aria-label="New conversation" data-part="new-split">
        <Button tone="primary" class="rounded-e-none" data-action="new-conversation" onPress={() => { props.onNew(); }}>＋ New</Button>
        <IconButton
          icon="chevron-down"
          label={prt("new.menu")}
          tone="primary"
          aria-haspopup="menu"
          class="rounded-s-none border-s border-s-border-strong"
          data-action="new-from-prepared"
          onPress={openMenu}
        />
      </span>
    </Show>
  );
}
