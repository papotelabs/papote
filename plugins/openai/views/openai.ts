// The OpenAI tab (`shell.tab` `openai`): the tab the key-based provider plugins share
// (@papote/plugin-common/keyed), started with what this plugin is. Bundled into
// dist/views/openai.js.

import { startTab } from "@papote/plugin-common/keyed";
import { PLUGIN } from "./plugin.ts";

startTab(PLUGIN);
