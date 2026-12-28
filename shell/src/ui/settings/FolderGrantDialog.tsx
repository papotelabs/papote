// The confirmation a machine folder setting's save needs (state/folderSetting.ts): the item the
// plugin is granted (`files.write:c:/users/ben/repos`), its size, and what it lets the plugin do;
// Cancel leaves the setting unsaved, Grant and save resends it with `grant: true`.

import { Show } from "solid-js";
import type { FolderGrantAsk } from "../../state/folderSetting";
import { Button, Dialog, DialogFooter } from "../lib";
import { st } from "./pluginSettingsStrings";
import { SizeChip } from "./SizeChip";

export function FolderGrantDialog(props: { ask: FolderGrantAsk | null; plugin: string; workspace: string; onAnswer: (granted: boolean) => void }) {
  return (
    <Dialog open={props.ask !== null} size="small" title={st("grant.title", { plugin: props.plugin })} data-dialog="folder-grant" onClose={() => { props.onAnswer(false); }}>
      <Show when={props.ask}>
        {(ask) => (
          <>
            <p class="m-0 text-sm">{st("grant.lede", { plugin: props.plugin, workspace: props.workspace })}</p>
            <p class="m-0 flex flex-wrap items-center gap-2">
              <code class="font-mono text-sm [overflow-wrap:anywhere]" data-grant-item={ask().item}>{ask().item}</code>
              <SizeChip size={ask().size} />
            </p>
            <p class="m-0 text-sm">{st(ask().access === "write" ? "grant.write" : "grant.read", { plugin: props.plugin, folder: ask().folder })}</p>
            <p class="m-0 text-xs text-muted">{st("grant.later")}</p>
            <DialogFooter>
              <Button size="large" emphasis="low" data-action="folder-grant-cancel" onPress={() => { props.onAnswer(false); }}>{st("grant.cancel")}</Button>
              <Button size="large" tone="primary" data-action="folder-grant-confirm" onPress={() => { props.onAnswer(true); }}>{st("grant.confirm")}</Button>
            </DialogFooter>
          </>
        )}
      </Show>
    </Dialog>
  );
}
