// The window's keymap (wiki: Plugin manifest, "Keys and focus scopes"): Mod+K and Mod+, are the
// shell's before anything else sees them; any other key goes, after the focused element had its
// chance (a view's node keys, the editor's own keymap), to the command of the innermost focus
// scope that has one. Also draws the palette. One per window, in App.

import { Show, createEffect, createMemo, onCleanup, onMount } from "solid-js";
import { armChord, takeChord } from "../../editor/chords";
import { pressBinding, sameKeys } from "../../keys/chord";
import { blocksInText, resolveKey, scopeChain } from "../../keys/keymap";
import { fallbackChain, forgetScope, noteScope, onNothing } from "../../keys/lastScope";
import { isTextField } from "../../keys/typing";
import { noteCommandKey } from "../lib/focusGate";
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
      // A character key in read-only text (a diff, a read-only editor) types nothing: it is no typing.
      const inText = isTextField(target, press);
      // Back and Forward never fire from a field, but the browser's own Back on their key must
      // not leave the page either; the field had its turn already (this listener bubbles).
      if (inText && blocksInText(defs, overrides(), press, mac)) e.preventDefault();
      const inPalette = target?.closest("[data-palette]") != null;
      if (!inPalette && modalOpen()) return;
      // The focus on nothing (the focused element was redrawn away): a character key falls back to the last scope.
      const chain = (onNothing(target) ? fallbackChain(press, window.location.pathname) : null) ?? scopeChain(target);
      const def = resolveKey(defs, overrides(), chain, press, inText, mac);
      const found = def ? list.find((c) => c.def === def) : undefined;
      if (!found) return;
      e.preventDefault();
      // A held key runs its command once; its repeats are only kept from the browser.
      if (e.repeat) return;
      // The person's own key ran this plugin's command: its views may move the focus a moment (focusGate.ts).
      if (e.isTrusted && found.plugin !== undefined) noteCommandKey(found.plugin.id);
      const context = inPalette ? paletteContext() : here();
      if (inPalette) closePalette();
      void found.run(context, "key");
    };
    // Capture: where the person focuses or presses, before a handler of the page stops it.
    const note = (e: Event) => { noteScope(e.target, window.location.pathname); };
    window.addEventListener("keydown", reserved, true);
    document.addEventListener("keydown", command);
    document.addEventListener("focusin", note, true);
    document.addEventListener("pointerdown", note, true);
    onCleanup(() => {
      window.removeEventListener("keydown", reserved, true);
      document.removeEventListener("keydown", command);
      document.removeEventListener("focusin", note, true);
      document.removeEventListener("pointerdown", note, true);
      forgetScope();
    });
  });

  return (
    <>
      <Palette />
      <Show when={isTauri()}><GlobalKeyHost /></Show>
    </>
  );
}
