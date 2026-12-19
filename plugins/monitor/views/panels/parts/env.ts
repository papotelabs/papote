// What every Monitor panel for the Dashboard draws from (health, cpu, memory, disk, alerts): the
// polled state, the words and formats of the view's locale, the panel's width and the time.

import type { Formats } from "../../shared/format.ts";
import type { SharedWords } from "../../shared/strings.ts";
import type { PanelState } from "../health/poll.ts";
import type { HealthWords } from "../health/strings.ts";

export interface PanelEnv {
  state: PanelState;
  words: HealthWords;
  shared: SharedWords;
  formats: Formats;
  columns: number;
  /** Unix seconds. */
  now: number;
}
