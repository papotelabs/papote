// Settings › Papote › General (`/settings/papote/general`): the log limits, where new workspaces
// go, whether conversations title themselves and the automations' limits (`general.get` /
// `general.set`). Instance-wide like Marketplace: the workspace only picks the frame around the
// page. Papote's version and how it updates are Updates.tsx.

import { AutoTitle } from "./AutoTitle";
import { AutomationLimits } from "./AutomationLimits";
import { LogSettings } from "./LogSettings";
import { SETTINGS_MAIN } from "./look";
import { NewWorkspaces } from "./NewWorkspaces";
import { gs } from "./generalStrings";
import { SettingsHead } from "./SettingsHead";
import { RemoteBackend } from "./RemoteBackend";
import { SignOut } from "./SignOut";
import { pageLabel } from "./settingsViewStrings";

// Takes no snapshot: the settings are the same in every workspace (Settings passes one; it is unused).
export function General() {
  return (
    <div class={SETTINGS_MAIN} data-settings-page="general">
      <SettingsHead title={pageLabel("papote/general")} scope="all" scopeTitle={gs("page.scopeTitle")} lead={gs("page.intro")} />
      <LogSettings />
      <NewWorkspaces />
      <AutoTitle />
      <AutomationLimits />
      <RemoteBackend />
      <SignOut />
    </div>
  );
}
