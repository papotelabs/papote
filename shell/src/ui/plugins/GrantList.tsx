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
// A power plugin that claims part of Papote's interface (`ui`) gets its warning and lines under
// the sandbox's (UiClaimsNote). A program given the person's tool folders (`programs.homes`) gets
// their large labels beside its chip, or, when the requests stand in for the rows, under them.

import type { BackendKind } from "@bindings/BackendKind";
import type { HostFlag } from "@bindings/HostFlag";
import type { PluginPermissions } from "@bindings/PluginPermissions";
import type { ProgramFlag } from "@bindings/ProgramFlag";
import type { RequestView } from "@bindings/RequestView";
import type { ToolHome } from "@bindings/ToolHome";
import type { ToolView } from "@bindings/ToolView";
import type { UnusableRoot } from "@bindings/UnusableRoot";
import { For, Show, createMemo, type JSX } from "solid-js";
import { grantRows } from "../../state/pluginAdmin";
import { HOST_LARGE, hostIsLarge } from "../../state/hostLines";
import { HOME_WORDS, SANDBOX_LINE, flagFor, homesFor } from "../../state/sandboxLines";
import { rootNote, unmatched } from "../../state/unusable";
import { CantStartLine, RootWarning } from "./UnusableNote";
import { NoSandboxNote } from "./NoSandboxNote";
import { UiClaimsNote } from "./UiClaimsNote";
import { RequestList } from "./RequestList";
import { PCHIP, PCHIP_UNUSABLE, PHOST, PERMS, PERMS_NONE, PGRANT, PGRANT_HEAD, PITEM, PITEM_FLAGGED, PLABEL_BIG, PLABELS, SANDBOX_NOTE } from "./grantLook";
import { ProgramLabels } from "./ProgramLabels";
import { Glyph } from "../lib";

/** The person's own tool folders a program is given (`programs.homes`): large. */
function HomeLabels(props: { program: string; homes: readonly ToolHome[] }) {
  return (
    <Show when={props.homes.length > 0}>
      <span class={PLABELS} data-homes={props.program}>
        <For each={props.homes}>
          {(home) => <span class={PLABEL_BIG} data-home={home}>{HOME_WORDS[home]}</span>}
        </For>
      </span>
    </Show>
  );
}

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
  /** What a power plugin claims of Papote's interface (`ui`): its warning and lines (UiClaimsNote). */
  ui?: unknown;
  /** Each program with its large class (`programFlags`), read with `programFlagsOf`. */
  programFlags?: readonly ProgramFlag[];
  /** Each host capability with its large mark (`hostFlags`), read with `hostFlagsOf`. */
  hostFlags?: readonly HostFlag[];
  /** The items it requests, each with its size (`requests`): drawn in place of the rows when any. */
  requests?: readonly RequestView[];
  /** Its tools with the size each declares. */
  tools?: readonly ToolView[];
  /** The requested items left unticked, and what ticking one does: without it the list is read only. */
  declined?: readonly string[];
  onToggle?: (item: string, ticked: boolean) => void;
  /** The requests' boxes shown but not pressable (while what they decide is being sent); false if left out. */
  disabled?: boolean;
}) {
  const rows = createMemo(() => grantRows(props.permissions));
  /** Each secret's label by id, so a requested secret reads by it. */
  const secretTitles = createMemo(() => Object.fromEntries(props.permissions.secrets.filter((s) => s.label.trim() !== "").map((s) => [s.id, s.label])));
  const unusable = () => props.unusable ?? [];
  // A list of requests says what the rows say, with sizes and boxes: it stands in for them.
  const asked = () => (props.requests?.length ?? 0) > 0;
  /** Each program given the person's tool folders, with them, as its chip of the rows names it. */
  const homed = createMemo(() =>
    (rows().find((r) => r.key === "programs")?.chips ?? []).flatMap((c) => {
      const homes = homesFor(props.permissions, c.text);
      return homes.length > 0 ? [{ program: c.text, homes }] : [];
    }),
  );
  const extra = createMemo(() => {
    const files = rows().find((r) => r.key === "files");
    return unmatched(unusable(), files && !asked() ? files.chips.map((c) => c.text) : []);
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
      <UiClaimsNote ui={props.ui} />
      <Show when={asked()}>
        <RequestList
          plugin={props.plugin}
          requests={props.requests ?? []}
          tools={props.tools}
          declined={props.declined}
          onToggle={props.onToggle}
          disabled={props.disabled}
          secretTitles={secretTitles()}
        />
        {/* The rows are not drawn, so each program given tool folders says so here, as its chip does there. */}
        <Show when={homed().length > 0}>
          <div class="flex flex-col gap-1 text-xs" data-part="homes">
            <For each={homed()}>
              {(h) => (
                <span class={PITEM_FLAGGED}>
                  <span class={PCHIP}>{h.program}</span>
                  <HomeLabels program={h.program} homes={h.homes} />
                </span>
              )}
            </For>
          </div>
        </Show>
      </Show>
      <Show when={!asked()}>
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
                          <ProgramLabels flag={flag()} />
                          <HomeLabels program={chip.text} homes={homes()} />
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
      </Show>
      <CantStartLine plugin={props.plugin} name={props.name ?? "The plugin"} unusable={unusable()} extra={extra()} />
    </div>
  );
}
