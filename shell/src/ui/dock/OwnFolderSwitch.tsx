// The new-conversation form's **Own working folder** switch (mockup git-worktrees page 4; wiki: Git
// plugin › Whether a conversation gets one): shown only when a plugin of the workspace fills
// `conversation.workingFolder`, set from the workspace's **Own working folder by default**, which
// it links to.

import { Show } from "solid-js";
import { cvt } from "../../state/conversationStrings";
import { followLink } from "../../state/router";
import type { OwnFolderChoice } from "../../state/startChoice";
import { ownFolderByDefaultHref } from "../settings/OwnFolderByDefault";
import { SwitchControl } from "../lib";

const LINK = "ui-link text-accent-text underline underline-offset-2";

export function OwnFolderSwitch(props: { choice: OwnFolderChoice; workspace: string }) {
  const href = () => ownFolderByDefaultHref(props.workspace);
  return (
    <Show when={props.choice.offered()}>
      <div class="flex flex-col gap-1 rounded-md border border-border p-2" data-own-working-folder="">
        <SwitchControl
          label={cvt("ownFolder.label")}
          data-field="own-working-folder"
          aria-describedby="own-folder-hint"
          checked={props.choice.on()}
          onChange={(on) => { props.choice.set(on); }}
        />
        <p class="m-0 text-xs text-muted" id="own-folder-hint">
          {cvt("ownFolder.hint")}
        </p>
        <Show when={props.choice.byDefault() !== null}>
          <p class="m-0 text-xs text-muted">
            {cvt(props.choice.byDefault() ? "ownFolder.defaultOn" : "ownFolder.defaultOff")}{" "}
            <a class={LINK} href={href()} onClick={(e) => { followLink(e, href()); }}>{cvt("ownFolder.settings")}</a>
          </p>
        </Show>
      </div>
    </Show>
  );
}
