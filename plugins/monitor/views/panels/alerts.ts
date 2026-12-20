// Monitor's Dashboard panel `alerts` ("Monitor's alerts"): every alert that holds, each with what
// crossed, for how long, its culprit and "Show it"; "All normal · N processes" when none does; and
// "Open Monitor". Bundled into dist/panels/alerts.js by `pnpm build`.

import { ALERTS_PANEL_SOURCES } from "./health/poll.ts";
import { runPanel } from "./parts/lifecycle.ts";
import { buildAlerts } from "./parts/single.ts";

runPanel({ sources: () => ALERTS_PANEL_SOURCES, build: buildAlerts });
