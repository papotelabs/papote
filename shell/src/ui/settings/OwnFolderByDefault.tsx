// Settings › Workspace › Folder › New conversations: **Own working folder by default**
// (mockup generic/settings-workspace.html, where it sits under Advanced; wiki: Git plugin › Whether a conversation
// gets one). The core's setting `ownWorkingFolderByDefault`, saved at once with `settings.set`;
// the new value comes back as the workspace snapshot's patch. The new-conversation form's switch
// starts from it and links here.

import type { Workspace } from "@bindings/Workspace";
import { Show, createSignal } from "solid-js";
import { InvestigateError } from "../InvestigateButton";
import { messageOf, setSettings } from "../../state/client";
import { settingsHref } from "../../state/router";
import { SwitchControl } from "../lib";
import { NMAIN, NMETA } from "../look";
import { SETROW } from "./look";
import { tw } from "./thisWorkspaceStrings";

/** The id of the row, and the address fragment the new-conversation form links here with. */
export const OWN_FOLDER_ANCHOR = "own-working-folder";

/** Settings › Workspace › Folder, at this setting, for the workspace `workspace` (its slug). */
export function ownFolderByDefaultHref(workspace: string): string {
  return `${settingsHref("workspace/folder", workspace)}#${OWN_FOLDER_ANCHOR}`;
}

export function OwnFolderByDefault(props: { workspace: Workspace }) {
  const [saving, setSaving] = createSignal(false);
  const [error, setError] = createSignal<string | null>(null);
  const save = async (on: boolean) => {
    setSaving(true);
    setError(null);
    try {
      await setSettings(props.workspace.slug, { ownWorkingFolderByDefault: on });
    } catch (e) {
      setError(tw("ownFolder.failed", { message: messageOf(e) }));
    } finally {
      setSaving(false);
    }
  };
  return (
    <div id={OWN_FOLDER_ANCHOR} aria-busy={saving()}>
      <div class={SETROW}>
        <div class={NMAIN}>
          <b id="own-folder-label">{tw("ownFolder.label")}</b>
          <span class={NMETA} id="own-folder-hint">{tw("ownFolder.hint", { workspace: props.workspace.name })}</span>
        </div>
        {/* Not disabled while saving (it would lose the focus): a press then is ignored. */}
        <SwitchControl
          labelHidden
          label={tw("ownFolder.label")}
          data-setting="ownWorkingFolderByDefault"
          aria-describedby="own-folder-hint"
          checked={props.workspace.settings.ownWorkingFolderByDefault}
          onChange={(on) => { if (!saving()) void save(on); }}
        />
      </div>
      <Show when={error()}>{(m) => <><p class="m-0 text-xs text-bad-text" role="alert">{m()}</p><InvestigateError surface="settings" area="Own folder by default" message={m()} /></>}</Show>
    </div>
  );
}
