// The line under a failed call that needed a secret while the store was locked (mockup
// generic/core-cards.html, #k-store-locked): "The secret store is locked", Unlock…, and once it is
// unlocked, that the agent can be asked again. Drawn for a failed result whose `failure` is `secretStoreLocked`.

import { Show } from "solid-js";
import { useSecrets } from "../../state/secrets";
import { secx } from "../../state/secretStrings";
import { askUnlock } from "../../state/unlockPrompt";
import { Button, Glyph } from "../lib";
import { BADGE_CORE } from "../look";
import { SX_LOCKED_LINE, SX_UNLOCKED_LINE } from "./look";

export function LockedLine(props: { tool: string }) {
  const topic = useSecrets();
  const locked = () => topic().data?.status.locked ?? true;
  return (
    <Show
      when={locked()}
      fallback={<p class={SX_UNLOCKED_LINE} data-locked-line="unlocked">{secx("line.unlocked")}</p>}
    >
      <div class={SX_LOCKED_LINE} data-locked-line="locked" data-tool={props.tool}>
        <Glyph name="lock" />
        <span class="text-sm font-semibold">{secx("line.locked")}</span>
        <span class="text-muted">{secx("line.lockedMeta")}</span>
        <span class="flex-1" />
        <Button tone="primary" data-action="unlock-store" onPress={() => { askUnlock(); }}>{secx("store.unlock")}</Button>
        <span class={BADGE_CORE}>{secx("line.badge")}</span>
      </div>
    </Show>
  );
}
