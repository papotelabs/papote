// Enter on a line with several links (wiki: Log widget, "Links", keyboard route): a small menu of
// them, at the line, from the library's Menu. Choosing one activates it; Esc gives the log the focus.

import { For } from "solid-js";
import { Menu, MenuItem } from "../ui/lib/Menu";
import type { LinkChoice } from "./LogKeys";
import type { LinkSpan } from "./links";
import { t } from "./strings";

export function LinkChoiceMenu(props: { choice: LinkChoice | null; near: HTMLElement | undefined; onChoose: (n: number, link: LinkSpan) => void; onClose: () => void }) {
  return (
    <Menu open={props.choice !== null} at={props.choice?.at ?? null} near={props.near} label={t("menu.links", { line: props.choice?.n ?? 0 })} onClose={() => { props.onClose(); }} data-log-links-menu>
      <For each={props.choice?.links ?? []}>
        {(link) => <MenuItem label={link.text} icon={link.link.kind === "url" ? "link" : "file"} onSelect={() => { props.onChoose(link.n, link.link); }} />}
      </For>
    </Menu>
  );
}
