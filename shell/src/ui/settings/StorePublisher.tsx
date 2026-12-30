// A store page's "by <publisher>" and "Reviewed by Papote" in its header (StorePage): the name its
// own source signed for the very version installed when there is one, else the manifest's, with
// the manifest's address only beside the manifest's own name (state/storePage.ts's shownPublisher);
// the mark only for that signed, reviewed version (RemoteFacts, state/marketRemote.ts's signedCopy).

import type { Publisher } from "@bindings/Publisher";
import { Show } from "solid-js";
import type { RemoteFacts } from "../../state/marketRemote";
import { onExternalClick } from "../../state/external";
import { shownPublisher } from "../../state/storePage";
import { TOOL_LINK } from "../dock/look";
import { ReviewedMark } from "./ReviewedMark";
import { mp } from "./storeStrings";
import { RichText } from "./WithPart";

export function StorePublisher(props: { publisher: Publisher | undefined; remote: RemoteFacts | null }) {
  const shown = () => shownPublisher(props.publisher, props.remote?.signedPublisher ?? null);
  return (
    <>
      <Show when={shown()}>
        {(p) => (
          <>
            <RichText
              text={mp("by")}
              parts={{
                publisher: () => (
                  <Show when={p().url} fallback={<span>{p().name}</span>}>
                    {(href) => (
                      <a
                        class={TOOL_LINK}
                        href={href()}
                        target="_blank"
                        rel="noopener noreferrer"
                        title={href()}
                        data-link="publisher"
                        onClick={(e) => { onExternalClick(e, href()); }}
                        onAuxClick={(e) => { onExternalClick(e, href()); }}
                      >
                        {p().name}
                      </a>
                    )}
                  </Show>
                ),
              }}
            />{" "}
          </>
        )}
      </Show>
      <Show when={props.remote?.reviewed === true}><ReviewedMark /> </Show>
    </>
  );
}
