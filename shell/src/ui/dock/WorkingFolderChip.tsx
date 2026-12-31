// The conversation header's working-folder chip (mockup git-worktrees page 5; wiki: Conversations
// and agents › Worktrees): the label its filler gave the folder (Git's `worktree <branch>`), shown
// once the folder is made. Pressing it opens a popover with the filler's `details` (Markdown,
// drawn as a plugin's: no HTML), or the folder's path when it gave none. A folder the conversation
// does not own (state/sharedFolder.ts) says so under them (`note`), and in the chip's tooltip.

import type { WorkingFolder } from "@bindings/WorkingFolder";
import { Show, createSignal } from "solid-js";
import { cvt } from "../../state/conversationStrings";
import { Chip, Code, Popover } from "../lib";
import { Icon } from "../lib/Icon";
import { useGrantCodeCopy } from "../plugins/RemoteCopy";
import { MarkdownView } from "../settings/MarkdownView";
import { useHeadFit } from "./headFit";

/** The label's widest in the status line: a longer one is the only text there cut with an ellipsis. */
const LABEL_MAX_REM = 16;
/** A working folder's icon, the chip's and a list row's. */
const FOLDER_ICON = "folder-git-2";

/** The folder's tooltip: its label (the branch) and path, and whether the conversation owns it. */
export function folderTitle(folder: WorkingFolder, shared: boolean): string {
  return cvt(shared ? "folderChip.sharedTitle" : "folderChip.title", { label: folder.label, path: folder.path });
}

/** A list row's mark of its working folder: the chip's icon, the tooltip its name too. `class` places it. */
export function FolderMark(props: { folder: WorkingFolder; shared: boolean; class?: string }) {
  return (
    <span class={props.class} role="img" aria-label={folderTitle(props.folder, props.shared)} title={folderTitle(props.folder, props.shared)} data-part="row-folder">
      <Icon name={FOLDER_ICON} />
    </span>
  );
}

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
  // In the status line, the label leaves where the row has no room for it (headFit.tsx): the icon
  // stays, the label is its name, and its tooltip and popover give it.
  const fit = useHeadFit();
  const labelled = () => fit("branch");
  return (
    <>
      <Chip
        ref={setChip}
        icon={FOLDER_ICON}
        mono
        selected={open()}
        label={labelled() ? props.folder.label : undefined}
        maxWidth={labelled() ? LABEL_MAX_REM : undefined}
        aria-label={labelled() ? undefined : props.folder.label}
        title={folderTitle(props.folder, shared())}
        aria-controls={props.panelId}
        data-action="working-folder-chip"
        data-shared={shared() ? "" : undefined}
        onPress={() => setOpen(!open())}
      />
      <Popover open={open()} anchor={chip()} placement="bottom-start" label={cvt("folderChip.details")} id={props.panelId} width={22} onClose={() => setOpen(false)}>
        <div class="flex flex-col gap-1 p-2 text-sm" data-working-folder-details="">
          <p class="m-0 font-semibold [overflow-wrap:anywhere]" data-working-folder-label="">{props.folder.label}</p>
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
