// The desktop app's system-wide keys, kept in step with the keymap of the workspace on screen
// (state/globalKeys.ts), and the app's `global-key` event, which runs the command. Mounted by
// KeymapHost in the Tauri app only; draws nothing. Leaving (the window's shell torn down)
// releases every key it holds.

import { createEffect, onCleanup, onMount } from "solid-js";
import { noteInput } from "../../capture/grant";
import { heldCaptures } from "../../capture/held";
import { captureText } from "../../capture/strings";
import { keyLabel, onMac } from "../../plugins/keys";
import { GLOBAL_KEY_EVENT, createGlobalKeySync, handleGlobalKey, wantedGlobalKeys } from "../../state/globalKeys";
import { keyPlace, keys, overrides } from "../../state/keymap";
import { currentSearch } from "../../state/router";
import { tauriBridge } from "../../state/tauriBridge";
import { toasts } from "../../state/toasts";

/** The toasts' owner, so one about the same key replaces the last. */
const OWNER = {};
const FROM = captureText("key.from");

export function GlobalKeyHost() {
  const sync = createGlobalKeySync(tauriBridge, {
    taken: (binding) => {
      const text = captureText("key.taken", { keys: keyLabel(binding, onMac()) });
      toasts.pushView(OWNER, `taken:${binding}`, FROM, { text, tone: "warning" }, null);
    },
    failed: (title, reason) => {
      toasts.pushView(OWNER, `failed:${title}`, FROM, { text: captureText("key.failed", { title, reason }), tone: "danger", cause: reason }, null);
    },
  });

  // Until the bindings are read, the keys are not known: a cleared key would be held for a moment.
  createEffect(() => {
    if (keys.status !== "ready") return;
    void sync.apply(wantedGlobalKeys(keyPlace().commands, overrides()));
  });

  onMount(() => {
    let stop: (() => void) | null = null;
    let gone = false;
    void tauriBridge()
      .then((bridge) => bridge.listen(GLOBAL_KEY_EVENT, (payload) => {
        const place = keyPlace();
        handleGlobalKey(payload, {
          workspace: place.workspace,
          commands: place.commands,
          context: () => ({ route: `${window.location.pathname}${currentSearch()}` }),
          hold: (workspace, plugin, info) => { heldCaptures.hold(workspace, plugin, info); },
          noteInput: () => { noteInput(); },
          failed: (title, message) => {
            toasts.pushView(OWNER, `capture:${title}`, FROM, { text: captureText("error.captureScreen", { reason: message }), tone: "danger", cause: message }, null);
          },
        });
      }))
      .then((unlisten) => {
        if (gone) unlisten();
        else stop = unlisten;
      }, (error: unknown) => {
        console.error("The system-wide key's event could not be heard:", error);
      });
    onCleanup(() => {
      gone = true;
      stop?.();
      void sync.apply(new Map());
    });
  });

  return null;
}
