// Parts of the Browser tab (tab.ts) that need no more than what they are given: the window's
// elements, made once the locale is known, and the share dialog's opening.

import { call, el, insert, remove, send, type ElementNode, type MutationRecord } from "@papote/plugin/view";
import { messageOf } from "./model.ts";
import { shareDialog } from "./shareDialog.ts";
import { slot, slotsOf } from "./slot.ts";
import type { Words } from "./strings.ts";
import { agentName, candidates, listFailure, readCandidates, shareParams, type Candidate, type Tab, type Tabs } from "./tabsModel.ts";

/** The conversations' titles, by id, as `page.conversations` last listed them, and an agent's name from them. */
export function conversationNames(w: () => Words): {
  known(): Candidate[];
  nameOf(conversation: string): string;
  /** Reads them again: `null`, or why none were listed, in words (a backend that lists none leaves the tabs' own). */
  read(): Promise<string | null>;
} {
  let known: Candidate[] = [];
  return {
    known: () => known,
    nameOf: (conversation) => agentName(conversation, new Map(known.map((c) => [c.id, c.title])), (id) => w().t("conversationFallback", { id })),
    read: async () => {
      try {
        known = readCandidates(await call("page.conversations"));
        return null;
      } catch (error) {
        // Not listed: the dialog offers the conversations the tabs know, and says why it has no titles.
        const message = messageOf(error);
        return listFailure(message) === "denied" ? w().t("shNamesDenied") : w().t("shNamesFailed", { reason: message });
      }
    },
  };
}

/** What the window's elements do when the person uses them. */
export interface WindowHandlers {
  select(key: string): void;
  close(key: string): void;
  add(): void;
  menuAt(key: string, place: { x: number; y: number }): void;
  menuUnder(anchor: string): void;
  go(action: "back" | "forward" | "reload" | "stop"): void;
  typed(value: string): void;
  open(address: string): void;
}

/** The window's elements and the slots that hold its changing parts. */
export interface Window {
  strip: ElementNode<"ui-tabs">;
  backBtn: ElementNode<"ui-icon-button">;
  forwardBtn: ElementNode<"ui-icon-button">;
  reloadBtn: ElementNode<"ui-icon-button">;
  moreBtn: ElementNode<"ui-icon-button">;
  field: ElementNode<"ui-text-field">;
  root: ElementNode<"ui-stack">;
  siteSlot: ReturnType<typeof slot>;
  noteSlot: ReturnType<typeof slot>;
  bannerSlot: ReturnType<typeof slot>;
  bodySlot: ReturnType<typeof slot>;
  chipSlot: ReturnType<typeof slot>;
  menuSlot: ReturnType<typeof slot>;
  dialogSlot: ReturnType<typeof slot>;
  /**
   * Puts a new address bar in place of the old one, which takes the focus as it is inserted
   * (`autoFocus` is the only focus a view has, and the shell allows it only when the focus is in
   * the view or on nothing, or just after the person's own key or click in it).
   */
  focusField(words: Words): { field: ElementNode<"ui-text-field">; records: MutationRecord[] };
}

/** Where the address bar is among the toolbar's children. */
const FIELD_AT = 4;

/** Makes the window's elements, in the words `w`. `reloadAction` tells whether Reload now stops. */
export function buildWindow(w: Words, h: WindowHandlers, reloadAction: () => "reload" | "stop"): Window {
  const strip = el("ui-tabs", { label: w.t("tabs"), look: "browser", addLabel: w.t("newTabButton") }, [], {
    select: ({ key }) => { h.select(key); },
    close: ({ key }) => { h.close(key); },
    add: () => { h.add(); },
    contextmenu: (e) => { if (e.key !== undefined) h.menuAt(e.key, { x: e.x, y: e.y }); },
  });
  const backBtn = el("ui-icon-button", { icon: "arrow-left", label: w.t("back"), disabled: true }, [], { press: () => { h.go("back"); } });
  const forwardBtn = el("ui-icon-button", { icon: "arrow-right", label: w.t("forward"), disabled: true }, [], { press: () => { h.go("forward"); } });
  const reloadBtn = el("ui-icon-button", { icon: "rotate-cw", label: w.t("reload"), disabled: true }, [], { press: () => { h.go(reloadAction()); } });
  const moreBtn = el("ui-icon-button", { icon: "ellipsis-vertical", label: w.t("more"), disabled: true }, [], {
    press: () => { h.menuUnder(moreBtn.id); },
  });
  const addressField = (words: Words, autoFocus: boolean) => el("ui-text-field", { label: words.t("address"), labelHidden: true, grow: true, placeholder: words.t("placeholder"), value: "", autoFocus }, [], {
    input: (e) => { h.typed(e.value); },
    submit: (e) => { h.open(e.value); },
  });
  const field = addressField(w, false);
  const siteBox = el("ui-row", { gap: 0 });
  const chipBox = el("ui-row", { gap: 0 });
  // Back, Forward and Reload at the start, the address taking the room left, then the menu.
  const toolbar = el("ui-row", { gap: 1, align: "center", padInline: 2, padBlock: 1 }, [backBtn, forwardBtn, reloadBtn, siteBox, field, chipBox, moreBtn]);
  // The changing parts sit in the root itself, in this order, with no box around them: in a view
  // that fills, the shell grows every stack, and an empty one would take room from the page.
  const root = el("ui-stack", { gap: 0 }, [strip, toolbar]);
  const next = slotsOf(root, 2);
  return {
    strip, backBtn, forwardBtn, reloadBtn, moreBtn, field, root,
    siteSlot: slot(siteBox, 0),
    chipSlot: slot(chipBox, 0),
    noteSlot: next(),
    bannerSlot: next(),
    bodySlot: next(),
    menuSlot: next(),
    dialogSlot: next(),
    focusField: (words) => {
      const fresh = addressField(words, true);
      return { field: fresh, records: [remove(toolbar, FIELD_AT), insert(toolbar, FIELD_AT, fresh)] };
    },
  };
}

/** What the share dialog needs from the window. */
export interface ShareDeps {
  w: Words;
  dialogSlot: ReturnType<typeof slot>;
  /** Reads the conversations the backend lists, and answers the ones known, with why none were listed (in words) when the read failed. */
  readKnown(): Promise<{ conversations: Candidate[]; problem: string | null }>;
  tabs(): Tabs | null;
  nameOf(conversation: string): string;
  applyTabs(answer: unknown, what: string): void;
  share(params: Record<string, unknown>): Promise<unknown>;
}

/** Opens the dialog that shares tab `t` with a conversation. */
export async function openShareDialog(t: Tab, d: ShareDeps): Promise<void> {
  const { conversations: known, problem } = await d.readKnown();
  const { w, dialogSlot } = d;
  const close = () => { if (dialogSlot.filled()) send(...dialogSlot.set(null)); };
  const names = new Map(known.map((c) => [c.id, c.title]));
  const list = candidates(known, d.tabs()?.tabs ?? [], names, (id) => w.t("conversationFallback", { id })).map((c) => ({ ...c, title: c.title.trim() === "" ? d.nameOf(c.id) : c.title }));
  send(...dialogSlot.set(shareDialog({
    w,
    conversations: list,
    note: problem,
    close,
    submit: async (draft) => {
      const params = shareParams(t, draft);
      if (params === null) return null;
      try {
        d.applyTabs(await d.share(params), "page.share");
        close();
        return null;
      } catch (error) {
        const now = d.tabs()?.tabs.find((x) => x.id === t.id) ?? t;
        return shareFailure(messageOf(error), now, draft.conversation, w, d.nameOf);
      }
    },
  })));
}

/**
 * A share's failure as the dialog says it: control refused because another conversation holds it
 * (the core's words are the agents': "another conversation controls t10; ask again once it has
 * released it") names that conversation from the tab's shares and says what to do; anything else
 * is the core's words.
 */
export function shareFailure(message: string, tab: Tab, asking: string, w: Words, nameOf: (conversation: string) => string): string {
  if (!/another conversation controls/i.test(message)) return message;
  const holder = tab.shares.find((x) => x.level === "control" && x.conversation !== asking);
  return holder === undefined ? w.t("shControlledUnknown") : w.t("shControlled", { name: nameOf(holder.conversation) });
}
