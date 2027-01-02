// The parts of the Browser tab's window (tab.ts) that say how far to trust the shown tab and who
// else uses it: the address bar's site mark, the share chip and the banner (banner.ts words them).
// Each is redrawn only when what it says changed.

import { el, text, type MutationRecord } from "@papote/plugin/view";
import { bannerNode, bannerOf, chipOf } from "./banner.ts";
import { siteKind, siteMark } from "./chromeModel.ts";
import type { LoadProblem } from "./loadError.ts";
import type { Slot } from "./slot.ts";
import type { Words } from "./strings.ts";
import type { Tab } from "./tabsModel.ts";

/** The chip's widest, in rem: past it its words are cut, and the banner says them whole. */
const CHIP_MAX_REM = 16;

/** What the parts are drawn from. */
export interface WhoState {
  w: Words;
  tab: Tab | undefined;
  /** What the shown tab failed to load: its page earns no reassuring mark. */
  problem: LoadProblem | null;
  /** The bar shows a load under way that is not the page on screen (tabStates.ts `unloaded`): no mark vouches for it. */
  unloaded: boolean;
  /** The window is narrow (`compact`): the chip gives way, so the address bar keeps its room. */
  compact: boolean;
  nameOf(conversation: string): string;
}

/** What the banner's buttons do, for the tab they were drawn for. */
export interface WhoActions {
  /** Gives `conversation`, which reads the tab, control of it. */
  allow(tab: string, conversation: string): void;
  /** Ends every share of the tab. */
  stop(tab: string): void;
}

/** The parts in their slots: `draw` answers the records that bring them to the state, `again` has the next draw rebuild their words. */
export function whoParts(slots: { site: Slot; chip: Slot; banner: Slot }, act: WhoActions): { draw(out: MutationRecord[], s: WhoState): void; again(): void } {
  let siteKey = "";
  let chipKey: string | null | undefined = null;
  let bannerKey: string | null = null;
  return {
    again: () => { siteKey = ""; chipKey = undefined; bannerKey = null; },
    draw(out, { w, tab, problem, unloaded, compact, nameOf }) {
      const kind = siteKind(unloaded ? "" : (tab?.url ?? ""), problem);
      if (kind !== siteKey) {
        siteKey = kind;
        const mark = siteMark(kind);
        out.push(...slots.site.set(kind === "none" ? null : el("ui-badge", { icon: mark.icon, tone: mark.tone }, [text(w.t(mark.word))])));
      }
      const chip = compact ? null : chipOf(tab, w, nameOf);
      const nextChip = chip === null ? null : JSON.stringify(chip);
      if (nextChip !== chipKey) {
        chipKey = nextChip;
        out.push(...slots.chip.set(chip === null ? null : el("ui-chip", { icon: chip.icon, tone: chip.tone, label: chip.text, maxWidth: CHIP_MAX_REM })));
      }
      const banner = bannerOf(tab, w, nameOf);
      if ((banner?.key ?? null) === bannerKey) return;
      bannerKey = banner?.key ?? null;
      const id = tab?.id ?? "";
      out.push(...slots.banner.set(banner === null ? null : bannerNode(banner, { allow: (conversation) => { act.allow(id, conversation); }, stop: () => { act.stop(id); } })));
    },
  };
}
