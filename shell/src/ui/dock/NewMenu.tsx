// The conversation list's ＋ New, split (wiki: Prepared conversations › Screens › 1A): the ＋ part
// keeps its meaning (the new-conversation form); the ▾ part opens the prepared conversations whose
// places include the New menu, each saying whether it asks for something or opens in the composer,
// and "Manage…", which goes to Settings. Absent ▾ when the workspace has no preset at this place
// (or the person switched the part off in Settings), and on Home, which has no workspace.

import { For, Show, createMemo, createSignal } from "solid-js";
import { usePlugins, workFacts } from "../../state/plugins";
import { NEW_MENU_PLACE, presetsAt, setupSummary, type PresetItem } from "../../state/preparedMenu";
import { usePresets, wandHiddenAt } from "../../state/preparedPresets";
import { runPreset } from "../../state/preparedStart";
import { prt } from "../../state/preparedStrings";
import { navigate, settingsHref } from "../../state/router";
import { Button, IconButton, Menu, MenuDivider, MenuGroup, MenuItem } from "../lib";

/** What a New-menu entry says it does: its agent, and how many things it asks or that it opens in the composer. */
export function newMenuDetail(item: PresetItem): string {
  const { preset } = item;
  const count = preset.inputs.length;
  let how = prt("newmenu.composer");
  if (preset.needsDialog) how = count === 0 ? prt("newmenu.dialog") : count === 1 ? prt("newmenu.asks.one") : prt("newmenu.asks", { count });
  return [setupSummary(preset.choice).split(" · ")[0] ?? "", how].filter((s) => s !== "").join(" · ");
}

export function NewMenu(props: { workspace: string | null; onNew: () => void }) {
  const plugins = usePlugins(() => props.workspace);
  const presets = usePresets(() => props.workspace);
  const [open, setOpen] = createSignal(false);
  const [anchor, setAnchor] = createSignal<HTMLElement>();
  const items = createMemo(() => {
    const workspace = props.workspace;
    if (workspace === null) return [];
    const data = plugins().data;
    return presetsAt(presets(), data, { workspace, place: NEW_MENU_PLACE, context: {}, file: workFacts(data).file });
  });
  const shown = () => props.workspace !== null && items().length > 0 && !wandHiddenAt(props.workspace, NEW_MENU_PLACE);
  const run = (item: PresetItem) => {
    const workspace = props.workspace;
    if (workspace !== null) void runPreset({ workspace, context: {} }, item);
  };
  const manage = () => {
    const workspace = props.workspace;
    if (workspace !== null) navigate(settingsHref("workspace/prepared-conversations", workspace));
  };
  return (
    <fieldset class="m-0 inline-flex min-inline-0 flex-none items-stretch border-0 p-0" aria-label={prt("newmenu.label")} data-part="new-menu">
      <Button tone="primary" class={shown() ? "rounded-e-none" : undefined} data-action="new-conversation" onPress={() => { props.onNew(); }}>
        ＋ New
      </Button>
      <Show when={shown()}>
        <IconButton
          icon="chevron-down"
          label={prt("newmenu.label")}
          tone="primary"
          size="small"
          ref={setAnchor}
          class="rounded-s-none border-border-strong"
          aria-haspopup="menu"
          data-action="new-menu"
          onPress={() => { setOpen(!open()); }}
        />
        <Menu open={open()} anchor={anchor()} label={prt("newmenu.label")} onClose={() => { setOpen(false); }}>
          <MenuGroup label={prt("newmenu.head")}>
            <For each={items()}>
              {(item) => (
                <MenuItem
                  label={item.preset.title}
                  icon={item.icon}
                  detail={item.missing.length > 0 ? prt("needs", { facts: item.missing.join(", ") }) : newMenuDetail(item)}
                  disabled={item.missing.length > 0}
                  data-menu-item={item.id}
                  onSelect={() => { run(item); }}
                />
              )}
            </For>
          </MenuGroup>
          <MenuDivider />
          <MenuItem label={prt("newmenu.manage")} icon="settings" data-menu-item="prepared.manage" onSelect={manage} />
        </Menu>
      </Show>
    </fieldset>
  );
}
