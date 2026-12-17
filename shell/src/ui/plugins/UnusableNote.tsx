// The warnings beside a plugin's file roots, shared by the grant list (add card, add dialog) and
// the store page's Permissions: the note beside one root (`RootWarning`), and the line under the
// list that says the plugin cannot start (`CantStartLine`). Their tone is the shell's warning one
// (`--bad-*`, grantLook.ts's PWARN); no mockup draws them yet.
//
// A root the core flags `noFolder` (a `${workspace}` root while the workspace has no folder) gets
// its note here too, with a link to Settings › This workspace, where the Folder setting is.

import type { UnusableRoot } from "@bindings/UnusableRoot";
import { For, Show } from "solid-js";
import { followLink, settingsHref } from "../../state/router";
import { cantStartText } from "../../state/pluginCountStrings";
import { blockingRoots, unusableText, type RootNote } from "../../state/unusable";
import { TOOL_LINK } from "../dock/look";
import { PWARN, PWARN_LINE } from "./grantLook";
import { Glyph } from "../lib";
import { InvestigateButton } from "../InvestigateButton";

/** Where the Folder setting is: Settings › This workspace, scrolled to its card. */
export function folderSettingHref(workspace: string): string {
  return `${settingsHref("workspace/folder", workspace)}#workspace-folder`;
}

/** The link to the Folder setting, after a folder note or line (`workspace`: its slug). */
export function SetFolderLink(props: { workspace: string }) {
  const href = () => folderSettingHref(props.workspace);
  return (
    <a class={TOOL_LINK} href={href()} data-action="set-workspace-folder" onClick={(e) => { followLink(e, href()); }}>
      Set the folder
    </a>
  );
}

/** The note beside the root `root`; `workspace` (its slug) gives the folder note its link. */
export function RootWarning(props: { root: string; note: RootNote; workspace: string | null }) {
  return (
    <span
      class={PWARN}
      data-unusable-note={props.note.kind === "unusable" ? props.root : undefined}
      data-folder-note={props.note.kind === "folder" ? props.root : undefined}
    >
      <Glyph name="triangle-alert" /> {props.note.text}
      <Show when={props.note.kind === "folder" ? props.workspace : null}>
        {(ws) => <>{" "}<SetFolderLink workspace={ws()} /></>}
      </Show>
    </span>
  );
}

/**
 * The line under the roots: the roots no value shows (`extra`, with their reason), then, while
 * the core flags any `os`, `appData` or `noHome` root, that the plugin cannot start while it asks for
 * them. A `noFolder` root is noted beside its value only: the folder, not the ask, is at fault.
 * Nothing when there is neither.
 */
export function CantStartLine(props: {
  plugin: string;
  name: string;
  unusable: readonly UnusableRoot[];
  extra: readonly UnusableRoot[];
}) {
  const blocking = () => blockingRoots(props.unusable);
  return (
    <Show when={blocking().length > 0 || props.extra.length > 0}>
      <p class={PWARN_LINE} data-unusable-line={props.plugin}>
        <Glyph name="triangle-alert" />
        <span>
          <For each={props.extra}>
            {(r) => (
              <>
                <span class="font-mono text-sm">{r.root}</span>: {unusableText(r.reason)}.{" "}
              </>
            )}
          </For>
          <Show when={blocking().length > 0}>{cantStartText(props.name, blocking().length)}</Show>
        </span>
        <InvestigateButton
          context={() => {
            const roots = [...props.extra, ...blocking()];
            return {
              surface: "cant-start",
              message: [
                ...props.extra.map((r) => `${r.root}: ${unusableText(r.reason)}.`),
                ...(blocking().length > 0 ? [cantStartText(props.name, blocking().length)] : []),
              ].join("\n"),
              plugin: props.plugin,
              details: Object.fromEntries(roots.map((r) => [r.root, r.reason])),
              at: new Date(),
            };
          }}
        />
      </p>
    </Show>
  );
}
