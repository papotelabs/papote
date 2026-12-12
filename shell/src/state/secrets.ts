// The secret store as views use it (wiki: Secrets › As built): the topic `secrets` (the store's
// state and which secrets are set, never a value) and the `secrets.*` calls. A password or a value
// passes through here once, to the request, and is kept nowhere: not in a store, a cache or a log.

import type { PluginSecrets } from "@bindings/PluginSecrets";
import type { SecretRevealAction } from "@bindings/SecretRevealAction";
import type { SecretStoreStatus } from "@bindings/SecretStoreStatus";
import type { SecretsSnapshot } from "@bindings/SecretsSnapshot";
import type { WorkspaceSlug } from "@bindings/WorkspaceSlug";
import type { Accessor } from "solid-js";
import type { TopicState } from "../api/topics";
import { connection, useTopic } from "./client";

/** The topic `secrets` while the calling component lives. */
export function useSecrets(): Accessor<TopicState<SecretsSnapshot>> {
  return useTopic<SecretsSnapshot>(() => "secrets");
}

/** Opens the store with the master password; the topic's patch follows. */
export function unlockStore(password: string): Promise<SecretStoreStatus> {
  return connection.request("secrets.unlock", { password });
}

export function lockStore(): Promise<SecretStoreStatus> {
  return connection.request("secrets.lock", {});
}

/** Sets the master password (from the vault or with no store yet), or changes it with `current`. */
export function setMasterPassword(password: string, current: string | null): Promise<SecretStoreStatus> {
  return connection.request("secrets.setPassword", current === null ? { password } : { password, current });
}

/** Moves the key into the OS vault; `password` when the store is locked. */
export function moveKeyToVault(password: string | null): Promise<SecretStoreStatus> {
  return connection.request("secrets.useVault", password === null ? {} : { password });
}

/** A plugin's declared secrets and which are set (`set` is null while the store is locked). */
export function listSecrets(plugin: string): Promise<PluginSecrets> {
  return connection.request("secrets.list", { plugin });
}

export function setSecret(plugin: string, id: string, value: string): Promise<PluginSecrets> {
  return connection.request("secrets.set", { plugin, id, value });
}

export function clearSecret(plugin: string, id: string): Promise<PluginSecrets> {
  return connection.request("secrets.clear", { plugin, id });
}

/** A `secret` card's value, for this press of Show or Copy only: the caller keeps it nowhere. */
export async function revealSecret(card: string, action: SecretRevealAction): Promise<string> {
  return (await connection.request("secrets.reveal", { card, action })).value;
}

/** A plugin's secret setting's value, for this press of Show on its settings page only: the caller keeps it nowhere. */
export async function revealSetting(workspace: WorkspaceSlug, plugin: string, id: string): Promise<string> {
  return (await connection.request("secrets.revealSetting", { workspace, plugin, id })).value;
}
