// Monitor's Dashboard panel `disk` ("Papote's disk"): the free space on the data folder's drive,
// the data folder's size and how full the drive is, amber while the disk alert holds. Its name
// leads to the Disk page. Bundled into dist/panels/disk.js by `pnpm build`.

import { sourcesFor } from "./health/poll.ts";
import { runPanel } from "./parts/lifecycle.ts";
import { buildMetric } from "./parts/single.ts";

runPanel({ sources: () => sourcesFor(["disk"]), build: (env) => buildMetric(env, "disk") });
