// The Mockups tab (wiki: Mockups plugin › The tab), run by the shell in a Web Worker. It reads the
// mockups when it starts, when the address changes, and when the backend says `changed` (a write by
// the tab, the pane or an agent's tool). There is no watcher: a file changed outside Papote shows on
// Refresh or the next visit.

import { runTab } from "@papote/plugin-common/hosting";
import { MockupsTab } from "./mockupsTab.ts";

runTab((locale) => new MockupsTab(locale));
