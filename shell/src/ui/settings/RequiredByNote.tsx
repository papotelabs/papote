// Why Remove is off for a plugin: the plugins added to this workspace that require it
// (`PluginView.requiredBy`), each a link to its store page, as "Demo requires it; remove Demo
// first." Drawn beside the disabled Remove… on a Marketplace card and on a store page; the
// button points at it with `aria-describedby`.

import type { PluginRef } from "@bindings/PluginRef";
import { For } from "solid-js";
import { listWords, refName } from "../../state/pluginAdmin";
import { nameSeparator, requiredByParts } from "../../state/pluginCountStrings";
import { followLink, showAddedParam, storeHref } from "../../state/router";
import { TOOL_LINK } from "../dock/look";
import { cx } from "../lib/native";
import { PLUG_BLOCKED } from "./marketLook";
import { Glyph } from "../lib";

export function RequiredByNote(props: {
  id: string;
  by: readonly PluginRef[];
  workspace: string;
  /** The Marketplace search to keep in the links' back link; null when none. */
  query: string | null;
  nameOf: (id: string) => string;
  class?: string;
}) {
  const names = () => props.by.map((p) => refName(p, props.nameOf));
  const parts = () => requiredByParts(props.by.length);
  return (
    <p id={props.id} class={cx(PLUG_BLOCKED, props.class)} data-required-by={props.by.map((p) => p.id).join(" ")}>
      <Glyph name="lock" />
      <span>
        <For each={props.by}>
          {(p, i) => {
            const href = () => storeHref(p.id, props.workspace, props.query, showAddedParam());
            return (
              <>
                {nameSeparator(i(), props.by.length)}
                <a class={TOOL_LINK} href={href()} data-action="open-requirer" onClick={(e) => { followLink(e, href()); }}>
                  {refName(p, props.nameOf)}
                </a>
              </>
            );
          }}
        </For>{" "}
        {parts()[1]}{listWords(names())}{parts()[2]}
      </span>
    </p>
  );
}
