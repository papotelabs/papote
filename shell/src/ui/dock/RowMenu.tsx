// The right-click menu of the conversation list's rows: Open, then the ⋯ menu's items
// (ConversationMenu.tsx), then Copy link and Copy id. One per list, at the pointer, or below the
// row for the Menu key and Shift+F10 (SelectList finds the row and the point); Escape or a press
// outside closes it and focus goes back to the row (wiki: App shell and workspace, The panel; the
// same keys as a plugin list's menu, Remote rendering, Menus). Opened on a row of a selection of two or more, it holds
// the bulk items instead (BulkItems.tsx), which call the per-conversation methods at once, then
// clear the selection.

import type { Conversation } from "@bindings/Conversation";
import { Show, createMemo, createSignal } from "solid-js";
import { InvestigateError } from "../InvestigateButton";
import { messageOf, moveConversation } from "../../state/client";
import { setStatesWithUndo } from "../../state/conversationStateUndo";
import { bt, type BulkStringKey } from "../../state/bulkStrings";
import {
  bulkOffers, focusAfterRemoval, menuTargets, runEach, type BulkResult, type BulkStateOffer,
} from "../../state/conversationBulk";
import { deleteManyWithUndo } from "../../state/conversationDelete";
import { openLearn } from "../../state/learn";
import { learnable } from "../../state/learnOffers";
import { conversationHref, navigate } from "../../state/router";
import { dmt } from "../../state/dockMenuStrings";
import { Menu, MenuDivider, MenuItem } from "../lib";
import { copyOfConversation } from "./conversationCopy";
import { conversationLink } from "./dockMenus";
import { cx } from "../lib/native";
import { FORM_ERROR } from "../look";
import { BulkDeleteDialog, BulkItems, BulkMovePopover } from "./BulkItems";
import { SharedItems } from "./ConversationMenu";
import { CompactPopover, MovePopover } from "./ConversationPickers";
import { RenameConversationDialog } from "./RenameDialog";
import { TagsDialog } from "./TagsDialog";
import { ToolsDialog } from "./ToolsDialog";

/**
 * The row the menu was last opened on. It outlives the menu's closing, so the menu stays mounted
 * and gives focus back to the row as it closes.
 */
interface Target {
  /** The conversation's id: the row's conversation is read from the list, so it stays current. */
  id: string;
  /** What the menu acts on: the selection when the row is in one of two or more, else the row. */
  ids: string[];
  at: { x: number; y: number };
  row: HTMLElement;
}

/** What a row hands its list to open the menu on it. */
export type OpenRowMenu = (id: string, at: { x: number; y: number }, row: HTMLElement) => void;

type View = "closed" | "menu" | "move" | "compact" | "confirm" | "rename" | "tags" | "tools";

/**
 * The list's menu and its opener. `conversations` are the rows, in the list's order: a conversation
 * that leaves the list closes the menu. `selected` is the list's selection, which the bulk items
 * act on and clear.
 */
export function createRowMenu(props: {
  conversations: () => Conversation[];
  frame: () => string | null;
  full: () => boolean;
  selected: () => readonly string[];
  setSelected: (keys: string[]) => void;
}) {
  const [target, setTarget] = createSignal<Target | null>(null);
  const [view, setView] = createSignal<View>("closed");
  /** A state change or a delete from the menu that failed, said above the list. */
  const [error, setError] = createSignal<string | null>(null);
  const conversation = createMemo(() => {
    const t = target();
    return t === null ? undefined : props.conversations().find((c) => c.id === t.id);
  });
  const bulk = createMemo(() => (target()?.ids.length ?? 0) >= 2);
  /** The selected conversations still listed, in the list's order. */
  const bulkRows = createMemo(() => {
    const ids = new Set(target()?.ids ?? []);
    return bulk() ? props.conversations().filter((c) => ids.has(c.id)) : [];
  });
  const offers = createMemo(() => bulkOffers(bulkRows()));
  const learn = createMemo(() => learnable(bulkRows()));

  const show: OpenRowMenu = (id, at, row) => {
    setTarget({ id, ids: menuTargets(id, props.selected()), at, row });
    setError(null);
    setView("menu");
  };
  const backToRow = () => {
    const row = target()?.row;
    if (row?.isConnected === true) row.focus();
  };
  const close = () => {
    setView("closed");
    backToRow();
  };

  /**
   * Runs one bulk action on `ids`: says how many failed above the list, clears the selection, and
   * puts focus on the nearest row left when `removes` took rows out of the list.
   */
  const runBulk = async <T,>(fail: BulkStringKey, ids: string[], call: () => Promise<BulkResult<T>>, removes: boolean) => {
    setError(null);
    const t = target();
    const keys = props.conversations().map((c) => c.id);
    // Found now: once its row is deleted, the row is out of the page and finds no list.
    const list = t?.row.closest("[role='listbox'], [role='treegrid']");
    const result = await call();
    const first = result.failed[0];
    if (first !== undefined) setError(bt(fail, { failed: result.failed.length, count: ids.length, message: messageOf(first.error) }));
    const removed = new Set(removes ? result.done.map((d) => d.id) : []);
    props.setSelected([]);
    if (t === null || removed.size === 0) return;
    const to = focusAfterRemoval(keys, removed, t.id);
    const key = to === null ? "" : CSS.escape(to);
    if (to !== null) list?.querySelector<HTMLElement>(`[role='option'][data-key="${key}"], [role='row'][data-key="${key}"]`)?.focus();
  };
  const onState = (offer: BulkStateOffer) => {
    const ids = new Set(offer.ids);
    const rows = bulkRows().filter((c) => ids.has(c.id));
    void runBulk(`fail.${offer.action}`, offer.ids, () => setStatesWithUndo(rows, offer.to), false);
  };
  const onMove = async (slug: string) => {
    const ids = offers().move?.ids ?? [];
    await runBulk("fail.move", ids, () => runEach(ids, (id) => moveConversation(id, slug)), false);
  };
  const onDelete = () => {
    const ids = offers().delete.ids;
    setView("closed");
    void runBulk("fail.delete", ids, () => deleteManyWithUndo(ids), true);
  };

  const single = (
    <Show when={!bulk() && conversation()}>
      {(c) => (
        <>
          <Menu
            open={view() === "menu"}
            near={target()?.row}
            at={target()?.at}
            label="Conversation"
            id="cv-row-menu"
            data-conversation={c().id}
            // An item that opens the picker has already moved the view on: only a menu still open closes.
            onClose={() => { if (view() === "menu") setView("closed"); }}
          >
            <MenuItem
              icon="message-square"
              label="Open"
              data-action="open"
              onSelect={() => { navigate(conversationHref(props.frame(), c().id, c().workspace)); }}
            />
            <SharedItems
              conversation={c()}
              frame={props.frame()}
              full={props.full()}
              onMove={() => { setView("move"); }}
              onCompactWith={() => { setView("compact"); }}
              onRename={() => { setView("rename"); }}
              onEditTags={() => { setView("tags"); }}
              onTools={() => { setView("tools"); }}
              onError={setError}
            />
            <MenuDivider />
            <MenuItem icon="link" label={dmt("copy.link")} data-action="copy-link" onSelect={() => void copyOfConversation(conversationLink(location.origin, c().id), "link", c().title)} />
            <MenuItem icon="copy" label={dmt("copy.id")} data-action="copy-id" onSelect={() => void copyOfConversation(c().id, "id", c().title)} />
          </Menu>
          <MovePopover id="cv-row-move" open={view() === "move"} conversation={c()} near={target()?.row} placement="bottom-start" onClose={close} />
          <CompactPopover id="cv-row-compact" open={view() === "compact"} conversation={c()} near={target()?.row} placement="bottom-start" onClose={close} />
          <RenameConversationDialog open={view() === "rename"} conversation={c()} onClose={close} />
          <TagsDialog open={view() === "tags"} conversation={c()} onClose={close} />
          <ToolsDialog open={view() === "tools"} conversation={c()} onClose={close} />
        </>
      )}
    </Show>
  );
  const several = (
    <Show when={bulk() && bulkRows().length > 0}>
      <Menu
        open={view() === "menu"}
        near={target()?.row}
        at={target()?.at}
        label={bt("menuLabel")}
        id="cv-row-menu"
        data-bulk={bulkRows().length}
        onClose={() => { if (view() === "menu") setView("closed"); }}
      >
        <BulkItems
          offers={offers()}
          learn={{ count: learn().rows.length, why: learn().why }}
          onState={onState}
          onMove={() => { setView("move"); }}
          onDelete={() => { setView("confirm"); }}
          onLearn={() => { setView("closed"); openLearn(learn().rows); props.setSelected([]); }}
        />
      </Menu>
      <BulkMovePopover open={view() === "move"} count={offers().move?.ids.length ?? 0} near={target()?.row} onPick={onMove} onClose={close} />
      <BulkDeleteDialog open={view() === "confirm"} count={offers().delete.ids.length} onConfirm={onDelete} onClose={close} />
    </Show>
  );
  const failure = (
    <Show when={error()}>
      {(m) => <><p class={cx(FORM_ERROR, "px-4 py-1")} role="alert" data-menu-error="">{m()}</p><InvestigateError class="inline-flex flex-wrap items-center gap-2 px-4 py-1" surface="conversation-panel" area="Conversation row menu" message={m()} /></>}
    </Show>
  );
  return { show, view: [single, several], error: failure };
}
