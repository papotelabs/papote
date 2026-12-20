// The Mammouth plugin's panel for the Dashboard (`dashboard.panel` `status`, titled Mammouth): the
// panel the key-based provider plugins share (@papote/plugin-common/keyed), started with what
// this plugin is. Bundled into dist/views/panel.js.

import { startPanel } from "@papote/plugin-common/keyed";
import { PLUGIN } from "./plugin.ts";

startPanel(PLUGIN);
