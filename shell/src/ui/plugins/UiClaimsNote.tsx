// The warning a power plugin that claims part of Papote's own interface gets wherever its
// permissions are shown before it is added (the add card, the Add confirmation, the store page):
// "Power plugin: can change Papote's interface", then what it takes over, in words
// (state/uiClaimLines.ts). Drawn in the shell's warning tone, as NoSandboxNote is. Nothing for a
// plugin without claims, or a card written before them.

import { For, Show, createMemo } from "solid-js";
import { UI_CLAIMS_LINE, uiClaimLines, uiClaimsOf } from "../../state/uiClaimLines";
import { Glyph } from "../lib";
import { PWARN_LINE } from "./grantLook";

export function UiClaimsNote(props: { ui: unknown }) {
  const lines = createMemo(() => uiClaimLines(uiClaimsOf(props.ui)));
  return (
    <Show when={lines().length > 0}>
      <div class={PWARN_LINE} data-ui-claims role="note">
        <Glyph name="triangle-alert" />
        <div>
          <strong>{UI_CLAIMS_LINE}</strong>
          <ul class="m-0 ps-4">
            <For each={lines()}>{(line) => <li data-ui-claim={line.key}>{line.text}</li>}</For>
          </ul>
        </div>
      </div>
    </Show>
  );
}
