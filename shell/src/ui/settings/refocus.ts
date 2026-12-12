// The focus after a save, for the settings editors that save at once on each change (LevelRules,
// RiskSizes, WorkspaceLevels): their rows are kept through the save, but the control pressed was
// disabled while it ran, and a browser then drops the focus to the page. Once the save is over, the
// focus goes back to that control, or to the one `pick` names (a moved row's button).

import { createEffect, on } from "solid-js";

/** What gets the focus back: the element, read once the save is over. */
export type FocusPick = () => Element | null | undefined;

/**
 * Watches `busy`; the function it gives is called just before a save starts, with what should
 * be focused once it is over (the control focused now, by default). The focus is moved only when
 * it was lost to the page or is still inside `scope`, never away from where the person took it.
 */
export function createRefocus(busy: () => boolean, scope: () => Element | undefined): (pick?: FocusPick) => void {
  let pending: FocusPick | null = null;
  createEffect(on(busy, (now) => {
    if (now || pending === null) return;
    const el = pending();
    pending = null;
    const active = document.activeElement;
    const lost = active === null || active === document.body || scope()?.contains(active) === true;
    if (lost && el instanceof HTMLElement && el.isConnected) el.focus();
  }, { defer: true }));
  return (pick) => {
    const pressed = document.activeElement;
    pending = pick ?? (() => pressed);
  };
}
