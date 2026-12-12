// Settings › This workspace: the avatar (AvatarCard, applied at once), the per-turn cap (TurnCap),
// the idle stop, the Activity retention, the command and Claude Code limits, the folder, the
// commands the core's tool may run and the approval levels (wiki: Providers › Per-turn cap; Core
// tools and cards › Which programs: the grant; MVP rows 93, 96, 169, 176). Each card saves on its
// own; the new values come back as the workspace snapshot's patch.

import type { WorkspaceSnapshot } from "@bindings/WorkspaceSnapshot";
import { ActivityRetention } from "./ActivityRetention";
import { AvatarCard } from "./AvatarCard";
import { CoreGrant } from "./CoreGrant";
import { IdleStop } from "./IdleStop";
import { WorkspaceLevels } from "./WorkspaceLevels";
import { Advanced, AdvancedSection } from "./Advanced";
import { COMMAND_ADVANCED_COUNT, CommandAdvanced, CommandSettings } from "./CommandSettings";
import { cs } from "./commandSettingsStrings";
import { ClaudeSettings } from "./ClaudeSettings";
import { TurnCap } from "./TurnCap";
import { WorkspaceFolder } from "./WorkspaceFolder";
import { WorkspaceScope } from "./WorkspaceScope";
import { tw } from "./thisWorkspaceStrings";
import { PAGE_HEAD, PAGE_TITLE, SETTINGS_MAIN } from "./look";

export function ThisWorkspace(props: { snapshot: WorkspaceSnapshot }) {
  const ws = () => props.snapshot.workspace;
  return (
    <div class={SETTINGS_MAIN}>
      <div class={PAGE_HEAD}>
        <div class={PAGE_TITLE}>
          <h1>{tw("title")}</h1>
          <WorkspaceScope workspace={ws()} />
        </div>
        <p>{tw("intro", { workspace: ws().name })}</p>
      </div>

      <AvatarCard workspace={ws()} />

      <TurnCap workspace={ws()} />

      <IdleStop workspace={ws()} />

      <ActivityRetention workspace={ws()} />

      <CommandSettings workspace={ws()} />

      <ClaudeSettings workspace={ws()} />

      <WorkspaceFolder workspace={ws()} />

      <CoreGrant workspace={ws()} />

      <WorkspaceLevels workspace={ws()} />

      {/* "Own working folder by default" is proposed and has no backend yet: only the command limits go here. */}
      <Advanced hint={cs("advanced.hint", { n: COMMAND_ADVANCED_COUNT })}>
        <AdvancedSection id="command-limits-section" title={cs("advanced.title")}>
          <CommandAdvanced workspace={ws()} />
        </AdvancedSection>
      </Advanced>
    </div>
  );
}
