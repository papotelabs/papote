// The grant confirmation after an install or an Undo (state/installFlow.ts): mounted once with the
// toasts, since the toast's Undo can ask for grants after the install view is gone.

import { Show } from "solid-js";
import { askingGrants, grantsAnswered, installGrants, installedName } from "../../state/installFlow";
import { GrantNewDialog } from "./GrantNewDialog";

export function InstallGrantsHost() {
  return (
    <Show when={askingGrants() && installGrants().length > 0}>
      <GrantNewDialog grants={installGrants()} nameOf={installedName} onClose={grantsAnswered} />
    </Show>
  );
}
