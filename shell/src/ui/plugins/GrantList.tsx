// What a plugin asks for, as the add-plugin card draws it (mockup core-cards, #k-add-plugin's
// `.pgrant`): folders, programs, network, embeds when any, secrets; an empty line says so. Used by
// the card and by the Add confirmation of Settings › Marketplace.
//
// A folder the plugin could not start with here (`unusable`, the core's `unusableHere`) is flagged
// beside its chip, and a line under the list says it cannot start; a root no chip shows is named
// on that line. A root the core flags `noFolder` is flagged beside its chip with a link to the
// Folder setting. No mockup draws this yet: it takes the
// shell's warning tone (`--bad-*`), drawn by UnusableNote.
//
// The sandbox's lines (wiki: Plugin sandbox › What the add card says): "Runs in the Papote
// sandbox" under the head for a `wasm` backend, and beside each program "Can run commands as you",
// with the large-permission warning when the core classed it. A plan or card written before
// `backend` and `programFlags` existed has neither, and gets no line.
//
// What it asks Papote itself to do (`permissions.host`: screenshots, the clipboard, a system-wide
// key) is a line of sentences, each with the large mark when the core flagged it (`hostFlags`).

import type { BackendKind } from "@bindings/BackendKind";
import type { HostFlag } from "@bindings/HostFlag";
import type { PluginPermissions } from "@bindings/PluginPermissions";
import type { ProgramFlag } from "@bindings/ProgramFlag";
import type { UnusableRoot } from "@bindings/UnusableRoot";
import { For, Show, createMemo, type JSX } from "solid-js";
import { grantRows } from "../../state/pluginAdmin";
import { HOST_LARGE, hostIsLarge } from "../../state/hostLines";
import { HOME_WORDS, LARGE_WORDS, RUNS_AS_YOU, SANDBOX_LINE, flagFor, homesFor } from "../../state/sandboxLines";
import { rootNote, unmatched } from "../../state/unusable";
import { CantStartLine, RootWarning } from "./UnusableNote";
import { NoSandboxNote } from "./NoSandboxNote";
import { PCHIP, PCHIP_UNUSABLE, PHOST, PERMS, PERMS_NONE, PGRANT, PGRANT_HEAD, PITEM, PITEM_FLAGGED, PLABEL, PLABEL_BIG, PLABELS, SANDBOX_NOTE } from "./grantLook";
import { Glyph } from "../lib";

export function GrantList(props: {
  permissions: PluginPermissions;
  title: JSX.Element;
  plugin: string;
  /** The plugin's display name, for the warning line. */
  name?: string;
  unusable?: readonly UnusableRoot[];
  /** The workspace's slug, for the link to its Folder setting. */
  workspace?: string | null;
  /** The backend's kind (`backend`): `wasm` gets the sandbox line. */
  backend?: BackendKind | null;
  /** Each program with its large class (`programFlags`), read with `programFlagsOf`. */
  programFlags?: readonly ProgramFlag[];
  /** Each host capability with its large mark (`hostFlags`), read with `hostFlagsOf`. */
  hostFlags?: readonly HostFlag[];
}) {
  const rows = createMemo(() => grantRows(props.permissions));
  const unusable = () => props.unusable ?? [];
  const extra = createMemo(() => {
    const files = rows().find((r) => r.key === "files");
    return unmatched(unusable(), files ? files.chips.map((c) => c.text) : []);
  });
  return (
    <div class={PGRANT} data-grants={props.plugin}>
      <div class={PGRANT_HEAD}>
        <b>{props.title}</b>
        <span class="flex-1" />
        <span class="text-xs text-muted">read from its manifest by Papote</span>
      </div>
      <Show when={props.backend === "wasm"}>
        <p class={SANDBOX_NOTE} data-sandbox="wasm">
          <Glyph name="lock" /> <em>{SANDBOX_LINE}</em>
        </p>
      </Show>
      <NoSandboxNote backend={props.backend} />
      <dl class={PERMS}>
        <For each={rows()}>
          {(row) => (
            <>
              <dt data-perm={row.key}>
                <Glyph name={row.icon} /> {row.label}
              </dt>
              <dd>
                <Show when={row.chips.length > 0} fallback={<span class={PERMS_NONE}>{row.none}</span>}>
                  <For each={row.chips}>
                    {(chip) => {
                      const note = () => (row.key === "files" ? rootNote(unusable(), chip.text) : null);
                      const flag = () => (row.key === "programs" ? flagFor(props.programFlags ?? [], chip.text) : null);
                      const homes = () => (row.key === "programs" ? homesFor(props.permissions, chip.text) : []);
                      const capability = chip.capability;
                      if (capability !== undefined) {
                        return (
                          <span class={PITEM_FLAGGED} data-host={capability}>
                            <span class={PHOST}>{chip.text}</span>
                            <Show when={hostIsLarge(props.hostFlags ?? [], capability)}>
                              <span class={PLABEL_BIG} data-large={capability}>{HOST_LARGE}</span>
                            </Show>
                          </span>
                        );
                      }
                      return (
                        // A flagged program takes its own line with its labels; any other chip flows as before.
                        <span class={flag() === null && homes().length === 0 ? PITEM : PITEM_FLAGGED}>
                          <span
                            class={note() === null ? PCHIP : PCHIP_UNUSABLE}
                            data-unusable={note()?.kind === "unusable" ? "" : undefined}
                          >
                            {chip.text}
                            <Show when={chip.note}>{(n) => <i>{n()}</i>}</Show>
                          </span>
                          <Show when={flag()}>
                            {(f) => (
                              <span class={PLABELS} data-program={f().name}>
                                <span class={PLABEL}>{RUNS_AS_YOU}</span>
                                <Show when={f().large}>
                                  {(large) => <span class={PLABEL_BIG} data-large={large()}>{LARGE_WORDS[large()]}</span>}
                                </Show>
                              </span>
                            )}
                          </Show>
                          {/* The person's own tool folders the program is given: large, as the core's grant says. */}
                          <Show when={homes().length > 0}>
                            <span class={PLABELS} data-homes={chip.text}>
                              <For each={homes()}>
                                {(home) => <span class={PLABEL_BIG} data-home={home}>{HOME_WORDS[home]}</span>}
                              </For>
                            </span>
                          </Show>
                          <Show when={note()}>
                            {(n) => <RootWarning root={chip.text} note={n()} workspace={props.workspace ?? null} />}
                          </Show>
                        </span>
                      );
                    }}
                  </For>
                </Show>
              </dd>
            </>
          )}
        </For>
      </dl>
      <CantStartLine plugin={props.plugin} name={props.name ?? "The plugin"} unusable={unusable()} extra={extra()} />
    </div>
  );
}
