// The Diagnostics panel for the Dashboard (`dashboard.panel` `diagnostics`):
// typescript-language-server's state, its errors and warnings and its first problems. The panel is
// shared with the Rust plugin (@papote/plugin-common/diagnostics); the backend's answer names the
// server. Bundled into dist/panels/diagnostics.js by `pnpm build`.

import { diagnosticsPanel } from "@papote/plugin-common/diagnostics";

diagnosticsPanel();
