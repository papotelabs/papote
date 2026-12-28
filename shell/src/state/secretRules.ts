// The secret store's rules as the shell applies them, pure so they are tested without a page:
// which refusal a failure is, what a new password must be, what the store's state reads as, and
// whether a failed call's text says the store was locked (wiki: Secrets › As built).

import type { SecretStoreStatus } from "@bindings/SecretStoreStatus";
import type { SecretsRefusal } from "@bindings/SecretsRefusal";
import { RpcFailure, codes } from "../api/rpc";
import { isRecord } from "../api/patch";
import { secx } from "./secretStrings";

/** The server's minimum for a master password (wiki: Secrets › As built, departures). */
export const MIN_PASSWORD = 8;

const REFUSALS: readonly SecretsRefusal[] = [
  "locked",
  "wrongPassword",
  "noPassword",
  "noVault",
  "notPasswordMode",
  "weakPassword",
  "unreadable",
  "unavailable",
];

/** The refusal a `secrets.*` failure carries (`-32002`, `SecretsRefusalData`), or null for any other failure. */
export function secretsRefusalOf(error: unknown): SecretsRefusal | null {
  if (!(error instanceof RpcFailure) || error.code !== codes.conflict || !isRecord(error.data)) return null;
  const reason = error.data.reason;
  return REFUSALS.find((r) => r === reason) ?? null;
}

/** A refusal in words. */
export function refusalText(reason: SecretsRefusal): string {
  return secx(`refusal.${reason}`, { min: MIN_PASSWORD });
}

/** A `secrets.*` failure in words: the refusal's own, else what the server said. */
export function secretsErrorText(error: unknown, fallback: (error: unknown) => string): string {
  const reason = secretsRefusalOf(error);
  return reason === null ? fallback(error) : refusalText(reason);
}

/** A password form's fields: the current password, the new one, the new one typed again. */
export type PasswordField = "current" | "first" | "again";

/** A typing mistake in a password form: what to say, and the field to say it under. */
export interface PasswordMistake {
  field: PasswordField;
  text: string;
}

/**
 * Why a new password (typed twice) cannot be sent, at the field it is about: the first when it is
 * empty or too short, the second when the two differ. Null when it can. Never says the password.
 */
export function newPasswordMistake(password: string, again: string): PasswordMistake | null {
  if (password === "") return { field: "first", text: secx("check.empty") };
  if (Array.from(password).length < MIN_PASSWORD) return { field: "first", text: secx("check.short", { min: MIN_PASSWORD }) };
  if (password !== again) return { field: "again", text: secx("check.mismatch") };
  return null;
}

/**
 * The typing mistake a refused `secrets.*` call names: a wrong current password, or a new one the
 * server finds too short. Null for a real failure (an unreadable file, no vault…), which is said
 * apart and offers Investigate.
 */
export function refusedPasswordMistake(error: unknown): PasswordMistake | null {
  const reason = secretsRefusalOf(error);
  if (reason === "wrongPassword") return { field: "current", text: secx("check.wrongCurrent") };
  if (reason === "weakPassword") return { field: "first", text: secx("check.short", { min: MIN_PASSWORD }) };
  return null;
}

/** What the store's head says: the four states the mockup draws, a problem, or not set up yet. */
export type StoreState = "vault" | "open" | "locked" | "novault-open" | "not-created" | "problem";

export function storeStateOf(status: SecretStoreStatus): StoreState {
  if (status.problem !== undefined) return "problem";
  if (!status.created) return "not-created";
  if (status.locked) return "locked";
  if (status.mode === "vault") return "vault";
  return status.vaultAvailable ? "open" : "novault-open";
}

/** How many secrets are set, and of how many plugins, from the topic's `set`. */
export function heldCount(set: Readonly<Record<string, readonly string[]>>): { count: number; plugins: number } {
  let count = 0;
  let plugins = 0;
  for (const ids of Object.values(set)) {
    if (ids.length === 0) continue;
    plugins += 1;
    count += ids.length;
  }
  return { count, plugins };
}

/** `secret:<plugin>/<id>` split, or null for anything else. */
export function secretRefOf(reference: string): { plugin: string; id: string } | null {
  const m = /^secret:([^/\s]+)\/([^/\s]+)$/.exec(reference);
  return m?.[1] !== undefined && m[2] !== undefined ? { plugin: m[1], id: m[2] } : null;
}
