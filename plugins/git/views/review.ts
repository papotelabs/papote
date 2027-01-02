// The Review panel's view (wiki: Git plugin › The tab and the panes): starts the pane (reviewPane.ts)
// and hands it what the shell tells, its address, its environment, its focus, the notices of the
// backend, the repository's files moving (repoWatch.ts) and the keys of the review.

import { onContext, onEnvironmentChange, onFocus, onInit, onViewEvent } from "@papote/plugin/view";
import { setViewedFolder, worktreeOf } from "./folder.ts";
import { loadKept } from "./kept.ts";
import { readOnNotices } from "./parts.ts";
import { RepoWatch, type Follower } from "./repoWatch.ts";
import { KEY_EVENTS } from "./reviewKeys.ts";
import { ReviewPane } from "./reviewPane.ts";
import { MARKED, SHARED } from "./reviewShare.ts";

let pane: ReviewPane | null = null;

/** The pane as it follows the repository: `whole` when its files moved, else on a notice of Git's other views. */
function follower(whole: boolean): () => Follower | null {
  return () => (pane === null ? null : { reading: pane.reading, load: () => pane?.follow(whole) ?? Promise.resolve() });
}
const watch = new RepoWatch(follower(true));

onInit(async (context, init) => {
  setViewedFolder(worktreeOf(init));
  // What the person left open, picked or typed in the pane, before the first draw.
  await loadKept();
  pane = new ReviewPane(init.locale, init.size);
  pane.setRoute(context);
  pane.claim(context);
  await Promise.all([pane.start(), watch.watch()]);
});

onContext((context) => {
  pane?.setRoute(context);
});

onEnvironmentChange((env, changed) => {
  if (changed.includes("locale")) pane?.setLocale(env.locale);
  if (changed.includes("size")) pane?.setSize(env.size);
  if (changed.includes("worktree") && setViewedFolder(worktreeOf(env))) void Promise.all([pane?.moved(), watch.watch()]);
});

onFocus(() => { pane?.refocus(); });

onViewEvent(SHARED, (data) => { pane?.shared(data); });
onViewEvent(MARKED, (data) => { pane?.marked(data); });
onViewEvent(KEY_EVENTS.filter, () => { pane?.keyFilter(); });

// A notice names no review: the pane reads what it lists too, as a Refresh elsewhere should reach it.
readOnNotices(() => {
  const view = follower(false)();
  return view === null ? null : { ...view, fingerprint: null };
});
