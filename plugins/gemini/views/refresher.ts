// The reads again every `statusRefreshMinutes` while the view is shown: the shared refresher
// (`@papote/plugin/provider`), named for this plugin's log.

import { startRefresher as startProviderRefresher } from "@papote/plugin/provider";

/** Calls `tick` every `statusRefreshMinutes`; `minutes` is called with the interval when it is set. */
export const startRefresher = (tick: () => unknown, minutes: (m: number) => void): void => startProviderRefresher("gemini", tick, minutes);
