// The Git tab (wiki: Git plugin › The tab and the panes), run by the shell in a Web Worker. It
// reads the repository when it starts, when the address changes (another file, the tab shown
// again), on Refresh, and when another of Git's views read something new (the notice `changes`
// with a fingerprint it has not seen) or a branch moved (`branch`). It does not watch the files
// itself (the branch chip does, `branch.ts`), so a change made elsewhere shows on Refresh or the
// next visit. It reads the folder the address looks at (`wt`, `folder.ts`): the main checkout, or
// a conversation's worktree, named in a banner with Back to the main checkout. The Review screen
// also hears the Review pane (`review.shared`), the marks kept (`review.marked`) and the review's
// keys (the manifest's commands).

import { onContext, onEnvironmentChange, onInit, onViewEvent } from "@papote/plugin/view";
import { setViewedFolder, worktreeOf } from "./folder.ts";
import { GitTab } from "./gitTab.ts";
import { loadKept } from "./kept.ts";
import { readPlace } from "./model.ts";
import { readOnNotices } from "./parts.ts";
import { KEY_EVENTS, type ReviewKey } from "./reviewKeys.ts";
import { MARKED, SHARED, readMarked, readShared } from "./reviewShare.ts";

let tab: GitTab | null = null;

onInit(async (context, init) => {
  setViewedFolder(worktreeOf(init));
  // The person's choices (a diff's layout, the History's commit, …), as left, before the first draw.
  await loadKept();
  tab = new GitTab(init.locale, init.size);
  tab.setPlace(readPlace(context));
  tab.render();
  await tab.load();
});

onContext(async (context) => {
  if (!tab) return;
  // The Review screen wrote the file it shows into the address itself: nothing is read again for it.
  if (tab.setPlace(readPlace(context))) await tab.load();
});

onEnvironmentChange((env, changed) => {
  if (changed.includes("locale")) tab?.setLocale(env.locale);
  if (changed.includes("size")) tab?.setSize(env.size);
  // Another folder looked at (the branch chip's Worktrees, Back, an address): read it.
  if (changed.includes("worktree") && setViewedFolder(worktreeOf(env))) void tab?.switchFolder();
});

readOnNotices(() => tab);

onViewEvent(SHARED, (data) => { tab?.reviewHeard(readShared(data)); });
onViewEvent(MARKED, (data) => { tab?.reviewMarked(readMarked(data)); });
for (const key of ["viewed", "skip", "next", "previous"] as const satisfies readonly ReviewKey[]) {
  onViewEvent(KEY_EVENTS[key], () => { tab?.reviewKey(key); });
}
