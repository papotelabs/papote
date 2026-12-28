// What the shell keeps in localStorage about one server's conversations (unsent drafts, the notes
// of prepared conversations) is kept apart per server. The desktop app has one storage whichever
// server it is set to, and each server's list of conversations says nothing of another's: pruned
// on one list, the drafts typed on the other server were deleted at the first visit.
//
// - This machine's own server keeps the keys it always had, `papote.<name>.<conversation>`.
// - A browser tab keeps them too: its storage is its origin's, which is its server.
// - The desktop app on a remote backend uses `papote.@<host[:port]>/<name>.<conversation>`: no host
//   holds a `/`, so no server's prefix begins another's, and none begins with the local one.
//
// What a server that is never visited again left stays in the storage: nothing lists its
// conversations any more. An SSH tunnel is named by its local address, so two servers reached
// through the same one share a prefix.

import { isBrowserMode, launchAddress } from "../api/launch";
import { serverIsRemote } from "./remoteServer";

/**
 * The prefix of the localStorage keys of `name` (`draft`, `prepared-note`) for the server the shell
 * talks to now. Before the first launch the desktop app is local (state/remoteServer.ts): nothing
 * of a conversation is drawn or typed before the server is reached. Reactive, as its sources are.
 */
export function serverKeyPrefix(name: string): string {
  const address = isBrowserMode() ? null : launchAddress();
  if (address === null || !serverIsRemote()) return `papote.${name}.`;
  return `papote.@${address}/${name}.`;
}
