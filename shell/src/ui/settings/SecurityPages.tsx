// Settings › Security's page made of a card that was on This workspace: Permissions
// (`/settings/security/permissions`: what the core's command tool may run and reach in the `?ws`
// workspace). Secrets is Secrets.tsx; Approval levels and Risk sizes are under Agents
// (AgentsPages.tsx). The card reads and saves on its own (wiki: Core tools and cards › Which
// programs: the grant).

import type { WorkspaceSnapshot } from "@bindings/WorkspaceSnapshot";
import { CoreGrant } from "./CoreGrant";
import { SETTINGS_MAIN } from "./look";
import { SettingsHead } from "./SettingsHead";
import { pageLabel, sv } from "./settingsViewStrings";

export function PermissionsPage(props: { snapshot: WorkspaceSnapshot }) {
  const ws = () => props.snapshot.workspace;
  return (
    <div class={SETTINGS_MAIN} data-settings-page="permissions">
      <SettingsHead title={pageLabel("security/permissions")} scope="workspace" workspace={ws()} lead={sv("lead.security/permissions", { workspace: ws().name })} />
      <CoreGrant workspace={ws()} />
    </div>
  );
}
