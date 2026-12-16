// Settings › Agents' pages made of cards that were on Agents and This workspace: Approval levels
// (`/settings/agents/approval-levels`: the levels, the same in every workspace, then what the `?ws`
// workspace changes of them) and Risk sizes (`/settings/agents/risk-sizes`: what each permission
// weighs, everywhere). They were under Security until people looked for them under Agents; the old
// addresses lead here (state/settingsCategories.ts). Each card reads and saves on its own (wiki:
// Permissions and approval levels).

import type { WorkspaceSnapshot } from "@bindings/WorkspaceSnapshot";
import { createMemo } from "solid-js";
import { pluginList } from "../../plugins/slots";
import { usePlugins } from "../../state/plugins";
import { ApprovalLevels } from "./ApprovalLevels";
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
      <SettingsHead title={pageLabel("agents/approval-levels")} scope="all" workspace={ws()} lead={sv("lead.agents/approval-levels", { workspace: ws().name })} />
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
      <SettingsHead title={pageLabel("agents/risk-sizes")} scope="all" workspace={props.snapshot.workspace} lead={sv("lead.agents/risk-sizes")} />
      <RiskSizes workspace={slug()} plugins={added()} />
    </div>
  );
}
