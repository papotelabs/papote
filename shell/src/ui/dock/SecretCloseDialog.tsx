// The confirmation before a secret conversation that holds something is closed (mockup: Close secret
// conversation (confirm); state/secretClose.ts): its content and its child conversations are wiped
// for good, so it cannot be reopened. Keep open leaves it as it is; Close and wipe is the danger
// action. Mounted once, in the app.

import { Show } from "solid-js";
import { answerWipe, wipeRequest } from "../../state/secretClose";
import { scv, scvCount } from "../../state/secretConvStrings";
import { titleOrUntitled } from "../../state/conversationStrings";
import { Badge, Button, Dialog, DialogFooter } from "../lib";

export function SecretCloseDialog() {
  return (
    <Show when={wipeRequest()} keyed>
      {(r) => (
        <Dialog
          open
          title={r.title.trim() === "" ? scv("close.untitled") : scv("close.title", { title: titleOrUntitled(r.title) })}
          size="small"
          mark={<Badge icon="lock" tone="warning">{scv("badge")}</Badge>}
          data-dialog="close-secret"
          onClose={() => { answerWipe(false); }}
        >
          <p class="m-0 text-sm">{scv("close.body")}</p>
          <p class="m-0 text-xs text-muted" data-part="close-children">{r.children > 0 ? scvCount("close.children", r.children) : scv("close.stopped")}</p>
          <DialogFooter>
            <Button emphasis="low" data-action="keep-open" onPress={() => { answerWipe(false); }}>{scv("close.keep")}</Button>
            <Button tone="danger" icon="trash-2" data-action="close-and-wipe" onPress={() => { answerWipe(true); }}>{scv("close.wipe")}</Button>
          </DialogFooter>
        </Dialog>
      )}
    </Show>
  );
}
