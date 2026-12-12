// The workspace whose plugins draw the fenced blocks of a Markdown document (fenceDiagrams.tsx):
// the one of the place the Markdown is drawn in (a plugin's view, a conversation's messages) when
// it names one, else the one of the address.

import { createContext, type Accessor } from "solid-js";

/**
 * The workspace slug a place draws its fences with, `null` for a place outside any workspace.
 * Absent (no provider), the address decides.
 */
export const FenceWorkspaceContext = createContext<Accessor<string | null> | undefined>(undefined);

/** The slug fences are drawn with: the provided one (even `null`) first, else the address's. */
export function fenceSlug(provided: string | null | undefined, routeSlug: string | null): string | null {
  return provided === undefined ? routeSlug : provided;
}
