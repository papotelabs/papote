// The handlers a SettingRow drawn alone takes (ui/settings/SettingRow.tsx), none doing anything;
// a test spreads them, then gives its own for what it checks.

import type { SettingRowProps } from "../src/ui/settings/SettingRow";

type Handlers = Pick<SettingRowProps, "onEdit" | "onCommit" | "onRevert" | "onSet" | "onType" | "onReset" | "onApprove">;

export const noHandlers: Handlers = {
  onEdit: () => undefined,
  onCommit: () => undefined,
  onRevert: () => false,
  onSet: () => undefined,
  onType: () => undefined,
  onReset: () => undefined,
  onApprove: () => undefined,
};
