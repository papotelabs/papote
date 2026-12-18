// Monitor's Dashboard panel `memory` ("Papote's memory"): the memory Papote's processes hold, their
// share of the computer's, and a sparkline (10 minutes in one column, an hour from two, with the
// top consumer), amber while the memory or one-process alert holds. Its name leads to the Memory
// page, or to the alert's culprit. Bundled into dist/panels/memory.js by `pnpm build`.

import { sourcesFor } from "./health/poll.ts";
import { runPanel } from "./parts/lifecycle.ts";
import { buildMetric } from "./parts/single.ts";

runPanel({ sources: () => sourcesFor(["memory"]), build: (env) => buildMetric(env, "memory") });
