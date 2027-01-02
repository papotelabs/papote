// Settings › Workspace's two pages made of the workspace's own cards. Folder
// (`/settings/workspace/folder`): the folder, the avatar (AvatarCard, applied at once) and whether
// new conversations get their own working folder. Limits (`/settings/workspace/limits`): the
// per-turn cap (TurnCap), the wait for another conversation's answer (MessageSettings), the idle stop, the command and Claude Code limits, the Activity
// retention, and the command tool's long-tail limits under Advanced (wiki: Providers › Per-turn
// cap; MVP rows 93, 96, 169, 176). Each card saves on its own; the new values come back as the
// workspace snapshot's patch. What agents and the core's tool may do here is Approval levels'
// (AgentsPages.tsx).

import type { WorkspaceSnapshot } from "@bindings/WorkspaceSnapshot";
import { ActivityRetention } from "./ActivityRetention";
import { AvatarCard } from "./AvatarCard";
import { IdleStop } from "./IdleStop";
import { OwnFolderByDefault } from "./OwnFolderByDefault";
import { Advanced, AdvancedSection } from "./Advanced";
import { COMMAND_ADVANCED_COUNT, CommandAdvanced, CommandSettings } from "./CommandSettings";
import { cs } from "./commandSettingsStrings";
import { ClaudeSettings } from "./ClaudeSettings";
import { MessageSettings } from "./MessageSettings";
import { TurnCap } from "./TurnCap";
import { WorkspaceFolder } from "./WorkspaceFolder";
import { tw } from "./thisWorkspaceStrings";
import { CARD, SETTINGS_MAIN } from "./look";
import { SettingsHead } from "./SettingsHead";
import { pageLabel, sv } from "./settingsViewStrings";

export function FolderPage(props: { snapshot: WorkspaceSnapshot }) {
  const ws = () => props.snapshot.workspace;
  return (
    <div class={SETTINGS_MAIN} data-settings-page="folder">
      <SettingsHead title={pageLabel("workspace/folder")} scope="workspace" workspace={ws()} lead={sv("lead.workspace/folder", { workspace: ws().name })} />

      <WorkspaceFolder workspace={ws()} />

      <AvatarCard workspace={ws()} />

      {/* Reached from the new-conversation form's link (`#own-working-folder`): the frame rings the row. */}
      <section class={CARD} id="new-conversations-section" aria-labelledby="new-conversations-h">
        <h2 id="new-conversations-h">{tw("ownFolder.section")}</h2>
        <OwnFolderByDefault workspace={ws()} />
      </section>
    </div>
  );
}

export function LimitsPage(props: { snapshot: WorkspaceSnapshot }) {
  const ws = () => props.snapshot.workspace;
  return (
    <div class={SETTINGS_MAIN} data-settings-page="limits">
      <SettingsHead title={pageLabel("workspace/limits")} scope="workspace" workspace={ws()} lead={sv("lead.workspace/limits", { workspace: ws().name })} />

      {/* What a turn may take (its cap, its waits, Claude Code), then the commands it runs, then the plugins and their Activity. */}
      <TurnCap workspace={ws()} />

      <MessageSettings workspace={ws()} />

      <ClaudeSettings workspace={ws()} />

      <CommandSettings workspace={ws()} />

      <IdleStop workspace={ws()} />

      <ActivityRetention workspace={ws()} />

      <Advanced keep="workspace" hint={cs("advanced.hint", { n: COMMAND_ADVANCED_COUNT })}>
        <AdvancedSection id="command-limits-section" title={cs("advanced.title")}>
          <CommandAdvanced workspace={ws()} />
        </AdvancedSection>
      </Advanced>
    </div>
  );
}
