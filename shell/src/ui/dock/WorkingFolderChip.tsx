// The conversation header's working-folder chip (mockup git-worktrees page 5; wiki: Conversations
// and agents › Worktrees): the label its filler gave the folder (Git's `worktree <branch>`), shown
// once the folder is made. Pressing it opens a popover with the filler's `details` (Markdown,
// drawn as a plugin's: no HTML), or the folder's path when it gave none. A folder the conversation
// does not own (state/sharedFolder.ts) says so under them (`note`), and in the chip's tooltip.

import type { WorkingFolder } from "@bindings/WorkingFolder";
import { Show, createSignal } from "solid-js";
import { cvt } from "../../state/conversationStrings";
import { Chip, Code, Popover } from "../lib";
import { useGrantCodeCopy } from "../plugins/RemoteCopy";
import { MarkdownView } from "../settings/MarkdownView";

export function WorkingFolderChip(props: {
  folder: WorkingFolder;
  panelId: string;
  /** The conversation's, where the filler's grant lets the code of its details be copied. */
  workspace: string | null;
  /** Whose the folder is, when it is not the conversation's own (`sharedFolderNote`); null or absent: its own. */
  note?: string | null;
}) {
  const [open, setOpen] = createSignal(false);
  // The filler plugin wrote the details: copied only through its grant.
  const copyCode = useGrantCodeCopy(() => ({ workspace: props.workspace, plugin: props.folder.plugin }));
  const [chip, setChip] = createSignal<HTMLElement>();
  const shared = () => (props.note ?? null) !== null;
  return (
    <>
      <Chip
        ref={setChip}
        icon="folder-git-2"
        mono
        selected={open()}
        label={props.folder.label}
        title={cvt(shared() ? "folderChip.sharedTitle" : "folderChip.title", { path: props.folder.path })}
        aria-controls={props.panelId}
        data-action="working-folder-chip"
        data-shared={shared() ? "" : undefined}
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
          <Show when={props.note}>
            {(note) => <p class="m-0 text-xs text-muted" data-working-folder-shared="">{note()}</p>}
          </Show>
        </div>
      </Popover>
    </>
  );
}
