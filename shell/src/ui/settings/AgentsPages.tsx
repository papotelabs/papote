// Settings › Agents' pages made of cards: Approval levels (`/settings/agents/approval-levels`: the
// `?ws` workspace's own locked rows, Always deny list and levels; with `?template=1`, the template
// a workspace created later is given) and Risk sizes (`/settings/agents/risk-sizes`: what each
// permission weighs, everywhere). They were under Security until people looked for them under
// Agents; the old addresses lead here (state/settingsCategories.ts). Each card reads and saves on
// its own (wiki: Permissions and approval levels).

import type { WorkspaceSnapshot } from "@bindings/WorkspaceSnapshot";
import { Show, createMemo } from "solid-js";
import { pluginList } from "../../plugins/slots";
import { usePlugins } from "../../state/plugins";
import { currentSearch, followLink } from "../../state/router";
import { settingsHref } from "../../state/settingsHrefs";
import { TOOL_LINK } from "../dock/look";
import { ApprovalLevels } from "./ApprovalLevels";
import { SETTINGS_MAIN } from "./look";
import { RiskSizes } from "./RiskSizes";
import { SettingsHead } from "./SettingsHead";
import { pageLabel, sv } from "./settingsViewStrings";

/** The address parameter of Approval levels' template mode: `?template=1`. */
export const TEMPLATE_PARAM = "template";

/** Whether a query (`?…`) asks for the template's levels rather than the workspace's. */
export function templateAsked(search: string): boolean {
  return new URLSearchParams(search).get(TEMPLATE_PARAM) === "1";
}

/** Approval levels in the frame of `ws`: the workspace's own, or the template's with `template`. */
export function approvalLevelsHref(ws: string, template: boolean): string {
  const href = settingsHref("agents/approval-levels", ws);
  return template ? `${href}&${TEMPLATE_PARAM}=1` : href;
}

export function ApprovalLevelsPage(props: { snapshot: WorkspaceSnapshot }) {
  const ws = () => props.snapshot.workspace;
  const template = createMemo(() => templateAsked(currentSearch()));
  /** The other mode's address: the template from a workspace, the workspace back from the template. */
  const otherHref = () => approvalLevelsHref(ws().slug, !template());
  const other = () => (
    <a class={`${TOOL_LINK} text-sm`} href={otherHref()} data-action={template() ? "levels-to-workspace" : "levels-to-template"} onClick={(e) => { followLink(e, otherHref()); }}>
      {template() ? sv("levels.toWorkspace", { workspace: ws().name }) : sv("levels.toTemplate")}
    </a>
  );
  /** Whose levels are drawn: the workspace's slug, or null for the template. */
  const scope = createMemo(() => (template() ? null : ws().slug));
  return (
    <div class={SETTINGS_MAIN} data-settings-page="approval-levels" data-level-mode={template() ? "template" : "workspace"}>
      <Show
        when={template()}
        fallback={
          <SettingsHead title={pageLabel("agents/approval-levels")} scope="workspace" workspace={ws()} lead={sv("lead.agents/approval-levels", { workspace: ws().name })}>
            {other()}
          </SettingsHead>
        }
      >
        <SettingsHead title={pageLabel("agents/approval-levels")} scope="template" lead={sv("lead.agents/approval-levels.template")}>
          {other()}
        </SettingsHead>
      </Show>
      {/* Keyed on the scope: another workspace, or the template, gets its own sections, nothing of the last one's kept. */}
      <Show when={{ scope: scope() }} keyed>
        {(s) => <ApprovalLevels workspace={s.scope} />}
      </Show>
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
