// Where the focus goes when two regions take turns in a narrow box (a tab's pane and its page,
// ui/frame/paneTurns.ts; a `ui-splitter` with `narrow`, Splitter.tsx's SplitView): one behaviour
// for both. The list coming back takes the focus back to the control it left there, else its
// selected row, else its first control, else itself; the page taking over takes it itself.

/** The width under which two regions take turns, in rem (the classes write it out: `@max-[40rem]`). */
export const TURNS_BELOW_REM = 40;

const FOCUSABLE = 'button:not([disabled]), a[href], input:not([disabled]), textarea:not([disabled]), select:not([disabled]), [tabindex]:not([tabindex="-1"])';

/** The list's control to focus when it comes back: `cameFrom` while it is still in it, else its selected row, its first control, or the list's box. */
export function listFocusTarget(list: HTMLElement | null, cameFrom: HTMLElement | null): HTMLElement | null {
  if (list === null) return null;
  if (cameFrom?.isConnected === true && list.contains(cameFrom)) return cameFrom;
  return list.querySelector<HTMLElement>('[aria-selected="true"][tabindex]') ?? list.querySelector<HTMLElement>(FOCUSABLE) ?? list;
}

/** Whether a box `width` px wide, the root's font at `remPx`, is narrow enough for its regions to take turns. Pure. */
export function turnsAt(width: number, remPx: number): boolean {
  return width > 0 && width < TURNS_BELOW_REM * (remPx > 0 ? remPx : 16);
}

/** The root's font size in px (a `rem`). */
export function rootRem(): number {
  return Number.parseFloat(getComputedStyle(document.documentElement).fontSize) || 16;
}
