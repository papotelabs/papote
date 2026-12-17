// The head of a Settings page (mockup settings/redo, "Settings frame"): its title, the badge that
// says whom the page holds for, "This workspace" or "Every workspace", the workspace picker when
// the page reads a workspace, and a muted lead. The pages with a head of their own (a button in
// it, two views) draw the badge alone (`ScopeBadge`). The crumb above it is SettingsView's.

import type { Workspace } from "@bindings/Workspace";
import { Show, type JSX } from "solid-js";
import { BADGE_NON, PAGE_HEAD, PAGE_TITLE } from "./look";
import { sv } from "./settingsViewStrings";
import { WorkspaceScope } from "./WorkspaceScope";

/**
 * Whom a Settings page holds for: the workspace `?ws` names, the whole Papote, or the template that
 * workspaces created later start from (Approval levels' second mode).
 */
export type SettingsScope = "workspace" | "all" | "template";

export function ScopeBadge(props: {
  scope: SettingsScope;
  /** The workspace's name, for the tooltip of "This workspace". */
  workspace?: string;
  /** The page's own tooltip ("One store for this Papote, every workspace"); the frame's when left out. */
  title?: string;
}) {
  const title = () => {
    if (props.title !== undefined) return props.title;
    if (props.scope === "workspace") return sv("scope.workspaceTitle", { workspace: props.workspace ?? "" });
    return sv(props.scope === "all" ? "scope.allTitle" : "scope.templateTitle");
  };
  const label = () => {
    if (props.scope === "workspace") return sv("scope.workspace");
    return sv(props.scope === "all" ? "scope.all" : "scope.template");
  };
  return (
    <span class={BADGE_NON} title={title()} data-settings-scope={props.scope}>
      {label()}
    </span>
  );
}

export function SettingsHead(props: {
  title: string;
  scope: SettingsScope;
  /** The workspace the page reads: its picker follows the badge. A page for every workspace may still read one (its plugins, its own rows). */
  workspace?: Workspace;
  scopeTitle?: string;
  lead?: JSX.Element;
  /** After the badge, on the title's line. */
  children?: JSX.Element;
}) {
  return (
    <div class={PAGE_HEAD}>
      <div class={PAGE_TITLE}>
        <h1>{props.title}</h1>
        <ScopeBadge scope={props.scope} workspace={props.workspace?.name} title={props.scopeTitle} />
        <Show when={props.workspace}>{(ws) => <WorkspaceScope workspace={ws()} />}</Show>
        {props.children}
      </div>
      <Show when={props.lead}>
        <p>{props.lead}</p>
      </Show>
    </div>
  );
}
