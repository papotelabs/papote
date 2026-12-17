// "Show its worktree in the tabs": points the workspace's plugin tabs at a conversation's worktree
// (`?wt=<slug>`, state/pluginAddress.ts), or back at the main checkout.

import { worktreeTarget } from "./pluginAddress";
import { currentAddress, framedWorkspace, navigate } from "./router";

/** Navigates to the address that shows `slug` (null: the main checkout) in the tabs of the conversation's workspace. */
export function showWorktreeInTabs(workspace: string, conversation: string, slug: string | null): void {
  navigate(worktreeTarget(currentAddress(), framedWorkspace(), workspace, conversation, slug), { dropWorktree: slug === null });
}
