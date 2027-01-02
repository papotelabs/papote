// The ⋯ menu of an open conversation (mockup: home.html, #cv-menu-home; pame/Proposal 5, drawing 3
// for Tools…). Mark done, Reopen and End conversation show as its state allows
// (state/conversationMenu.ts); a conversation whose working folder's filler declares end actions
// shows those in place of End conversation, each opening the end dialog (state/conversationEnd.ts,
// EndDialog.tsx), or ending at once when the action is `immediate` (state/endNow.ts). Delete… has no dialog, its toast offers Undo
// (state/conversationDelete.ts). Rename… opens a small dialog (RenameDialog.tsx; `conversation.rename`),
// Edit tags… another (TagsDialog.tsx; `conversation.setTags`), and Tools… the tools it has
// (ToolsDialog.tsx), where its agent chip shows (not on an automated run). Move to a workspace… and
// Compact with… open their pickers (ConversationPickers.tsx).
// The list rows' right-click menu (RowMenu.tsx) shares its
// items and its picker. A right-click on the header (`head`) opens the same items as data, with
// Copy link and Copy id (dockMenus.ts). All three hold what the plugins of the conversation's
// workspace lend it (state/conversationPluginItems.ts).

import type { Conversation } from "@bindings/Conversation";
import { For, Show, createEffect, createMemo, createSignal, on, untrack } from "solid-js";
import { messageOf, resumeConversation } from "../../state/client";
import { deleteWithUndo } from "../../state/conversationDelete";
import { setStateWithUndo } from "../../state/conversationStateUndo";
import { compacting, runCompaction } from "../../state/conversationCompact";
import { exportWithToast } from "../../state/conversationExportToast";
import { conversationOffers, leadsSomewhere } from "../../state/conversationMenu";
import { useEndActions } from "../../state/conversationEnd";
import { chooseEnd, drawnAsSafe, endsAtOnce } from "../../state/endNow";
import { changedCount } from "../../state/conversationTools";
import { probeEndSafety, shownEnd } from "../../state/endSafety";
import { openLearn } from "../../state/learn";
import { conversationsHref, navigate, worktreeParam } from "../../state/router";
import { showWorktreeInTabs } from "../../state/conversationWorktree";
import { IconButton, Menu, MenuDivider, MenuItem } from "../lib";
import { contextMenu } from "../lib/contextMenu";
import { conversationCopy } from "./conversationCopy";
import { CompactPopover, MovePopover } from "./ConversationPickers";
import { STATE_ITEM, conversationLink, endItem, headEntries, toolsItem } from "./dockMenus";
import { dmt } from "../../state/dockMenuStrings";
import { usePluginItems } from "../../state/conversationPluginItems";
import { PluginItems } from "./PluginItems";
import { RenameConversationDialog, renameDrafts } from "./RenameDialog";
import { TagsDialog, tagsDrafts } from "./TagsDialog";
import { ToolsDialog } from "./ToolsDialog";

type View = "closed" | "menu" | "move" | "compact" | "rename" | "tags" | "tools";

/** Whether Tools… is offered: where the conversation shows its agent chip, as its Tools entry was. */
export function offersTools(c: Pick<Conversation, "automation">): boolean {
  return !c.automation;
}

export function ConversationMenu(props: {
  conversation: Conversation;
  frame: string | null;
  full: boolean;
  onBack: () => void;
  /** A state change or a delete failed (`null`: a new one started): the view shows it. */
  onError: (message: string | null) => void;
  /** The header, whose right-click menu holds the shared items, Copy link and Copy id. */
  head?: HTMLElement;
}) {
  // A rename or tags dialog left with something typed in it comes back open (its draft is kept),
  // also when this menu is reused for the next conversation shown.
  const keptView = (id: string): View => (renameDrafts.get(id) !== null ? "rename" : tagsDrafts.get(id) !== null ? "tags" : "closed");
  const [view, setView] = createSignal<View>(untrack(() => keptView(props.conversation.id)));
  createEffect(on(() => props.conversation.id, (id) => { setView(untrack(() => keptView(id))); }, { defer: true }));
  const [button, setButton] = createSignal<HTMLButtonElement>();
  const outside = () => props.conversation.workspace === null;
  const ends = useEndActions(() => props.conversation);
  // Read while the conversation shows, as the end actions are: the header's menu is drawn at once.
  const lent = usePluginItems(() => props.conversation);
  const closeMove = () => {
    setView("closed");
    button()?.focus();
  };
  // The header's menu is drawn from data at once: whether an end action loses work is asked
  // ahead, while the conversation shows, so a right-click finds the answer (state/endSafety.ts).
  const headOffers = () => conversationOffers(props.conversation, { frame: props.frame, full: props.full, worktree: worktreeParam() }, ends());
  createEffect(() => { if (props.head) probeEndSafety(props.conversation.id, headOffers().ends); });
  createEffect(() => {
    const head = props.head;
    if (!head) return;
    contextMenu(head, () => {
      const c = props.conversation;
      const offers = headOffers();
      probeEndSafety(c.id, offers.ends);
      return headEntries(
        { ...offers, ends: offers.ends.map((a) => shownEnd(c.id, a)) },
        {
          resume: () => { runAction(props.onError, resumeConversation(c.id)); },
          fullView: () => { navigate(conversationsHref(c.id)); },
          worktree: (slug) => { if (c.workspace !== null) showWorktreeInTabs(c.workspace, c.id, slug); },
          move: () => { setView("move"); },
          compact: () => { void runCompaction(c.id); },
          compactWith: () => { setView("compact"); },
          learn: () => { openLearn([c]); },
          exportFile: () => { void exportWithToast(c.id); },
          setState: (offer) => { runAction(props.onError, setStateWithUndo(c, offer.to).then(() => undefined)); },
          // The item's action is the shown one, as drawn when the menu opened: the dialog gets the declared one.
          end: (action) => {
            const declared = offers.ends.find((a) => a.id === action.id) ?? action;
            chooseEnd({ conversation: c.id, action: declared, card: null }, drawnAsSafe(declared, action));
          },
          rename: () => { setView("rename"); },
          editTags: () => { setView("tags"); },
          tools: offersTools(c) ? { changed: changedCount(c.toolChanges), open: () => { setView("tools"); } } : undefined,
          remove: () => { runAction(props.onError, deleteWithUndo(c.id, c.title)); },
        },
        conversationLink(location.origin, c.id),
        c.id,
        conversationCopy(() => c.title),
        lent(),
      );
    });
  });
  return (
    <div class="contents">
      <IconButton
        ref={setButton}
        icon="ellipsis"
        label="More"
        aria-controls={view() === "move" ? "cv-move" : "cv-menu"}
        data-action="conversation-menu"
        onPress={() => setView(view() === "menu" ? "closed" : "menu")}
      />
      <Menu
        open={view() === "menu"}
        anchor={button()}
        label="Conversation"
        id="cv-menu"
        data-outside={outside() ? "" : undefined}
        // An item that opens the picker has already moved the view on: only a menu still open closes.
        onClose={() => { if (view() === "menu") setView("closed"); }}
      >
        <MenuItem icon="menu" label="Back to the list" onSelect={() => { props.onBack(); }} />
        <SharedItems
          conversation={props.conversation}
          frame={props.frame}
          full={props.full}
          onMove={() => { setView("move"); }}
          onCompactWith={() => { setView("compact"); }}
          onRename={() => { setView("rename"); }}
          onEditTags={() => { setView("tags"); }}
          onTools={() => { setView("tools"); }}
          onError={props.onError}
        />
      </Menu>
      <MovePopover id="cv-move" open={view() === "move"} conversation={props.conversation} anchor={button()} placement="bottom-end" onClose={closeMove} />
      <CompactPopover id="cv-compact" open={view() === "compact"} conversation={props.conversation} anchor={button()} placement="bottom-end" onClose={closeMove} />
      <RenameConversationDialog open={view() === "rename"} conversation={props.conversation} onClose={closeMove} />
      <TagsDialog open={view() === "tags"} conversation={props.conversation} onClose={closeMove} />
      <ToolsDialog open={view() === "tools"} conversation={props.conversation} onClose={closeMove} />
    </div>
  );
}

export { STATE_ITEM };

/** Runs a menu's action: the last error is cleared as it starts, and its failure said in words. */
function runAction(onError: (message: string | null) => void, action: Promise<void>): void {
  onError(null);
  action.catch((err: unknown) => { onError(messageOf(err)); });
}

/**
 * The items both conversation menus hold after their first: Open in full view, Move to a
 * workspace…, what the plugins of its workspace lend (PluginItems.tsx), Rename…, Edit tags…,
 * Tools…, the state items, Compact, Learn, Export conversation, Delete….
 */
export function SharedItems(props: {
  conversation: Conversation;
  frame: string | null;
  full: boolean;
  onMove: () => void;
  /** Opens the picker of the model to compact with. */
  onCompactWith: () => void;
  /** Opens the rename dialog. */
  onRename: () => void;
  /** Opens the tags dialog. */
  onEditTags: () => void;
  /** Opens the tools dialog. */
  onTools: () => void;
  onError: (message: string | null) => void;
}) {
  const ends = useEndActions(() => props.conversation);
  const lent = usePluginItems(() => props.conversation);
  const offers = () => conversationOffers(props.conversation, { frame: props.frame, full: props.full, worktree: worktreeParam() }, ends());
  const id = () => props.conversation.id;
  const run = (action: Promise<void>) => { runAction(props.onError, action); };
  // Mounted as its menu opens: an end action with a safe title asks whether it loses work.
  createEffect(() => { probeEndSafety(id(), offers().ends); });
  return (
    <>
      <Show when={offers().resume}>
        <MenuItem
          icon="play"
          label={dmt("item.resume")}
          detail={dmt("item.resume.detail")}
          data-action="resume"
          onSelect={() => { run(resumeConversation(id())); }}
        />
        {/* Without an item that leads somewhere, the next group's own line is enough. */}
        <Show when={leadsSomewhere(offers())}><MenuDivider /></Show>
      </Show>
      <Show when={offers().fullView}>
        <MenuItem icon="maximize-2" label={dmt("item.fullView")} data-action="open-full-view" onSelect={() => { navigate(conversationsHref(props.conversation.id)); }} />
      </Show>
      <Show when={offers().worktree}>
        {(wt) => (
          <MenuItem
            icon="folder-git-2"
            label={dmt(wt().shown ? "item.worktreeMain" : "item.worktreeShow")}
            data-action="worktree"
            onSelect={() => {
              const workspace = props.conversation.workspace;
              if (workspace !== null) showWorktreeInTabs(workspace, id(), wt().shown ? null : wt().slug);
            }}
          />
        )}
      </Show>
      <Show when={offers().move}>
        <MenuItem icon="arrow-right" label={dmt("item.move")} data-action="move" aria-haspopup="dialog" onSelect={() => { props.onMove(); }} />
      </Show>
      <PluginItems groups={lent()} />
      <MenuDivider />
      <MenuItem
        icon="pencil"
        label={dmt("item.rename")}
        detail={offers().renameWhy ?? undefined}
        disabled={offers().renameWhy !== null}
        data-action="rename"
        aria-haspopup="dialog"
        onSelect={() => { props.onRename(); }}
      />
      <MenuItem
        icon="tag"
        label={dmt("item.tags")}
        detail={offers().tagsWhy ?? undefined}
        disabled={offers().tagsWhy !== null}
        data-action="edit-tags"
        aria-haspopup="dialog"
        onSelect={() => { props.onEditTags(); }}
      />
      <Show when={offersTools(props.conversation)}>
        <MenuItem
          icon="tools"
          label={toolsItem(changedCount(props.conversation.toolChanges)).label}
          detail={toolsItem(changedCount(props.conversation.toolChanges)).detail}
          data-action="tools"
          aria-haspopup="dialog"
          onSelect={() => { props.onTools(); }}
        />
      </Show>
      <For each={offers().states}>
        {(offer) => (
          <MenuItem
            icon={STATE_ITEM[offer.action].icon}
            label={STATE_ITEM[offer.action].label}
            detail={offer.why ?? offer.detail}
            disabled={offer.why !== null}
            data-action={`state-${offer.action}`}
            onSelect={() => { run(setStateWithUndo(props.conversation, offer.to).then(() => undefined)); }}
          />
        )}
      </For>
      <For each={offers().ends}>
        {(declared) => {
          // A memo: the click reads the title as drawn, not as the clock would give it then.
          const action = createMemo(() => shownEnd(id(), declared));
          return (
            <MenuItem
              icon={endItem(action()).icon}
              label={endItem(action()).label}
              danger={endItem(action()).danger}
              data-action={`end-${declared.id}`}
              aria-haspopup={endsAtOnce(declared) ? undefined : "dialog"}
              // The dialog gets the declared action and shows it by its own plan.
              onSelect={() => { chooseEnd({ conversation: id(), action: declared, card: null }, drawnAsSafe(declared, action())); }}
            />
          );
        }}
      </For>
      <MenuDivider />
      <MenuItem
        icon="shrink"
        label={compacting(id()) ? dmt("item.compacting") : dmt("item.compact")}
        detail={offers().compactWhy ?? dmt("item.compact.detail")}
        disabled={offers().compactWhy !== null || compacting(id())}
        data-action="compact"
        onSelect={() => { void runCompaction(id()); }}
      />
      <MenuItem
        icon="shrink"
        label={dmt("item.compactWith")}
        detail={offers().compactWhy ?? undefined}
        disabled={offers().compactWhy !== null || compacting(id())}
        data-action="compact-with"
        aria-haspopup="dialog"
        onSelect={() => { props.onCompactWith(); }}
      />
      <MenuItem
        icon="graduation-cap"
        label={dmt("item.learn")}
        detail={offers().learnWhy ?? dmt("item.learn.detail")}
        disabled={offers().learnWhy !== null}
        data-action="learn"
        aria-haspopup="dialog"
        onSelect={() => { openLearn([props.conversation]); }}
      />
      <MenuItem
        icon="download"
        label={dmt("item.export")}
        detail={dmt("item.export.detail")}
        data-action="export"
        onSelect={() => { void exportWithToast(id()); }}
      />
      <MenuDivider />
      <MenuItem
        icon="trash-2"
        label={dmt("item.delete")}
        danger
        detail={offers().deleteWhy ?? undefined}
        disabled={offers().deleteWhy !== null}
        data-action="delete"
        onSelect={() => { run(deleteWithUndo(id(), props.conversation.title)); }}
      />
    </>
  );
}
