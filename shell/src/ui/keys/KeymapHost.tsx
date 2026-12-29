// The window's keymap (wiki: Plugin manifest, "Keys and focus scopes"): Mod+K and Mod+, are the
// shell's before anything else sees them; any other key goes, after the focused element had its
// chance (a view's node keys, the editor's own keymap), to the command of the innermost focus
// scope that has one. Also draws the palette. One per window, in App.

import { Show, createEffect, createMemo, onCleanup, onMount } from "solid-js";
import { armChord, takeChord } from "../../editor/chords";
import { pressBinding, sameKeys } from "../../keys/chord";
import { blocksInText, resolveKey, scopeChain } from "../../keys/keymap";
import { onMac } from "../../plugins/keys";
import { hostCommands } from "../../state/hostCommands";
import { keyPlace, overrides, pluginRunnable, setKeyPlace } from "../../state/keymap";
import { closePalette, paletteContext, togglePalette } from "../../state/palette";
import { commandList, pluginList, searchProviders, usePlugins, useWorkFacts } from "../../state/plugins";
import { currentSearch } from "../../state/router";
import { SETTINGS_COMMAND, shellCommands } from "../../state/shellCommands";
import { isTauri } from "../../state/external";
import { GlobalKeyHost } from "./GlobalKeyHost";
import { Palette } from "./Palette";

/** Inputs that take no typing: keys pressed there are not typing either. */
const NOT_TYPED = new Set(["button", "checkbox", "radio", "submit", "reset", "range", "color", "file", "image"]);

/** Whether a key pressed in `el` is typing (a text field, a select, an editable element). */
export function isTextField(el: Element | null): boolean {
  if (!el) return false;
  if (el instanceof HTMLInputElement) return !NOT_TYPED.has(el.type);
  if (el instanceof HTMLTextAreaElement || el instanceof HTMLSelectElement) return true;
  return el instanceof HTMLElement && el.isContentEditable;
}

/** The key recorder of Settings › Keyboard shortcuts takes every key, the reserved ones too. */
function recording(el: Element | null): boolean {
  return el?.closest("[data-key-recorder]") != null;
}

/** A modal dialog other than the palette is open: the page behind it takes no command. */
function modalOpen(): boolean {
  return document.querySelector("dialog[open]:not([data-palette])") !== null;
}

export function KeymapHost(props: { workspace: string | null }) {
  const plugins = usePlugins(() => props.workspace);
  const facts = useWorkFacts(() => plugins().data);
  const commands = createMemo(() => {
    const ws = props.workspace;
    const own = shellCommands(ws);
    // What power plugins' page code added (`papote.commands.add`): only while their interface changes are on.
    const added = hostCommands();
    if (ws === null) return [...own, ...added];
    return [...own, ...commandList(plugins().data, facts()).map((c) => pluginRunnable(ws, c)), ...added];
  });
  const providers = createMemo(() => (props.workspace === null ? [] : searchProviders(plugins().data, facts())));
  const added = createMemo(() => pluginList(plugins().data).filter((p) => p.added !== null).map((p) => ({ id: p.id, name: p.name })));
  createEffect(() => { setKeyPlace({ workspace: props.workspace, commands: commands(), providers: providers(), plugins: added() }); });

  onMount(() => {
    const mac = onMac();
    const here = () => ({ route: `${window.location.pathname}${currentSearch()}` });
    // Capture: the reserved keys reach no view, no editor and no field. Behind a modal dialog (Delete
    // workspace, Unlock, the pre-flight) they do nothing, as the other commands do.
    const reserved = (e: KeyboardEvent) => {
      if (e.defaultPrevented || e.isComposing) return;
      const target = e.target instanceof Element ? e.target : null;
      if (recording(target) || modalOpen()) return;
      const press = pressBinding(e, mac);
      if (press === null) return;
      // The key after Ctrl+K pressed in a code editor: one of its chords (Ctrl+K Ctrl+F …), run once the palette is closed.
      const chord = takeChord(press, (a, b) => sameKeys(a, b, mac));
      if (chord) {
        e.preventDefault();
        e.stopPropagation();
        closePalette();
        chord();
      } else if (sameKeys(press, "Mod+K", mac)) {
        e.preventDefault();
        e.stopPropagation();
        armChord(target);
        togglePalette();
      } else if (sameKeys(press, "Mod+,", mac)) {
        e.preventDefault();
        e.stopPropagation();
        closePalette();
        void keyPlace().commands.find((c) => c.def === SETTINGS_COMMAND)?.run(here(), "key");
      }
    };
    // Bubble: what the focused element did not take.
    const command = (e: KeyboardEvent) => {
      if (e.defaultPrevented || e.isComposing) return;
      const target = e.target instanceof Element ? e.target : null;
      if (recording(target)) return;
      const press = pressBinding(e, mac);
      if (press === null) return;
      const list = keyPlace().commands;
      const defs = list.map((c) => c.def);
      const inText = isTextField(target);
      // Back and Forward never fire from a field, but the browser's own Back on their key must
      // not leave the page either; the field had its turn already (this listener bubbles).
      if (inText && blocksInText(defs, overrides(), press, mac)) e.preventDefault();
      const inPalette = target?.closest("[data-palette]") != null;
      if (!inPalette && modalOpen()) return;
      const def = resolveKey(defs, overrides(), scopeChain(target), press, inText, mac);
      const found = def ? list.find((c) => c.def === def) : undefined;
      if (!found) return;
      e.preventDefault();
      // A held key runs its command once; its repeats are only kept from the browser.
      if (e.repeat) return;
      const context = inPalette ? paletteContext() : here();
      if (inPalette) closePalette();
      void found.run(context, "key");
    };
    window.addEventListener("keydown", reserved, true);
    document.addEventListener("keydown", command);
    onCleanup(() => {
      window.removeEventListener("keydown", reserved, true);
      document.removeEventListener("keydown", command);
    });
  });

  return (
    <>
      <Palette />
      <Show when={isTauri()}><GlobalKeyHost /></Show>
    </>
  );
}
