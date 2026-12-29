// Settings › This workspace › Claude Code: the provider's three limits (see state/claudeSettings.ts
// for the ranges), a LimitsForm card: the fields show the snapshot until the person types; Save
// checks them and sends one `settings.set` with what changed.

import type { Workspace } from "@bindings/Workspace";
import { CLAUDE_ANCHOR, CLAUDE_FIELDS, isClaudeDefault, saveClaude } from "../../state/claudeSettings";
import { cls } from "./claudeSettingsStrings";
import { LimitsForm } from "./LimitsForm";

export { CLAUDE_ANCHOR } from "../../state/claudeSettings";

/** The Claude Code card: start timeout, silence timeout and process count. */
export function ClaudeSettings(props: { workspace: Workspace }) {
  return (
    <LimitsForm
      workspace={props.workspace}
      fields={CLAUDE_FIELDS}
      isDefault={isClaudeDefault}
      id={CLAUDE_ANCHOR}
      action="save-claude-settings"
      title={cls("title")}
      intro={cls("intro")}
      word={cls}
      labelOf={(key) => cls(`${key}.label`)}
      hintOf={(key) => cls(`${key}.hint`, { memory: cls("claudeMaxMemoryMb.label") })}
      save={saveClaude}
    />
  );
}
