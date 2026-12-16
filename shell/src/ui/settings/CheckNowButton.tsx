// The Papote card's Check now (PapoteCard.tsx): it first asks whether the plugins are checked too
// (state/checkNow.ts), plugin updates on or off. Papote and plugins, the recommended answer, comes
// first; Cancel, Escape or the close button check nothing. With plugin updates off in Settings ›
// Experimental, the server refuses the plugins' check and Papote and plugins quietly falls back to
// Papote's check alone, as any refused check does.

import { createSignal } from "solid-js";
import type { CheckScope } from "../../state/checkNow";
import { checkNow } from "../../state/checkNowRun";
import { updates } from "../../state/updateClient";
import { Button, Dialog } from "../lib";
import { gs } from "./generalStrings";

export function CheckNowButton() {
  const [asking, setAsking] = createSignal(false);
  const busy = () => updates.state.command !== null || checkNow.running();
  const label = () => {
    if (updates.state.command === "check") return gs("card.checkingShort");
    return checkNow.running() ? gs("card.checkingPlugins") : gs("card.checkNow");
  };
  const choose = (scope: CheckScope) => {
    setAsking(false);
    void checkNow.run(scope);
  };
  return (
    <>
      <Button
        data-action="update-check"
        disabled={busy()}
        aria-busy={checkNow.running() ? "true" : undefined}
        aria-haspopup="dialog"
        onPress={() => { setAsking(true); }}
      >
        {label()}
      </Button>
      <Dialog open={asking()} size="small" title={gs("ask.title")} data-dialog="update-check-scope" onClose={() => { setAsking(false); }}>
        <p class="m-0 text-sm">{gs("ask.lede")}</p>
        {/* The recommended answer first, as the person reads and tabs; Cancel apart, at the end. */}
        <div class="flex flex-wrap items-center gap-2">
          <Button tone="primary" data-action="update-check-all" onPress={() => { choose("papote-and-plugins"); }}>{gs("ask.all")}</Button>
          <Button data-action="update-check-papote" onPress={() => { choose("papote"); }}>{gs("ask.papote")}</Button>
          <span class="flex-1" />
          <Button emphasis="low" data-action="update-check-cancel" onPress={() => { setAsking(false); }}>{gs("ask.cancel")}</Button>
        </div>
      </Dialog>
    </>
  );
}
