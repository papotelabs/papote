// Settings › This workspace › Commands: the command tool's limits and the retention of its saved
// output (see state/commandSettings.ts for the ranges), as LimitsForm draws them: the fields show
// the snapshot until the person types; Save checks them and sends one `settings.set` with what
// changed. `CommandSettings` is the card with the everyday fields; `CommandAdvanced` the long-tail
// limits, for the page's collapsed Advanced section.

import type { Workspace } from "@bindings/Workspace";
import type { WorkspaceSettings } from "@bindings/WorkspaceSettings";
import {
  COMMAND_FIELDS,
  isDefault,
  saveCommands,
  type CommandDrafts,
  type CommandField,
  type CommandKey,
} from "../../state/commandSettings";
import type { SettingsRequest } from "../../state/settingsForm";
import { cs } from "./commandSettingsStrings";
import { LimitsForm } from "./LimitsForm";

/** The id of the card, and the address fragment a link may use. */
export const COMMANDS_ANCHOR = "command-settings";

/** The fields of one group, in the page's order. */
const group = (name: CommandField["group"]) => COMMAND_FIELDS.filter((f) => f.group === name);

function CommandForm(props: { workspace: Workspace; fields: readonly CommandField[]; id: string; action: string; title?: string; intro?: string }) {
  const save = (slug: string, drafts: CommandDrafts, saved: WorkspaceSettings, request: SettingsRequest) =>
    saveCommands(slug, props.fields.map((f) => f.key), drafts, saved, request);
  return (
    <LimitsForm
      workspace={props.workspace}
      fields={props.fields}
      isDefault={isDefault}
      id={props.id}
      action={props.action}
      title={props.title}
      intro={props.intro}
      label={cs("advanced.title")}
      word={cs}
      labelOf={(key: CommandKey) => cs(`${key}.label`)}
      hintOf={(key: CommandKey) => cs(`${key}.hint`)}
      save={save}
    />
  );
}

/** The Commands card: run timeout and saved-output retention. */
export function CommandSettings(props: { workspace: Workspace }) {
  return (
    <CommandForm
      workspace={props.workspace}
      fields={group("main")}
      id={COMMANDS_ANCHOR}
      action="save-command-settings"
      title={cs("main.title")}
      intro={cs("main.intro")}
    />
  );
}

/** How many long-tail limits `CommandAdvanced` holds, for the Advanced section's hint. */
export const COMMAND_ADVANCED_COUNT = group("advanced").length;

/** The long-tail limits, the body of an `AdvancedSection` of the page's collapsed Advanced. */
export function CommandAdvanced(props: { workspace: Workspace }) {
  return (
    <CommandForm
      workspace={props.workspace}
      fields={group("advanced")}
      id="command-limits"
      action="save-command-limits"
    />
  );
}
