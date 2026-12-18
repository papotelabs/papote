// "Show its worktree in the tabs": points the workspace's plugin tabs at a conversation's worktree
// (`?wt=<slug>`, state/pluginAddress.ts), or back at the main checkout.

import { worktreeTarget } from "./pluginAddress";
import { currentAddress, framedWorkspace, navigate } from "./router";

/**
 * Navigates to the address that shows `slug` (null: the main checkout) in the tabs of the
 * conversation's workspace. The address is taken as built (`exact`): `keepTab` would put the old
 * `wt` back, and the open message's fragment is kept, as only `wt` changes.
 */
export function showWorktreeInTabs(workspace: string, conversation: string, slug: string | null): void {
  const here = currentAddress() + window.location.hash;
  navigate(worktreeTarget(here, framedWorkspace(), workspace, conversation, slug), { dropWorktree: slug === null, exact: true });
}
