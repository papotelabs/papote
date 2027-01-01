// The row menu's items when it opens on a row of a selection of two or more (RowMenu.tsx): Move to
// a workspace…, Mark done, Reopen, End and Delete…, each for the selected conversations it fits
// (state/conversationBulk.ts), its label saying how many. Open and Open in full view are one
// conversation's and are left out, and so are the items plugins lend a conversation's menu
// (`shell.menu`, place `conversation/item`; state/conversationPluginItems.ts): each acts on one
// conversation, with its facts. Delete… asks first (BulkDeleteDialog), as one row's Delete does
// not: its toast's Undo is the single row's safety (wiki: App shell and workspace, The panel).

import { For, Show, createSignal, createUniqueId } from "solid-js";
import { bt, btCount, type BulkStringKey } from "../../state/bulkStrings";
import type { BulkOffer, BulkOffers, BulkStateOffer } from "../../state/conversationBulk";
import type { StateAction } from "../../state/conversationMenu";
import { Button, Dialog, DialogFooter, MenuDivider, MenuItem, Popover } from "../lib";
import { STATE_ITEM } from "./ConversationMenu";
import { WorkspaceChoices } from "./ConversationPickers";
import * as L from "./look";

/** What each bulk state item's label says, by count, and with none to apply to. */
const STATE_LABEL: Record<StateAction, { count: "done" | "reopen" | "ended"; none: BulkStringKey | null }> = {
  done: { count: "done", none: null },
  reopen: { count: "reopen", none: null },
  ended: { count: "ended", none: "endNone" },
};

/** "2 of 3 selected" when an item fits fewer than the selection; nothing when it fits them all. */
function share(offer: BulkOffer, total: number): string | undefined {
  if (offer.why !== null) return bt(offer.why);
  return offer.ids.length < total ? bt("of", { count: offer.ids.length, total }) : undefined;
}

function stateLabel(offer: BulkStateOffer): string {
  const words = STATE_LABEL[offer.action];
  return offer.ids.length === 0 && words.none !== null ? bt(words.none) : btCount(words.count, offer.ids.length);
}

export function BulkItems(props: {
  offers: BulkOffers;
  /** How many of the selection the teacher would read, or why none (state/learnOffers.ts). */
  learn: { count: number; why: string | null };
  onState: (offer: BulkStateOffer) => void;
  onMove: () => void;
  onDelete: () => void;
  onLearn: () => void;
}) {
  return (
    <>
      <MenuItem
        icon="graduation-cap"
        label={props.learn.count === 0 ? bt("learnNone") : bt("learn", { count: props.learn.count })}
        detail={props.learn.why ?? (props.learn.count < props.offers.total ? bt("of", { count: props.learn.count, total: props.offers.total }) : undefined)}
        disabled={props.learn.why !== null}
        data-action="learn"
        data-count={props.learn.count}
        aria-haspopup="dialog"
        onSelect={() => { props.onLearn(); }}
      />
      <MenuDivider />
      <Show when={props.offers.move}>
        {(move) => (
          <>
          <MenuItem
            icon="arrow-right"
            label={move().ids.length === 0 ? bt("moveNone") : btCount("move", move().ids.length)}
            detail={share(move(), props.offers.total)}
            disabled={move().why !== null}
            data-action="move"
            data-count={move().ids.length}
            aria-haspopup="dialog"
            onSelect={() => { props.onMove(); }}
          />
          <MenuDivider />
          </>
        )}
      </Show>
      <For each={props.offers.states}>
        {(offer) => (
          <MenuItem
            icon={STATE_ITEM[offer.action].icon}
            label={stateLabel(offer)}
            detail={share(offer, props.offers.total)}
            disabled={offer.why !== null}
            data-action={`state-${offer.action}`}
            data-count={offer.ids.length}
            onSelect={() => { props.onState(offer); }}
          />
        )}
      </For>
      <MenuDivider />
      <MenuItem
        icon="trash-2"
        label={props.offers.delete.ids.length === 0 ? bt("deleteNone") : btCount("delete", props.offers.delete.ids.length)}
        danger
        detail={share(props.offers.delete, props.offers.total)}
        disabled={props.offers.delete.why !== null}
        data-action="delete"
        data-count={props.offers.delete.ids.length}
        aria-haspopup="dialog"
        onSelect={() => { props.onDelete(); }}
      />
    </>
  );
}

/** Asks before several conversations are deleted; Delete is not the first focus. */
export function BulkDeleteDialog(props: { open: boolean; count: number; onConfirm: () => void; onClose: () => void }) {
  return (
    <Dialog
      open={props.open}
      title={btCount("confirm.title", props.count)}
      size="small"
      data-dialog="bulk-delete"
      data-count={props.count}
      onClose={() => { props.onClose(); }}
    >
      <p class="m-0 text-sm">{bt("confirm.body")}</p>
      <DialogFooter>
        <Button data-action="cancel-delete" onPress={() => { props.onClose(); }}>{bt("confirm.cancel")}</Button>
        <Button tone="danger" data-action="confirm-delete" onPress={() => { props.onConfirm(); }}>{bt("confirm.delete")}</Button>
      </DialogFooter>
    </Dialog>
  );
}

/**
 * The move picker for several: the same workspaces as one row's, moving each movable one at once.
 * `onPick` runs the moves and settles once all have answered; the popover then closes.
 */
export function BulkMovePopover(props: {
  open: boolean;
  count: number;
  near: HTMLElement | undefined;
  onPick: (slug: string) => Promise<void>;
  onClose: () => void;
}) {
  const [busy, setBusy] = createSignal<string | null>(null);
  const labelId = createUniqueId();
  const pick = (slug: string) => {
    if (busy() !== null) return;
    setBusy(slug);
    void props.onPick(slug).finally(() => {
      setBusy(null);
      props.onClose();
    });
  };
  return (
    <Popover
      open={props.open}
      near={props.near}
      placement="bottom-start"
      label={bt("moveNone")}
      id="cv-row-move"
      class={L.MOVE_POP}
      data-count={props.count}
      onClose={() => { if (busy() === null) props.onClose(); }}
    >
      <span class={L.POP_LABEL} id={labelId}>{bt("moveTo", { count: props.count })}</span>
      <WorkspaceChoices labelledBy={labelId} busy={busy()} disabled={false} onPick={pick} />
      <p class={L.MOVE_NOTE}>{bt("moveNote")}</p>
      <div class="flex items-center gap-2">
        <span class="flex-1" />
        <Button emphasis="low" disabled={busy() !== null} onPress={() => { props.onClose(); }}>{bt("confirm.cancel")}</Button>
      </div>
    </Popover>
  );
}
