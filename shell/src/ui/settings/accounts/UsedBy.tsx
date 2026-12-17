// An account's "Used by" (design: Connected accounts › 4.6): each plugin that may use it, in which
// workspace, by their names, each with Revoke (state/accountRevoke.ts). No confirm: a card grants it
// again. The entry leaves when the topic `accounts` says so; a failure is said under the list.

import type { AccountView } from "@bindings/AccountView";
import { For, Show } from "solid-js";
import { createRevokeFlow, useKey } from "../../../state/accountRevoke";
import { revokeErrorText } from "../../../state/accountRules";
import { revokeGrant } from "../../../state/accounts";
import { acx } from "../../../state/accountStrings";
import { messageOf } from "../../../state/client";
import { noteDisabled } from "../../../state/experimental";
import { Button, Glyph } from "../../lib";
import { NMETA } from "../../look";
import { AC_USE, AC_USED, AC_USES } from "./look";

export function UsedBy(props: { account: AccountView; providerName: string }) {
  const flow = createRevokeFlow(() => props.account.id, {
    revoke: revokeGrant,
    failed: (error) => {
      noteDisabled(error);
      return revokeErrorText(error, props.providerName, messageOf);
    },
  });
  const headId = () => `account-${props.account.id}-used`;
  return (
    <>
      <Show when={props.account.usedBy.length > 0} fallback={<span class={NMETA} data-part="used-none">{acx("account.usedNone")}</span>}>
        <div class={AC_USED}>
          <span id={headId()}>{acx("account.usedBy")}</span>
          <ul class={AC_USES} aria-labelledby={headId()} data-part="used-by">
            <For each={props.account.usedBy}>
              {(use) => (
                <li class={AC_USE} data-use={useKey(use)}>
                  <span><b>{use.pluginName}</b> · {use.workspaceName}</span>
                  <Button
                    size="small"
                    emphasis="low"
                    disabled={flow.busy(use)}
                    aria-busy={flow.busy(use)}
                    aria-label={acx("account.revokeLabel", { account: props.account.label, plugin: use.pluginName, workspace: use.workspaceName })}
                    data-action="account-revoke-grant"
                    onPress={() => void flow.revoke(use)}
                  >
                    {flow.busy(use) ? acx("account.revoking") : acx("account.revoke")}
                  </Button>
                </li>
              )}
            </For>
          </ul>
        </div>
      </Show>
      <Show when={flow.error()}>
        {(m) => <p class="m-0 text-xs text-bad-text" role="alert" data-part="revoke-error"><Glyph name="circle-alert" /> {m()}</p>}
      </Show>
    </>
  );
}
