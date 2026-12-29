// The drawn parts of an editable grid (gridEdit.ts holds the gestures): the move handle a cell's
// content places (`ui-grid-handle`), the corner grip the grid adds to each keyed cell, the outline
// of where a cell would go, the keys note and the live region. A cell passes its gestures down by
// context, so a handle deep in a panel's frame finds its own cell; a hosted view inside the cell
// gets none (RemoteView resets it), so a lent panel cannot move its host's cells.

import { Show, createContext, onCleanup, useContext, type JSX } from "solid-js";
import type { Spot } from "./gridGeometry";
import type { GestureHandlers } from "./gridEdit";
import { gridSay, outlineWord } from "./gridEditText";
import { GRID_GRIP, GRID_GRIP_PICKED, GRID_HANDLE, GRID_HANDLE_GRIP, GRID_HANDLE_LABEL, GRID_HANDLE_PICKED, GRID_HANDLE_TEXT, GRID_KEYS, GRID_KEYS_WORD, GRID_OUTLINE, GRID_OUTLINE_FOLD, GRID_OUTLINE_LOOK, GRID_OUTLINE_WORD, GRID_OUTLINE_WORD_AT } from "./gridEditLook";
import { Glyph } from "./Icon";
import { cx } from "./native";

/** What a cell of an editable grid gives the handle inside it. */
export interface GridCellEdit {
  /** The handle's gestures, or null while the cell cannot be moved (not editable, one column). */
  handle: () => GestureHandlers | null;
  /** Its cell is picked up by the keyboard. */
  picked: () => boolean;
  /** The cell's own `label`, what the handle moves; empty when the view gave none. */
  label: () => string;
}

/** The cell a `ui-grid-handle` is in; null outside an editable cell. */
export const GridCellEditContext = createContext<GridCellEdit | null>(null);

/** Gives `el` the gestures' listeners; `touchmove` not passive, so a held finger does not scroll the page. */
function listen(el: HTMLElement, h: () => GestureHandlers | null): void {
  const down = (e: PointerEvent) => { h()?.onPointerDown(e); };
  const key = (e: KeyboardEvent) => { h()?.onKeyDown(e); };
  const blur = () => { h()?.onBlur(); };
  const touch = (e: TouchEvent) => { h()?.onTouchMove(e); };
  el.addEventListener("pointerdown", down);
  el.addEventListener("keydown", key);
  el.addEventListener("blur", blur);
  el.addEventListener("touchmove", touch, { passive: false });
  onCleanup(() => {
    el.removeEventListener("pointerdown", down);
    el.removeEventListener("keydown", key);
    el.removeEventListener("blur", blur);
    el.removeEventListener("touchmove", touch);
  });
}

/**
 * A cell's move handle: a button in an editable grid, its text elsewhere. The button is named
 * after what it moves (`Move Runs`), as the grip is after what it resizes: the cell's `label`,
 * which is the title the handle shows, so the visible text stays in the name (WCAG 2.5.3). A cell
 * with no label leaves the name to the handle's own text.
 */
export function GridHandle(props: { children?: JSX.Element; "data-node"?: string }) {
  const cell = useContext(GridCellEditContext);
  const handlers = () => cell?.handle() ?? null;
  const name = () => {
    const label = cell?.label() ?? "";
    return label === "" ? undefined : gridSay("handle", { label });
  };
  return (
    <Show when={handlers() !== null} fallback={<span class={GRID_HANDLE_TEXT} data-node={props["data-node"]}>{props.children}</span>}>
      <button
        type="button"
        ref={(el) => { listen(el, handlers); }}
        class={cx(GRID_HANDLE, cell?.picked() === true && GRID_HANDLE_PICKED)}
        aria-label={name()}
        title={gridSay("handleTitle")}
        aria-pressed={cell?.picked() === true}
        data-node={props["data-node"]}
        data-grid-handle=""
      >
        <Glyph name="grip-vertical" class={GRID_HANDLE_GRIP} />
        <span class={GRID_HANDLE_LABEL}>{props.children}</span>
      </button>
    </Show>
  );
}

/** The corner grip of a keyed cell: drag it, or focus it and use the arrows. */
export function GridGrip(props: { label: string; handlers: GestureHandlers; picked: boolean; cell: string }) {
  return (
    <button
      type="button"
      ref={(el) => { listen(el, () => props.handlers); }}
      class={cx(GRID_GRIP, props.picked && GRID_GRIP_PICKED)}
      aria-label={gridSay("grip", { label: props.label })}
      aria-pressed={props.picked}
      title={gridSay("gripTitle")}
      data-grid-grip={props.cell}
    />
  );
}

/**
 * Where the cell would go: an outline over the grid's cells, with a word (never colour alone): a
 * move's at its top, a resize's at its bottom, clear of the cell's title and grip. `wordless`: the
 * keys note says the word instead ({@link GridKeys}).
 */
export function GridOutline(props: { spot: Spot; drawn: Spot; fits: boolean; mode: "move" | "resize"; locale: string; fold?: boolean; wordless?: boolean }) {
  const line = (start: number, span: number) => `${start} / span ${span}`;
  return (
    <div
      class={cx(GRID_OUTLINE, GRID_OUTLINE_WORD_AT[props.mode], props.fold !== false && GRID_OUTLINE_FOLD, props.fits ? GRID_OUTLINE_LOOK.fits : GRID_OUTLINE_LOOK.refused)}
      style={{ "--cell-col": line(props.drawn.column, props.drawn.columns), "--cell-row": line(props.drawn.row, props.drawn.rows) }}
      aria-hidden="true"
      data-grid-outline={props.fits ? "fits" : "refused"}
      data-mode={props.mode}
    >
      <Show when={props.wordless !== true}>
        <span class={props.fits ? GRID_OUTLINE_WORD.fits : GRID_OUTLINE_WORD.refused}>
          {outlineWord(props.mode, props.spot, props.fits, props.locale)}
        </span>
      </Show>
    </div>
  );
}

/**
 * The keys while the keyboard holds a cell, shown in it under its head. `word`: the outline's
 * word as its first line, for a gesture whose outline does not show it (the live region reads the
 * same step, so assistive software skips this copy).
 */
export function GridKeys(props: { label: string; mode: "move" | "resize"; word?: string }) {
  return (
    <div class={GRID_KEYS} role="note" data-grid-keys="">
      <Show when={props.word}>{(word) => <b class={GRID_KEYS_WORD} aria-hidden="true" data-grid-word="">{word()}</b>}</Show>
      {gridSay(props.mode === "move" ? "keysMove" : "keysResize", { label: props.label })}
    </div>
  );
}

/** The grid's live region: each step of a gesture and its result, read out, not shown. */
export function GridLive(props: { text: string }) {
  return (
    <p class="sr-only" role="status" aria-live="polite" data-grid-live="">
      {props.text}
    </p>
  );
}
