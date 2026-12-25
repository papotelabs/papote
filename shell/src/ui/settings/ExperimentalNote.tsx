// The quiet line left where a flag of Settings › Experimental that is off hides something (mockups
// settings-general's `#xp-upd-off`, settings-marketplace's `.xr-off`): what is off, and a link to
// Experimental to turn it on.

import { Show } from "solid-js";
import { aroundLink, xp } from "../../state/experimentalStrings";
import { followLink, settingsHref } from "../../state/router";
import { TOOL_LINK } from "../dock/look";
import { Glyph } from "../lib";
import { XP_OFF } from "./look";

export function ExperimentalNote(props: {
  /** The sentence, its `{link}` where the link to Experimental goes. */
  text: string;
  /** The workspace whose frame Settings keeps (`?ws`). */
  workspace: string | null;
  /** Which flag hides the part: `data-experimental-off`, for tests and links. */
  flag: "remoteMarketplace" | "updates" | "mcpServers" | "connectedAccounts";
}) {
  const href = () => settingsHref("experimental/features", props.workspace);
  const parts = () => aroundLink(props.text);
  return (
    <p class={XP_OFF} data-experimental-off={props.flag}>
      <Glyph name="flask-conical" />
      <span>
        {parts().before}
        <Show when={parts().after !== undefined}>
          <a class={TOOL_LINK} href={href()} data-action="open-experimental" onClick={(e) => { followLink(e, href()); }}>
            {xp("off.link")}
          </a>
          {parts().after}
        </Show>
      </span>
    </p>
  );
}
