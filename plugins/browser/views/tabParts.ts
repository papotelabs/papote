// Parts of the Browser tab (tab.ts) that need no more than what they are given: the window's
// elements, made once the locale is known, and the share dialog's opening.

import { ROOT_ID, el, insert, remove, send, setProp, setText, text, type ElementNode, type MutationRecord } from "@papote/plugin/view";
import { hostOf, messageOf } from "./model.ts";
import { shareDialog } from "./shareDialog.ts";
import { slot, slotsOf } from "./slot.ts";
import type { Words } from "./strings.ts";
import { candidates, ownTitle, shareParams, type Candidate, type Tab, type Tabs } from "./tabsModel.ts";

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
  /**
   * The records that put the window in the view: the root, then `grow` on the address row in a
   * record of its own. A shell older than `grow` on a `ui-row` refuses that record alone and draws
   * the rest: the row at its content's width, the bar at its own, the menu still beside it.
   */
  mount(): MutationRecord[];
}

/** Where the address bar is in its row, before the share chip and the menu. */
const FIELD_AT = 0;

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
  // Back, Forward and Reload at the start, then the address taking the room left, the share chip and
  // the menu, in a row of their own that grows. The toolbar wraps: where the bar would be too narrow
  // to read its host (QA f_01MB9T0Z01MAY520BZBM5Y0RTW), the shell puts that row on a second line, the
  // whole width, so the menu never stands there alone. The same node all along: no size change moves
  // the focus or what is typed.
  const addressRow = el("ui-row", { gap: 1, align: "center" }, [field, chipBox, moreBtn]);
  const toolbar = el("ui-row", { gap: 1, align: "center", wrap: true, padInline: 2, padBlock: 1 }, [backBtn, forwardBtn, reloadBtn, siteBox, addressRow]);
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
      return { field: fresh, records: [remove(addressRow, FIELD_AT), insert(addressRow, FIELD_AT, fresh)] };
    },
    mount: () => {
      const put = insert(ROOT_ID, 0, root);
      return [put, setProp(addressRow, "grow", true)];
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
  /** Whether the tab shared is the one the window shows. */
  shown: boolean;
  /** Tab `id` as a fresh read of the list has it (`tab` `undefined`: no longer listed); `fresh: false` when no fresh list could be read. */
  current(id: string): Promise<{ fresh: true; tab: Tab | undefined } | { fresh: false }>;
  nameOf(conversation: string): string;
  applyTabs(answer: unknown, what: string): void;
  share(params: Record<string, unknown>): Promise<unknown>;
}

/** Which tab the dialog shares, in words: its title (page content, drawn as text; none for a failed load) and its host. */
export function tabWords(t: Tab, w: Words): string {
  const title = ownTitle(t);
  const host = hostOf(t.url);
  return title === "" ? w.t("shTabHost", { host }) : w.t("shTab", { title, host });
}

/**
 * Opens the dialog that shares tab `t` with a conversation. It names the tab, and shares it only at
 * the host the person saw: a tab that went to another host meanwhile is not shared, the dialog names
 * the new host, and the person's next press shares it there.
 */
export async function openShareDialog(t: Tab, d: ShareDeps): Promise<void> {
  const { conversations: known, problem } = await d.readKnown();
  const { w, dialogSlot } = d;
  const close = () => { if (dialogSlot.filled()) send(...dialogSlot.set(null)); };
  // Each offered by the window's names: a title two share carries its short id, an unknown one says so.
  const list = candidates(known, d.tabs()?.tabs ?? [], new Map(), () => "").map((c) => ({ id: c.id, title: d.nameOf(c.id) }));
  const which = text(tabWords(t, w));
  let seen = hostOf(t.url);
  send(...dialogSlot.set(shareDialog({
    w,
    conversations: list,
    note: problem,
    tab: which,
    shown: d.shown,
    close,
    submit: async (draft) => {
      const params = shareParams(t, draft);
      if (params === null) return null;
      const read = await d.current(t.id);
      // No fresh list: where the tab is now is unknown, so nothing is shared until the person presses again.
      if (!read.fresh) return w.t("shStale");
      // A tab no longer listed is shared still: the core refuses it in its own words.
      const now = read.tab;
      if (now !== undefined && hostOf(now.url) !== seen) {
        const was = seen;
        seen = hostOf(now.url);
        send(setText(which, tabWords(now, w)));
        return w.t("shMoved", { host: seen, was });
      }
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
