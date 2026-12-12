// Whether a tooltip may show while its anchor opens a popover or a menu (ui/lib/Dialog.tsx's
// Tooltip): never while it is open, where it would cover the panel (a filter field under a
// top-bar chip), and not again after it closed until the pointer comes back over the anchor
// (focus returning to the anchor does not bring it back). Pure, so it is tested without a page.

export class TipGate {
  private held = false;

  /** `expanded`: whether the anchor's popover or menu is open now (its `aria-expanded`). */
  constructor(private readonly expanded: () => boolean) {}

  /** The anchor's popover or menu opened: the tooltip hides and stays hidden. */
  opened(): void {
    this.held = true;
  }

  /** The pointer came over the anchor: it may show again, unless the panel is still open. */
  pointerEntered(): void {
    if (!this.expanded()) this.held = false;
  }

  /** Focus left the anchor with nothing open: the next keyboard focus may show it. */
  focusLeft(): void {
    if (!this.expanded()) this.held = false;
  }

  /** Whether it may show now. */
  mayShow(): boolean {
    if (this.expanded()) this.held = true;
    return !this.held;
  }
}
