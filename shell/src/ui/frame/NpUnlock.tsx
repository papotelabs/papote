// Unlock… on a row of "No AI provider found" whose key the locked secret store hides: the app's one
// unlock prompt (state/unlockPrompt.ts), as the Providers page's row opens it. Once the store is
// unlocked, here or anywhere else, Detect runs again by itself (`detectAfterUnlock`, the Providers
// page's rule), so the row and the dialog update. Not now gives the focus back to this button (the
// prompt's Dialog does); when the row is redrawn without it, the focus goes to `onGone`'s target.

import type { ProviderStatus } from "@bindings/ProviderStatus";
import type { ProvidersView } from "@bindings/ProvidersView";
import { createEffect, on, onCleanup } from "solid-js";
import { detectAfterUnlock, rowFix } from "../../state/providers";
import { pt } from "../../state/providerStrings";
import { useSecrets } from "../../state/secrets";
import { askUnlock } from "../../state/unlockPrompt";
import { Button } from "../lib";

export function NpUnlock(props: { row: ProviderStatus; view: () => ProvidersView | null; onUnlocked: () => void; onGone: () => void }) {
  const secrets = useSecrets();
  createEffect(on(() => secrets().data?.status.locked, (now, before) => {
    if (detectAfterUnlock(before, now, props.view())) props.onUnlocked();
  }));
  let button: HTMLButtonElement | undefined;
  // Detect redraws the rows: a focus left on this button would fall to the page.
  onCleanup(() => { if (button !== undefined && document.activeElement === button) queueMicrotask(props.onGone); });
  const secret = () => {
    const fix = rowFix(props.row);
    return fix?.kind === "unlock" ? fix.secret : `secret:${props.row.id}/apiKey`;
  };
  return (
    <Button
      icon="lock"
      ref={(el: HTMLButtonElement) => { button = el; }}
      class="mbs-1 self-start"
      aria-label={pt("fix.unlockLabel", { provider: props.row.label })}
      data-np="unlock"
      data-unlock={props.row.id}
      onPress={() => { askUnlock({ plugin: props.row.label, secret: secret() }); }}
    >
      {pt("fix.unlock")}
    </Button>
  );
}
