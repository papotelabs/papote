// The requests that answer for the person or widen what an agent or a plugin may do: once plugin
// code has run in the window, the connection sends one only after the person's own press
// (trustedInput.ts), so page code that calls the shell's handlers or actions directly gets a refusal.
// Checked where every request goes out (connection.ts), not per screen: a card, a Settings control,
// a menu, the palette, a toast or the agent panel added later is covered as it is.

import { nativeParse } from "./bootNative";
import { isRecord } from "./json";
import { personPressedFor, type PressNeed } from "./trustedInput";

const ZONE: PressNeed = { kind: "zone" };

/** Methods sent only after a press in a press zone (Settings, a dialog, a card, a menu, the palette, a toast, the agent panel). */
const NEEDS_ZONE_PRESS: ReadonlySet<string> = new Set([
  "card.answer",
  "settings.set", "settings.saveLevel", "settings.newLevel", "settings.resetLevel", "settings.deleteLevel",
  "settings.saveAlwaysDeny", "settings.saveRiskSizes", "settings.resetRiskSizes",
  "settings.setAgentDefault", "settings.setGeneralAgentDefault",
  "conversation.choose", "conversation.setTools", "prepared.set",
  "plugin.add", "plugin.grantNew", "plugin.install", "plugin.changePermissions", "plugin.updateSettings", "plugin.sourceAdd",
  "plugin.settings.set", "plugin.settings.reset", "plugin.settings.approve",
  "secrets.set", "secrets.clear", "secrets.setPassword", "secrets.useVault", "secrets.unlock", "secrets.reveal", "secrets.revealSetting",
  "accounts.connect", "accounts.setClient",
  "automation.approve", "automation.runNow",
  "experimental.set",
  "mcp.add", "mcp.update", "mcp.enable", "mcp.setTool",
]);

/** Methods that run a plugin's command or menu item: after a press anywhere but another plugin's view (a shortcut counts). */
const NEEDS_ANY_PRESS: ReadonlySet<string> = new Set(["plugin.runCommand", "plugin.runMenuItem"]);

/** An answer that takes nothing from the person: a notification's press recorded, a decline. */
function narrowsOnly(params: unknown): boolean {
  if (!isRecord(params) || !isRecord(params.answer)) return false;
  return params.answer.kind === "notification" || params.answer.choice === "decline";
}

/** What `method` with `params` needs of the person's press before it is sent; null for nothing. */
export function pressNeededFor(method: string, params: unknown): PressNeed | null {
  if (NEEDS_ANY_PRESS.has(method)) {
    const plugin = isRecord(params) && typeof params.plugin === "string" ? params.plugin : null;
    return { kind: "anywhere", plugin };
  }
  if (!NEEDS_ZONE_PRESS.has(method)) return null;
  return method === "card.answer" && narrowsOnly(params) ? null : ZONE;
}

/** Whether `method` ever needs a press: only then is its request read back (`maySend`). */
export function mayNeedPress(method: string): boolean {
  return NEEDS_ZONE_PRESS.has(method) || NEEDS_ANY_PRESS.has(method);
}

/**
 * Whether `method` may be sent now: it needs no press, or the person's press was seen where it
 * needs one. `params`: as they will go, read back from the encoded request, never the caller's
 * object (whose getters could answer one thing here and another to the encoder).
 */
export function maySend(method: string, params: unknown): boolean {
  const need = pressNeededFor(method, params);
  return need === null || personPressedFor(need);
}

/**
 * Whether the request `encoded` (`encodeRequest`'s text) for `method` may go: what the connection
 * asks before it sends. Only a method that may need a press is read back, with the parser taken at boot.
 */
export function maySendEncoded(method: string, encoded: string): boolean {
  if (!mayNeedPress(method)) return true;
  const message = nativeParse(encoded);
  return maySend(method, isRecord(message) ? message.params : undefined);
}
