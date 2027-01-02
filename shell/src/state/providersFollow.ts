// The provider list followed app-wide (wiki: Providers): each `providers.changed` (a Detect from
// any window, one provider checked again for a plugin, a change of default, the Anthropic key
// moving) gives the chip's panel and the composer the pushed rows, and lists the chip's options
// again, since a provider's models may have come or gone. Nothing is written back: a conversation's
// chosen model, a draft and the saved default stay as they are. A change told while the socket was
// down is caught by the `hello` reloads of choices.ts and providerRows.ts. The Settings page and
// the no-provider dialog follow the notification themselves, while they are shown.

import type { ProvidersView } from "@bindings/ProvidersView";
import { refreshChoices } from "./choices";
import { connection } from "./client";
import { takeProviderRows } from "./providerRows";

/** What a change of the provider list does outside the Settings page. */
export function providersChanged(view: ProvidersView): void {
  takeProviderRows(view);
  refreshChoices();
}

let started = false;

/** Follows `providers.changed` from now on (main.tsx, once, before the connection opens). */
export function startProvidersFollow(): void {
  if (started) return;
  started = true;
  connection.onProvidersChanged(providersChanged);
}
