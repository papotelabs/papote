// Settings › Security's pages made of cards that were on Agents and This workspace: Approval
// levels (`/settings/security/approval-levels`: the levels, the same in every workspace, then what
// the `?ws` workspace changes of them), Risk sizes (`/settings/security/risk-sizes`: what each
// permission weighs, everywhere) and Permissions (`/settings/security/permissions`: what the
// core's command tool may run and reach in the `?ws` workspace). Secrets is Secrets.tsx. Each card
// reads and saves on its own (wiki: Permissions and approval levels; Core tools and cards › Which
// programs: the grant).

import type { WorkspaceSnapshot } from "@bindings/WorkspaceSnapshot";
import { createMemo } from "solid-js";
import { pluginList } from "../../plugins/slots";
import { usePlugins } from "../../state/plugins";
import { ApprovalLevels } from "./ApprovalLevels";
import { CoreGrant } from "./CoreGrant";
import { SETTINGS_MAIN } from "./look";
import { RiskSizes } from "./RiskSizes";
import { SettingsHead } from "./SettingsHead";
import { pageLabel, sv } from "./settingsViewStrings";
import { WorkspaceLevels } from "./WorkspaceLevels";

export function ApprovalLevelsPage(props: { snapshot: WorkspaceSnapshot }) {
  const ws = () => props.snapshot.workspace;
  return (
    <div class={SETTINGS_MAIN} data-settings-page="approval-levels">
      {/* For every workspace; the picker chooses whose own changes the second card shows. */}
      <SettingsHead title={pageLabel("security/approval-levels")} scope="all" workspace={ws()} lead={sv("lead.security/approval-levels", { workspace: ws().name })} />
      <ApprovalLevels />
      <WorkspaceLevels workspace={ws()} />
    </div>
  );
}

export function RiskSizesPage(props: { snapshot: WorkspaceSnapshot }) {
  const slug = () => props.snapshot.workspace.slug;
  const plugins = usePlugins(slug);
  /** The plugins added here, whose tools Risk sizes offers to size. */
  const added = createMemo(() => {
    const p = plugins();
    return p.status === "ready" ? pluginList(p.data).filter((v) => v.added !== null).map((v) => ({ id: v.id, name: v.name })) : [];
  });
  return (
    <div class={SETTINGS_MAIN} data-settings-page="risk-sizes">
      {/* Sizes hold everywhere; the picker chooses whose plugins' tools are offered to size. */}
      <SettingsHead title={pageLabel("security/risk-sizes")} scope="all" workspace={props.snapshot.workspace} lead={sv("lead.security/risk-sizes")} />
      <RiskSizes workspace={slug()} plugins={added()} />
    </div>
  );
}

export function PermissionsPage(props: { snapshot: WorkspaceSnapshot }) {
  const ws = () => props.snapshot.workspace;
  return (
    <div class={SETTINGS_MAIN} data-settings-page="permissions">
      <SettingsHead title={pageLabel("security/permissions")} scope="workspace" workspace={ws()} lead={sv("lead.security/permissions", { workspace: ws().name })} />
      <CoreGrant workspace={ws()} />
    </div>
  );
}
