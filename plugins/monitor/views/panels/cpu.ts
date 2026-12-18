// Monitor's Dashboard panel `cpu` ("Papote's CPU"): Papote's CPU now, the computer's cores, and a
// sparkline (10 minutes in one column, an hour from two, with the busiest process), amber with the
// alert's bar while the CPU alert holds. Its name leads to Overview, or to the alert's culprit.
// Bundled into dist/panels/cpu.js by `pnpm build`.

import { sourcesFor } from "./health/poll.ts";
import { runPanel } from "./parts/lifecycle.ts";
import { buildMetric } from "./parts/single.ts";

runPanel({ sources: () => sourcesFor(["cpu"]), build: (env) => buildMetric(env, "cpu") });
