// The warning a plugin with a `native` backend gets wherever its permissions are shown (the add
// card, the Add confirmation, the store page, the plugin's grants): only a power plugin may have
// one, and it runs as the person with no sandbox, so nothing it lists is enforced. Drawn in the
// shell's warning tone, as a root that cannot start is (UnusableNote).

import { Show } from "solid-js";
import type { BackendKind } from "@bindings/BackendKind";
import { NO_SANDBOX_LINE } from "../../state/sandboxLines";
import { PWARN_LINE } from "./grantLook";
import { Glyph } from "../lib";

export function NoSandboxNote(props: { backend: BackendKind | null | undefined }) {
  return (
    <Show when={props.backend === "native"}>
      <p class={PWARN_LINE} data-sandbox="native" role="note">
        <Glyph name="triangle-alert" /> <strong>{NO_SANDBOX_LINE}</strong>
      </p>
    </Show>
  );
}
