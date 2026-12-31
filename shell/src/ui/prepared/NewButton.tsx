// The conversation list's split ＋ New button (wiki: Prepared conversations › Screens › 1A): the ＋
// part opens the New-conversation form, as before; the ▾ part opens the presets whose places
// include the New menu (ShellMenu.tsx's wand list at `new-menu`: icon, title, setup, how it starts,
// then Configure prepared conversations…). The ▾ part shows in a workspace even when no preset
// lists the place, so the feature can be found: its menu then says so and offers Configure….
// No ▾ part outside a workspace (Home's list), or when Settings switched the place's button off.

import { Show } from "solid-js";
import { NEW_MENU } from "../../state/preparedMenu";
import { wandHiddenAt } from "../../state/preparedPresets";
import { prt } from "../../state/preparedStrings";
import { openShellMenu } from "../../state/shellMenu";
import { Button } from "../lib";
import { belowOf } from "../plugins/remoteCtx";

export function NewButton(props: {
  /** The list's workspace; null on Home: no presets. */
  workspace: string | null;
  onNew: () => void;
}) {
  const offered = () => {
    const workspace = props.workspace;
    return workspace !== null && !wandHiddenAt(workspace, NEW_MENU);
  };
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
        {/* A Button, not an IconButton: only a Button has the primary fill, so the two halves read as one. */}
        <Button
          icon="chevron-down"
          label={prt("new.menu")}
          title={prt("new.menu")}
          tone="primary"
          aria-haspopup="menu"
          class="rounded-s-none border-s-on-accent/30"
          data-action="new-from-prepared"
          onPress={openMenu}
        />
      </span>
    </Show>
  );
}
