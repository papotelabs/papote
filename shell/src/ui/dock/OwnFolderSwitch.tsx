// The new-conversation form's **Own working folder** switch (mockup git-worktrees page 4; wiki: Git
// plugin › Whether a conversation gets one): shown only when a plugin of the workspace fills
// `conversation.workingFolder`, set from the workspace's **Own working folder by default**, which
// it links to.

import { Show } from "solid-js";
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
          label="Own working folder"
          data-field="own-working-folder"
          aria-describedby="own-folder-hint"
          checked={props.choice.on()}
          onChange={(on) => { props.choice.set(on); }}
        />
        <p class="m-0 text-xs text-muted" id="own-folder-hint">
          A folder of its own, made when you send the first message. Other agents can work in the workspace meanwhile.
        </p>
        <Show when={props.choice.byDefault() !== null}>
          <p class="m-0 text-xs text-muted">
            {props.choice.byDefault() ? "On" : "Off"} by default in this workspace:{" "}
            <a class={LINK} href={href()} onClick={(e) => { followLink(e, href()); }}>Settings › This workspace</a>
          </p>
        </Show>
      </div>
    </Show>
  );
}
