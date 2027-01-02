// Step 3 of the New workspace dialog (state/newWorkspaceFlow.ts): the workspace was created, and
// some starters were not added. Each says why (changeErrorText's sentence, or the core's verdict
// that it cannot start here); one whose request changed shows its new ask, to confirm by Retry.
// The heading takes the focus as the step shows.

import { For, Match, Show, Switch } from "solid-js";
import type { Failure } from "../../state/newWorkspaceFlow";
import type { Declined } from "../../state/requests";
import { stt } from "../../state/starterStrings";
import { InvestigateError } from "../InvestigateButton";
import { failureLine } from "../../state/starterAdd";
import { AskedGrants } from "./StarterAsks";

export function StarterResult(props: {
  workspaceName: string;
  failures: readonly Failure[];
  declined: Declined;
  onToggle: (plugin: string, item: string, ticked: boolean) => void;
  /** A changed ask's boxes shown but not pressable, while Retry adds; false if left out. */
  disabled?: boolean;
  headingRef: (el: HTMLElement) => void;
}) {
  const messages = () => props.failures.flatMap((f) => (f.outcome.kind === "failed" ? [failureLine(f.asked.name, f.outcome.message)] : []));
  return (
    <div class="flex flex-col gap-3" data-part="starter-result">
      <h3 class="m-0 text-md outline-none" tabindex="-1" ref={props.headingRef} data-part="created">{stt("result.created", { name: props.workspaceName })}</h3>
      <div class="flex flex-col gap-2" role="alert">
        <p class="m-0 text-sm">{stt("result.notAdded")}</p>
        <ul class="m-0 flex list-none flex-col gap-2 p-0">
          <For each={props.failures}>
            {(f) => (
              <li class="flex flex-col gap-2" data-failed={f.asked.id} data-outcome={f.outcome.kind}>
                <Switch>
                  <Match when={f.outcome.kind === "failed" ? f.outcome : null}>
                    {(o) => <p class="m-0 text-xs text-bad-text">{failureLine(f.asked.name, o().message)}</p>}
                  </Match>
                  <Match when={f.outcome.kind === "changed"}>
                    <p class="m-0 text-xs text-bad-text">{stt("result.changed", { plugin: f.asked.name })}</p>
                  </Match>
                </Switch>
              </li>
            )}
          </For>
        </ul>
      </div>
      <For each={props.failures}>
        {(f) => (
          <Show when={f.outcome.kind === "changed" ? f.outcome.asked : null}>
            {(asked) => <AskedGrants asked={asked()} declined={props.declined} onToggle={props.onToggle} disabled={props.disabled} />}
          </Show>
        )}
      </For>
      <Show when={messages().length > 0}>
        <InvestigateError surface="workspace" area="New workspace dialog: starter plugins" message={messages().join("\n")} details={{ Workspace: props.workspaceName }} />
      </Show>
    </div>
  );
}
