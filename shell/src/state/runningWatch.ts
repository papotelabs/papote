// Which conversations have a turn running, in every workspace, for the pre-flight of Install and
// restart (wiki: Updates and distribution › Where it shows). The shell subscribes only to the
// open workspace; this holds each workspace's topic while `active()` is true, so its
// conversation headers (state `working`) arrive and stay current, and drops them after.
// While the socket is down, the topics keep their last data, which may miss a turn started
// meanwhile: every workspace is then unknown, never assumed idle.

import type { Workspace } from "@bindings/Workspace";
import type { WorkspaceSnapshot } from "@bindings/WorkspaceSnapshot";
import { createMemo, mapArray, onCleanup, untrack, type Accessor } from "solid-js";
import type { TopicState, Topics } from "../api/topics";
import { presentConversations } from "./conversationGroups";
import { preflight, type Preflight, type WorkspaceConversations } from "./updates";
import { updateWords } from "./updateStrings";

/** The workspaces the watch reads: the list topic's status and entries. */
export interface WatchedWorkspaces {
  status: TopicState<unknown>["status"];
  list: readonly Workspace[];
}

/** Call inside a reactive owner (a root or a component); its topics go with it. */
export function createRunningWatch(
  topics: Topics,
  workspaces: Accessor<WatchedWorkspaces>,
  active: Accessor<boolean>,
  /** Whether the connection is ready (`connection.isReady`, reactive). */
  connected: Accessor<boolean>,
): Accessor<Preflight> {
  // Its own memo, so topics are released as soon as `active()` turns false, whoever reads the answer.
  const held = createMemo(mapArray(
    () => (active() && workspaces().status === "ready" ? workspaces().list.map((w) => w.slug) : []),
    (slug) => {
      const handle = untrack(() => topics.acquire<WorkspaceSnapshot>(`workspace/${slug}`));
      onCleanup(() => { handle.release(); });
      return { slug, handle };
    },
  ));
  return createMemo((): Preflight => {
    if (!active()) return { kind: "loading" };
    const list = workspaces();
    if (list.status === "loading") return { kind: "loading" };
    if (list.status === "error") return { kind: "unknown", workspaces: [updateWords.t("preflight.allWorkspaces")] };
    if (!connected() && list.list.length > 0) return { kind: "unknown", workspaces: list.list.map((w) => w.name) };
    const names = new Map(list.list.map((w) => [w.slug, w.name]));
    const read: WorkspaceConversations[] = held().map(({ slug, handle }) => {
      const s = handle.state;
      return {
        slug,
        name: s.data?.workspace.name ?? names.get(slug) ?? slug,
        status: s.status,
        conversations: s.data === undefined ? [] : presentConversations(s.data.conversations),
      };
    });
    return preflight(read);
  });
}
