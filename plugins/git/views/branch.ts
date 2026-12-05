// The branch switcher (wiki: Git plugin › The tab and the panes, decision 11; slice G1b): a
// `shell.status` item with `area: "workspace"`, drawn in the top bar right after the workspace
// switcher. Run by the shell in a Web Worker; drawn by branchView.ts.
//
// It reads the branches when it starts, when its dropdown opens, on the notice `branch` (a write
// of Git's that worked, from this view or another), on the notice `changes` (the Git tab or its
// pane read the repository again, as Refresh does), and once a minute while shown. Plugins have
// no file watcher yet (wiki: Plugin sandbox › `papote:watch`, proposed), so a switch made in a
// terminal shows within a minute, or at once on any of those.

import { onEnvironmentChange, onInit, onViewEvent, onVisibilityChange, visible } from "@papote/plugin/view";
import { BranchSwitcher } from "./branchView.ts";

/** How often the chip reads the branches on its own: slow, since each read runs git several times. */
const POLL_MS = 60_000;

let switcher: BranchSwitcher | null = null;
let timer: ReturnType<typeof setInterval> | null = null;

function reload(): void {
  if (switcher && !switcher.busy) void switcher.load();
}

onInit(async (_context, init) => {
  // A top-bar item's size class is the top bar's: `compact` at phone width.
  switcher = new BranchSwitcher(init.locale, init.size);
  switcher.mount();
  timer ??= setInterval(() => { if (visible()) reload(); }, POLL_MS);
  await switcher.load();
});

onEnvironmentChange((env, changed) => {
  if (changed.includes("locale")) switcher?.setLocale(env.locale);
  if (changed.includes("size")) switcher?.setSize(env.size);
});

onVisibilityChange((shown) => {
  if (shown) reload();
});

onViewEvent("branch", reload);
onViewEvent("changes", reload);
