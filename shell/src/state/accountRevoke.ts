// Revoke on a "Used by" entry of Settings › Connected accounts (design: Connected accounts › 4.6):
// takes one account from one plugin in one workspace, with no confirm, since a card grants it again.
// The account stays. The server publishes the topic `accounts` after it, removed or not, so the
// entry leaves Used by from there: `removed: false` (it was already gone) says nothing. The shell
// keeps only which entry is being revoked, and the last failure in words.

import type { AccountUse } from "@bindings/AccountUse";
import type { AccountsRevokeGrantParams } from "@bindings/AccountsRevokeGrantParams";
import type { AccountsRevokeGrantResult } from "@bindings/AccountsRevokeGrantResult";
import { type Accessor, createSignal } from "solid-js";

export interface RevokeDeps {
  revoke: (params: AccountsRevokeGrantParams) => Promise<AccountsRevokeGrantResult>;
  /** A failed `accounts.revokeGrant` in words. */
  failed: (error: unknown) => string;
}

export interface RevokeFlow {
  /** Whether `use`'s Revoke is being asked. */
  busy: (use: AccountUse) => boolean;
  /** Why the last Revoke failed, in words; null when none. */
  error: Accessor<string | null>;
  /** Revokes `use`; a press while it is asked already does nothing. */
  revoke: (use: AccountUse) => Promise<void>;
}

/** A Used by entry's key: its workspace and plugin, as the row's `data-use` names it. */
export function useKey(use: AccountUse): string {
  return `${use.workspace}/${use.plugin}`;
}

/** The Revoke flow of `account`'s Used by entries, for the life of its row. */
export function createRevokeFlow(account: Accessor<string>, deps: RevokeDeps): RevokeFlow {
  const [asking, setAsking] = createSignal<ReadonlySet<string>>(new Set());
  const [error, setError] = createSignal<string | null>(null);
  const mark = (key: string, on: boolean) => {
    setAsking((was) => {
      const next = new Set(was);
      if (on) next.add(key);
      else next.delete(key);
      return next;
    });
  };
  const revoke = async (use: AccountUse) => {
    const key = useKey(use);
    if (asking().has(key)) return;
    mark(key, true);
    setError(null);
    try {
      await deps.revoke({ account: account(), plugin: use.plugin, workspace: use.workspace });
    } catch (err) {
      setError(deps.failed(err));
    } finally {
      mark(key, false);
    }
  };
  return { busy: (use) => asking().has(useKey(use)), error, revoke };
}
