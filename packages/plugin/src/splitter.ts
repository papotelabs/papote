// `ui-splitter`: two regions and the bar between them (wiki: Remote rendering).

/**
 * Two regions and a bar between them that resizes them: the first two children are the regions,
 * side by side (`direction` `row`, the default) or stacked (`column`); others are not drawn.
 * `value`: the first region's share in percent (50 when absent), kept within `min` and `max` (10
 * and 90 when absent). The bar is dragged, or focused and moved by the arrow keys (Shift: by
 * 10), Home and End; the shell shows the size at once and sends `change` when a drag ends or a
 * key moves it. `label`: the bar's accessible name.
 *
 * `narrow`: while the splitter itself is under 40rem wide (the width under which a tab's side
 * pane and its page take turns), the two regions take turns too: only the region it names shows,
 * filling the splitter, and the bar is not drawn; the other stays mounted (its scroll and what was
 * typed kept), out of the tab order and of what assistive software reads. The view sets it to
 * `second` when the person opens something from the first region (a file from a list) and back
 * to `first` from a button of its own ("Back to …"). When it changes while narrow, the focus
 * moves to the region now shown: back to the control it left there, else its selected row or
 * first control (`first`), or the region itself (`second`). The shell sends `narrow` once it first
 * measures the splitter and each time its width crosses 40rem, so the view shows its button back
 * only while narrow. Without `narrow` the splitter acts as before and sends no `narrow`.
 */
export interface SplitterProps {
  label: string;
  value?: number;
  min?: number;
  max?: number;
  direction?: "row" | "column";
  narrow?: "first" | "second";
}
