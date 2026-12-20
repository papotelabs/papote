// Monitor's panel for the Dashboard `health` ("Papote's health"; wiki: Monitor plugin › The
// Dashboard panel, mockup monitor-plugin#dashboard): the first alert that holds, CPU, memory and
// disk rows, and the footer. `config.rows` picks which of CPU, memory and disk it shows (all three
// when absent; health/model.ts `readContext`); the panel has no control to change it. The
// lifecycle, polling and width rules every Monitor panel shares are in parts/lifecycle.ts.
// Bundled into dist/panels/health.js by `pnpm build`.

import { buildPanel } from "./health/draw.ts";
import { sourcesFor } from "./health/poll.ts";
import { runPanel } from "./parts/lifecycle.ts";

runPanel({
  sources: (ctx) => sourcesFor(ctx.rows),
  shape: (ctx) => ctx.rows.join(","),
  build: (env, ctx) => buildPanel(env, ctx.rows),
});
