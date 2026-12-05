// The reads again every `statusRefreshMinutes` while the view is shown (a running view keeps its
// plugin from the idle stop). The setting comes from the backend (`settings.read`), and again in
// its `settings` event when the person changes it.

import { onViewEvent } from "@papote/plugin/view";
import { DEFAULT_REFRESH_MINUTES, refreshMinutesOf, SETTINGS_EVENT } from "../shared/types.ts";
import { readRefreshMinutes } from "./draw.ts";

/** Calls `tick` every `statusRefreshMinutes`; `minutes` is called with the interval when it is set. */
export function startRefresher(tick: () => unknown, minutes: (m: number) => void): void {
  let timer: ReturnType<typeof setInterval> | null = null;
  const every = (m: number) => {
    if (timer !== null) clearInterval(timer);
    timer = setInterval(() => void tick(), m * 60_000);
    minutes(m);
  };
  onViewEvent(SETTINGS_EVENT, (data) => {
    const m = refreshMinutesOf(data);
    if (m !== null) every(m);
  });
  every(DEFAULT_REFRESH_MINUTES);
  void readRefreshMinutes().then((v) => {
    const m = refreshMinutesOf(v);
    if (m !== null && m !== DEFAULT_REFRESH_MINUTES) every(m);
  });
}
