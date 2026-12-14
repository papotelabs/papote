// The conversation header's working-folder chip (mockup git-worktrees page 5; wiki: Conversations
// and agents › Worktrees): the label its filler gave the folder (Git's `worktree <branch>`), shown
// once the folder is made. Pressing it opens a popover with the filler's `details` (Markdown,
// drawn as a plugin's: no HTML), or the folder's path when it gave none.

import type { WorkingFolder } from "@bindings/WorkingFolder";
import { Show, createSignal } from "solid-js";
import { cvt } from "../../state/conversationStrings";
import { Chip, Code, Popover } from "../lib";
import { useGrantCodeCopy } from "../plugins/RemoteCopy";
import { MarkdownView } from "../settings/MarkdownView";

/** `workspace`: the conversation's, where the filler's grant lets the code of its details be copied. */
export function WorkingFolderChip(props: { folder: WorkingFolder; panelId: string; workspace: string | null }) {
  const [open, setOpen] = createSignal(false);
  // The filler plugin wrote the details: copied only through its grant.
  const copyCode = useGrantCodeCopy(() => ({ workspace: props.workspace, plugin: props.folder.plugin }));
  const [chip, setChip] = createSignal<HTMLElement>();
  return (
    <>
      <Chip
        ref={setChip}
        icon="folder-git-2"
        mono
        selected={open()}
        label={props.folder.label}
        title={cvt("folderChip.title", { path: props.folder.path })}
        aria-controls={props.panelId}
        data-action="working-folder-chip"
        onPress={() => setOpen(!open())}
      />
      <Popover open={open()} anchor={chip()} placement="bottom-start" label={cvt("folderChip.details")} id={props.panelId} width={22} onClose={() => setOpen(false)}>
        <div class="flex flex-col gap-1 p-2 text-sm" data-working-folder-details="">
          <Show
            when={props.folder.details}
            fallback={<p class="m-0">{cvt("folderChip.folder")} <Code>{props.folder.path}</Code></p>}
          >
            {(details) => <MarkdownView text={details()} plugin={props.folder.plugin} look="notes" copyCode={copyCode()} />}
          </Show>
        </div>
      </Popover>
    </>
  );
}
