// The person's `automation.*` methods (wiki: Automated notes › The host capability and the server's
// methods): sent by the shell itself within a press in a plugin's panel, with the view's own
// workspace and plugin (plugins/viewAutomation.ts), never relayed by the plugin. A hash that is no
// longer the automation's is `-32002` with ConflictData `{ reason: "changed-since-shown" }`
// (errorData.ts `conflictReason`); a key the plugin does not list `-32001`; bad params `-32602`.

import type { AutomationApproveParams } from "@bindings/AutomationApproveParams";
import type { AutomationApproveResult } from "@bindings/AutomationApproveResult";
import type { AutomationRevokeParams } from "@bindings/AutomationRevokeParams";
import type { AutomationRunNowResult } from "@bindings/AutomationRunNowResult";

/** The automations' methods, merged into `Methods`. */
export interface AutomationMethods {
  /** Approves the automation on this computer, only if `hash` is the one the core holds. */
  "automation.approve": { params: AutomationApproveParams; result: AutomationApproveResult };
  /** Approves likewise, then starts a run unless one is going (`started: false`). */
  "automation.runNow": { params: AutomationApproveParams; result: AutomationRunNowResult };
  /** Turn off on this computer: the approval goes. Answers `{}`. */
  "automation.revoke": { params: AutomationRevokeParams; result: unknown };
}
