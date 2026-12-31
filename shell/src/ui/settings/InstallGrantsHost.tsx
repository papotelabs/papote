// The grant confirmation after an install or an Undo (state/installFlow.ts): mounted once with the
// toasts, since the toast's Undo can ask for grants after the install view is gone. Each opening
// is a new dialog with what waits then; closing it dismisses what it left ungranted.

import { Show } from "solid-js";
import { grantsAnswered, installedName, shownGrants } from "../../state/installFlow";
import { GrantNewDialog } from "./GrantNewDialog";

export function InstallGrantsHost() {
  return (
    <Show when={shownGrants()} keyed>
      {(shown) => <GrantNewDialog grants={shown.grants} occasion="update" nameOf={installedName} onClose={(left) => void grantsAnswered(left)} />}
    </Show>
  );
}
