// The reads again every `statusRefreshMinutes` while the view is shown (a running view keeps its
// plugin from the idle stop). The setting comes from the backend (`settings.read`), and again in
// its `settings` event when the person changes it. The SDK's poller does the timing: it reads only
// while the view is shown, reads at once when it is shown again, and never twice at once.

import { onViewEvent, poller } from "../view/index.js";
import { readRefreshMinutes } from "./draw.js";
import { DEFAULT_REFRESH_MINUTES, refreshMinutesOf, SETTINGS_EVENT } from "./types.js";

/**
 * Calls `tick` every `statusRefreshMinutes`; `minutes` is called with the interval when it is set.
 * `name` is the plugin's, for the log of a failed refresh. Needs a running view (`onInit` or later).
 */
export function startRefresher(name: string, tick: () => unknown, minutes: (m: number) => void): void {
  let every = DEFAULT_REFRESH_MINUTES;
  const poll = poller<undefined>({
    read: async () => { await tick(); return undefined; },
    onAnswer: () => undefined,
    onError: (e) => { console.error("%s: the refresh failed", name, e); },
    everyMs: () => every * 60_000,
    readOnStart: false,
  });
  const set = (m: number) => {
    every = m;
    // A new interval counts from now.
    poll.stop();
    poll.start();
    minutes(m);
  };
  onViewEvent(SETTINGS_EVENT, (data) => {
    const m = refreshMinutesOf(data);
    if (m !== null) set(m);
  });
  set(DEFAULT_REFRESH_MINUTES);
  void readRefreshMinutes().then((v) => {
    const m = refreshMinutesOf(v);
    if (m !== null && m !== DEFAULT_REFRESH_MINUTES) set(m);
  });
}
