// The ⋯ menu of an open conversation, and its "Move to a workspace…" picker (mockup: home.html,
// #cv-menu-home and #cv-move). Mark done, Reopen and End conversation show as its state allows
// (state/conversationMenu.ts); a conversation whose working folder's filler declares end actions
// shows those in place of End conversation, each opening the end dialog (state/conversationEnd.ts,
// EndDialog.tsx). Delete… has no dialog, its toast offers Undo
// (state/conversationDelete.ts). Rename… opens a small dialog (RenameDialog.tsx; `conversation.rename`),
// and Edit tags… another (TagsDialog.tsx; `conversation.setTags`).
// The list rows' right-click menu (RowMenu.tsx) shares its
// items and its picker. A right-click on the header (`head`) opens the same items as data, with
// Copy link and Copy id (dockMenus.ts). All three hold what the plugins of the conversation's
// workspace lend it (state/conversationPluginItems.ts).

import { cx } from "../lib/native";
import type { Conversation } from "@bindings/Conversation";
import { For, Show, createEffect, createSignal, createUniqueId } from "solid-js";
import { messageOf, moveConversation, resumeConversation, workspaces } from "../../state/client";
import { deleteWithUndo } from "../../state/conversationDelete";
import { setStateWithUndo } from "../../state/conversationStateUndo";
import { compacting, runCompaction } from "../../state/conversationCompact";
import { exportWithToast } from "../../state/conversationExportToast";
import { choices } from "../../state/choices";
import { canMove, conversationOffers, leadsSomewhere } from "../../state/conversationMenu";
import { openEnd, useEndActions } from "../../state/conversationEnd";
import { probeEndSafety, shownEnd } from "../../state/endSafety";
import { openLearn } from "../../state/learn";
import { conversationsHref, navigate, worktreeParam } from "../../state/router";
import { showWorktreeInTabs } from "../../state/conversationWorktree";
import { WorkspaceAvatar } from "../brand/Avatar";
import { avatarOfWorkspace } from "../../state/workspaceAvatars";
import { Button, IconButton, Listbox, Menu, MenuDivider, MenuItem, Popover } from "../lib";
import * as L from "./look";
import { FORM_ERROR } from "../look";
import { InvestigateError } from "../InvestigateButton";
import { contextMenu } from "../lib/contextMenu";
import { conversationCopy } from "./conversationCopy";
import { STATE_ITEM, conversationLink, endItem, headEntries } from "./dockMenus";
import { dmt } from "../../state/dockMenuStrings";
import { wt } from "../../state/workspaceStrings";
import { usePluginItems } from "../../state/conversationPluginItems";
import { PluginItems } from "./PluginItems";
import { RenameConversationDialog } from "./RenameDialog";
import { TagsDialog } from "./TagsDialog";

type View = "closed" | "menu" | "move" | "compact" | "rename" | "tags";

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
  const [view, setView] = createSignal<View>("closed");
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
          // The item's action is the shown one: the dialog gets the declared one.
          end: (action) => { openEnd({ conversation: c.id, action: offers.ends.find((a) => a.id === action.id) ?? action, card: null }); },
          rename: () => { setView("rename"); },
          editTags: () => { setView("tags"); },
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
          onError={props.onError}
        />
      </Menu>
      <MovePopover id="cv-move" open={view() === "move"} conversation={props.conversation} anchor={button()} placement="bottom-end" onClose={closeMove} />
      <CompactPopover id="cv-compact" open={view() === "compact"} conversation={props.conversation} anchor={button()} placement="bottom-end" onClose={closeMove} />
      <RenameConversationDialog open={view() === "rename"} conversation={props.conversation} onClose={closeMove} />
      <TagsDialog open={view() === "tags"} conversation={props.conversation} onClose={closeMove} />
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
 * workspace…, what the plugins of its workspace lend (PluginItems.tsx), the state items, Compact,
 * Learn, Export conversation, Delete….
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
          const action = () => shownEnd(id(), declared);
          return (
            <MenuItem
              icon={endItem(action()).icon}
              label={endItem(action()).label}
              danger={endItem(action()).danger}
              data-action={`end-${declared.id}`}
              aria-haspopup="dialog"
              // The dialog gets the declared action and shows it by its own plan.
              onSelect={() => { openEnd({ conversation: id(), action: declared, card: null }); }}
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

/**
 * The move picker in its popover. `anchor` is the element it opened from (a press on it is not
 * outside); `near` places it without that. `onClose` gives focus back.
 */
export function MovePopover(props: {
  id: string;
  open: boolean;
  conversation: Conversation;
  anchor?: HTMLElement;
  near?: HTMLElement;
  placement: "bottom-start" | "bottom-end";
  onClose: () => void;
}) {
  return (
    <Popover
      open={props.open}
      anchor={props.anchor}
      near={props.near}
      placement={props.placement}
      label="Move to a workspace"
      id={props.id}
      class={L.MOVE_POP}
      onClose={() => { props.onClose(); }}
    >
      <MovePicker conversation={props.conversation} onClose={() => { props.onClose(); }} />
    </Popover>
  );
}

/**
 * The picker of the model to compact with, in its popover: every model of every configured
 * provider, the conversation's own first. Picking one compacts at once (a toast says how it went).
 */
export function CompactPopover(props: {
  id: string;
  open: boolean;
  conversation: Conversation;
  anchor?: HTMLElement;
  near?: HTMLElement;
  placement: "bottom-start" | "bottom-end";
  onClose: () => void;
}) {
  const labelId = createUniqueId();
  const own = () => `${props.conversation.provider}/${props.conversation.model}`;
  const options = () => {
    // A model that bears its provider's name (the demo's) is named once.
    const all = (choices.options?.providers ?? []).flatMap((p) =>
      p.models.map((m) => ({
        value: `${p.id}/${m.id}`,
        label: m.label.toLowerCase().includes(p.label.toLowerCase()) ? m.label : `${p.label} · ${m.label}`,
        detail: undefined as string | undefined,
      })),
    );
    const mine = all.filter((o) => o.value === own()).map((o) => ({ ...o, detail: dmt("compact.own") }));
    return [...mine, ...all.filter((o) => o.value !== own())];
  };
  const pick = (value: string) => {
    const slash = value.indexOf("/");
    const provider = value.slice(0, slash);
    const model = value.slice(slash + 1);
    props.onClose();
    // Its own model: the provider's own compaction is tried first, as with Compact.
    void runCompaction(props.conversation.id, value === own() ? undefined : { provider, model });
  };
  return (
    <Popover
      open={props.open}
      anchor={props.anchor}
      near={props.near}
      placement={props.placement}
      label="Compact with a model"
      id={props.id}
      class={L.MOVE_POP}
      onClose={() => { props.onClose(); }}
    >
      <span class={L.POP_LABEL} id={labelId}>Compact with</span>
      <Show
        when={choices.status === "ready" && options().length > 0}
        fallback={<output class="text-xs text-muted block">{choices.status === "error" ? `The models could not be listed: ${choices.error ?? ""}` : "Loading the models…"}</output>}
      >
        <Listbox aria-labelledby={labelId} data-picker="compact" options={options()} onChange={pick} />
      </Show>
      <p class={L.MOVE_NOTE}>A summary replaces the earlier messages in what the model reads; you still see them all. Its cost counts in the conversation.</p>
      <div class="flex items-center gap-2">
        <span class="flex-1" />
        <Button emphasis="low" onPress={() => { props.onClose(); }}>Cancel</Button>
      </div>
    </Popover>
  );
}

/** One way only, on the person's turn or once done; everything carries over, only its workspace changes. */
function MovePicker(props: { conversation: Conversation; onClose: () => void }) {
  const [busy, setBusy] = createSignal<string | null>(null);
  const [error, setError] = createSignal<string | null>(null);
  const labelId = createUniqueId();
  const movable = () => canMove(props.conversation.state);
  const move = async (slug: string) => {
    if (busy() !== null || !movable()) return;
    setBusy(slug);
    setError(null);
    try {
      await moveConversation(props.conversation.id, slug);
      props.onClose();
    } catch (err) {
      setError(messageOf(err));
    } finally {
      setBusy(null);
    }
  };
  return (
    <>
      <span class={L.POP_LABEL} id={labelId}>Move to</span>
      <WorkspaceChoices labelledBy={labelId} busy={busy()} disabled={!movable()} onPick={(slug) => void move(slug)} />
      <Show
        when={movable()}
        fallback={
          <output class={cx(L.MOVE_NOTE, "block")}>
            {props.conversation.state === "ended"
              ? "It has ended: reopen it to move it."
              : "It can be moved once it is your turn: not while the Assistant works or a card waits."}
          </output>
        }
      >
        <p class={L.MOVE_NOTE}>Its messages, cost and model stay. From the next step it gets the workspace's plugins. It cannot be moved back.</p>
      </Show>
      <Show when={error()}>{(m) => <><p class="text-xs text-bad-text" role="alert">{m()}</p><InvestigateError surface="conversation-panel" area="Conversation menu: move" message={m()} details={{ Conversation: props.conversation.id }} /></>}</Show>
      <div class="flex items-center gap-2">
        <span class="flex-1" />
        <Button emphasis="low" onPress={() => { props.onClose(); }}>Cancel</Button>
      </div>
    </>
  );
}

/**
 * The workspaces to move to, as a listbox under the label `labelledBy`, or why there are none.
 * `busy`: the workspace a move to is under way (all are disabled meanwhile).
 */
export function WorkspaceChoices(props: { labelledBy: string; busy: string | null; disabled: boolean; onPick: (slug: string) => void }) {
  return (
    <Show when={workspaces.status === "ready"} fallback={
      <Show
        when={workspaces.status === "error"}
        fallback={<output class="block text-xs text-muted">{wt("home.loading")}</output>}
      >
        <p class={FORM_ERROR} role="alert">{`Your workspaces could not be listed: ${workspaces.error ?? ""}`}</p>
        <InvestigateError surface="conversation-panel" area="Conversation menu: move" message={`Your workspaces could not be listed: ${workspaces.error ?? ""}`} />
      </Show>
    }>
      <Show when={workspaces.list.length > 0} fallback={<p class={L.MOVE_NOTE}>No workspace yet: start one from Home first.</p>}>
        <Listbox
          aria-labelledby={props.labelledBy}
          data-picker="move"
          options={workspaces.list.map((w) => ({ value: w.slug, label: w.name, detail: props.busy === w.slug ? "Moving…" : undefined }))}
          disabled={props.disabled || props.busy !== null}
          lead={(o) => <WorkspaceAvatar slug={o.value} avatar={avatarOfWorkspace(o.value)} size={20} />}
          onChange={(slug) => { props.onPick(slug); }}
        />
        <Show when={props.busy !== null}><output class="sr-only">Moving…</output></Show>
      </Show>
    </Show>
  );
}
