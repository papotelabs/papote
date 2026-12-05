// A workspace's chosen avatar by slug, for the places that know only the slug (a toast, the dock's
// group marks, the In chip): read from the `workspaces` topic, so they follow a change as a patch.

import type { WorkspaceAvatar as AvatarChoice } from "@bindings/WorkspaceAvatar";
import { workspaces } from "./client";

/** The avatar `slug` wears; null for the derived face, or while the list is not known. */
export function avatarOfWorkspace(slug: string): AvatarChoice | null {
  return workspaces.list.find((w) => w.slug === slug)?.avatar ?? null;
}
