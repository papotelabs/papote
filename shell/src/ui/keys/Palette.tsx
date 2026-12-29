// The header search, the Ctrl K palette (mockups search/redo 1 to 5): a modal <dialog> dropping
// from the top (a sheet the window's width under regular), its field (with the kind narrowed to,
// as a token), the kinds (PaletteKinds.tsx), the list (PaletteList.tsx) and the footer
// (PaletteNotes.tsx). A combobox driving its listbox: ↑↓ choose, Enter runs (settling the list
// first: it runs what is drawn), Tab and Shift+Tab go to the next and previous kind, Backspace in
// an empty field goes back to All, Esc closes; a result's own `shortcut` runs it from anywhere.
// Once plugin code ran in the window, Enter, a shortcut and a click on a row run something only
// when they are the person's own press (ui/lib/trustedPress.ts); `data-palette` makes the dialog a
// press zone, where the document's guard drops a script's events first.

import { Show, createEffect, createMemo, on } from "solid-js";
import { pressBinding, sameKeys } from "../../keys/chord";
import { chipCount } from "../../keys/kindResults";
import { onMac } from "../../plugins/keys";
import { keyPlace } from "../../state/keymap";
import {
  closePalette, movePaletteSelection, narrowPalette, narrowPaletteBy, paletteFound, paletteKinds, paletteNarrowed, paletteOpen,
  paletteQuery, paletteRows, paletteSelected, setPaletteQuery, settleForEnter,
} from "../../state/palette";
import { workspaceName } from "../../state/paletteNameHits";
import { runHit } from "../../state/paletteRun";
import { ps } from "../../state/paletteStrings";
import { IconButton, LucideIcon } from "../lib";
import { pressCounts } from "../lib/trustedPress";
import { DIALOG, FIELD_ROW, INPUT, PANEL, TOKEN } from "./paletteLook";
import { PaletteKinds } from "./PaletteKinds";
import { PaletteList, rowId } from "./PaletteList";
import { PaletteFoot } from "./PaletteNotes";

export function Palette() {
  const mac = onMac();
  let dialog: HTMLDialogElement | undefined;
  let input: HTMLInputElement | undefined;
  let returnTo: Element | null = null;

  const narrowedKind = createMemo(() => paletteKinds().find((k) => k.id === paletteNarrowed()) ?? null);
  /** The row Enter runs, by key: a fresher copy of the same row (a late detail) is the same. */
  const selectedKey = createMemo(() => paletteSelected()?.key);
  const selectedIndex = createMemo(() => {
    const key = selectedKey();
    return key === undefined ? -1 : paletteRows().findIndex((h) => h.key === key);
  });
  /** What a screen reader hears when the kind changes: the kind and what it found. */
  const kindNews = () => {
    const k = narrowedKind();
    if (k === null) return ps("live.all");
    const c = chipCount(paletteFound().get(k.id), paletteQuery());
    if (c.count === null) return ps("live.kind", { kind: k.label });
    return ps(c.atLeast ? "chip.countAtLeast" : "chip.count", { kind: k.label, count: c.count });
  };
  const focusField = () => { input?.focus(); };
  const placeholder = () => {
    const ws = keyPlace().workspace;
    return ws === null ? ps("placeholder.none") : ps("placeholder", { workspace: workspaceName(ws) });
  };

  createEffect(on(paletteOpen, (isOpen) => {
    if (!dialog) return;
    if (isOpen && !dialog.open) {
      returnTo = document.activeElement;
      dialog.showModal();
      focusField();
    } else if (!isOpen && dialog.open) {
      dialog.close();
      if (returnTo instanceof HTMLElement && returnTo.isConnected) returnTo.focus();
      returnTo = null;
    }
  }));
  // The chosen row stays in view: when it moves, and when another row takes its place (a new list
  // replacing a scrolled one, its first row chosen at the same index).
  createEffect(on([selectedIndex, selectedKey], ([i]) => {
    if (i >= 0) document.getElementById(rowId(i))?.scrollIntoView({ block: "nearest" });
  }));

  // A row chosen on a list the new text replaced runs only when the new list holds it.
  const runSelected = () => {
    const hit = settleForEnter();
    if (hit) void runHit(hit);
  };
  /** Whether a key on the field is the person's own (ui/lib/trustedPress.ts): a script's runs nothing. */
  const pressed = (e: KeyboardEvent) => input !== undefined && pressCounts(e, input);
  const onKey = (e: KeyboardEvent & { currentTarget: HTMLInputElement }) => {
    if (e.isComposing) return;
    const plain = !e.altKey && !e.ctrlKey && !e.metaKey;
    if ((e.key === "ArrowDown" || e.key === "ArrowUp") && plain) {
      e.preventDefault();
      movePaletteSelection(e.key === "ArrowDown" ? 1 : -1);
    } else if (e.key === "Enter" && plain && !e.shiftKey) {
      e.preventDefault();
      if (pressed(e)) runSelected();
    } else if (e.key === "Tab" && plain) {
      e.preventDefault();
      narrowPaletteBy(e.shiftKey ? -1 : 1);
    } else if (e.key === "Backspace" && plain && e.currentTarget.value === "" && paletteNarrowed() !== null) {
      e.preventDefault();
      narrowPalette(null);
    } else {
      // A result's own key (`Alt+Enter`: find in the open file) runs it wherever the selection is.
      const press = pressBinding(e, mac);
      if (press === null) return;
      const hit = paletteRows().find((h) => h.ref.type === "result" && h.keys !== null && sameKeys(h.keys, press, mac));
      if (hit) {
        e.preventDefault();
        if (pressed(e)) void runHit(hit);
      }
    }
  };
  return (
    <dialog
      ref={dialog}
      class={DIALOG}
      data-palette
      data-key-scope="palette"
      aria-label={ps("label")}
      onCancel={(e) => {
        e.preventDefault();
        closePalette();
      }}
      onClick={(e) => { if (e.target === e.currentTarget) closePalette(); }}
    >
      <div class={PANEL} id="palette">
        <div class={FIELD_ROW}>
          <LucideIcon name="search" />
          <Show when={narrowedKind()}>
            {(k) => (
              <span class={TOKEN} data-part="kind-token">
                <LucideIcon name={k().icon} />
                {k().label}
                <IconButton icon="x" size="small" label={ps("kind.remove")} tabindex={-1} data-action="all-kinds" onPress={() => { narrowPalette(null); focusField(); }} />
              </span>
            )}
          </Show>
          <input
            ref={input}
            class={INPUT}
            type="text"
            role="combobox"
            aria-label={ps("label")}
            aria-expanded={paletteOpen()}
            aria-controls="palette-list"
            aria-autocomplete="list"
            aria-activedescendant={selectedIndex() >= 0 ? rowId(selectedIndex()) : undefined}
            autocomplete="off"
            spellcheck={false}
            placeholder={placeholder()}
            value={paletteQuery()}
            onInput={(e) => { setPaletteQuery(e.currentTarget.value); }}
            onKeyDown={onKey}
          />
          <IconButton icon="x" label={ps("close")} data-action="close-palette" onPress={() => { closePalette(); }} />
        </div>
        <PaletteKinds onPicked={focusField} />
        <output class="sr-only" aria-live="polite" data-part="kind-news">{kindNews()}</output>
        <PaletteList onPicked={focusField} />
        <PaletteFoot />
      </div>
    </dialog>
  );
}
