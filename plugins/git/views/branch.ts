// The branch switcher (wiki: Git plugin › The tab and the panes, decision 11; slice G1b): a
// `shell.status` item with `area: "workspace"`, drawn in the top bar right after the workspace
// switcher. Run by the shell in a Web Worker; drawn by branchView.ts.
//
// It reads the branches when it starts, when its dropdown opens, on the notice `branch` (a write
// of Git's that worked, from this view or another), on the notice `changes` (the Git tab or its
// pane read the repository again, as Refresh does), and when Papote says the repository's own
// files moved (`papote:watch` on `.git/HEAD`, `.git/index`, `.git/packed-refs` and the branch
// folder: a switch or a commit made in a terminal shows within a second or two). A look every
// SAFETY_MS stays under the watch; without it (no grant, too many watches) the view looks every
// POLL_MS, as it did before the watch.

import { onEnvironmentChange, onInit, onViewEvent, poller, watchPaths, type Poller } from "@papote/plugin/view";
import { BranchSwitcher } from "./branchView.ts";

/** How often the chip reads the branches on its own without a watch: slow, since each read runs git several times. */
export const POLL_MS = 60_000;
/** The same under a watch: a net for a change the watch missed. */
export const SAFETY_MS = 600_000;
/** What moves when the branch, a commit or the index does: the repository's own files, under the workspace folder. */
export const GIT_WATCHED = [".git/HEAD", ".git/index", ".git/packed-refs", ".git/refs/heads/"];

let switcher: BranchSwitcher | null = null;

/** Reads the branches every `everyMs` while shown, and again when shown; never while a write is under way. */
function reader(everyMs: number): Poller {
  return poller<void>({
    read: async () => {
      if (switcher && !switcher.busy) await switcher.load();
    },
    onAnswer: () => undefined,
    everyMs,
    readOnStart: false,
  });
}

let poll = reader(POLL_MS);

function reload(): void {
  poll.refresh();
}

onInit(async (_context, init) => {
  // A top-bar item's size class is the top bar's: `compact` at phone width.
  switcher = new BranchSwitcher(init.locale, init.size);
  switcher.mount();
  poll.start();
  // Under the watch the look slows down; if the watch is refused the quick look stays.
  watchPaths("repository", GIT_WATCHED, reload).then(
    () => {
      poll.stop();
      poll = reader(SAFETY_MS);
      poll.start();
    },
    () => undefined,
  );
  await switcher.load();
});

onEnvironmentChange((env, changed) => {
  if (changed.includes("locale")) switcher?.setLocale(env.locale);
  if (changed.includes("size")) switcher?.setSize(env.size);
});

onViewEvent("branch", reload);
onViewEvent("changes", reload);
