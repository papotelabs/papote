// Settings › This workspace › Folder (wiki: Plugin sandbox › The workspace folder and the data
// folders). Shows the snapshot's `workspace.folder`; Save and Clear send one `settings.set`. The
// new folder comes back as the topic's `set ["workspace","folder"]` patch, which this reads: the
// result is never used. A refused path shows the server's message as it is.

import type { Workspace } from "@bindings/Workspace";
import { Show, createEffect, createSignal, on } from "solid-js";
import { InvestigateError } from "../InvestigateButton";
import { messageOf, setSettings } from "../../state/client";
import { fragment } from "../../state/router";
import { HOST_OS } from "../../state/unusable";
import {
  clearButton,
  folderFieldText,
  folderPlaceholder,
  pendingAfterSave,
  saveFolder,
  shownFolder,
} from "../../state/workspaceFolder";
import { shellBrowser } from "../../state/fs";
import { Button, PathField } from "../lib";
import { Confirm } from "../lib/feedback/Feedback";
import { CARD, SETROW_STACK, WS_ACTIONS, WS_FOLDER_FIELD, WS_FOLDER_NOW } from "./look";
import { NMAIN } from "../look";
import { lim } from "./limitStrings";
import { tw } from "./thisWorkspaceStrings";

/** The address fragment the plugin warnings link here with (UnusableNote's folderSettingHref), without `#`. */
const ANCHOR = "workspace-folder";

/** What the page says after a save that went through. */
function savedNote(outcome: { kind: "unchanged" | "saved"; folder?: string | null }): string {
  if (outcome.kind === "unchanged") return tw("folder.unchanged");
  return outcome.folder === null ? tw("folder.cleared") : lim("saved");
}

export function WorkspaceFolder(props: { workspace: Workspace }) {
  // A snapshot from a server older than the field has none: read it as not set.
  const saved = () => props.workspace.folder ?? null;
  const [draft, setDraft] = createSignal<string | null>(null);
  const [error, setError] = createSignal<string | null>(null);
  const [saving, setSaving] = createSignal(false);
  const [done, setDone] = createSignal<string | null>(null);
  /** The folder Clear asks about, while its question is open. */
  const [clearing, setClearing] = createSignal<string | null>(null);

  // The folder just saved, shown until the topic's patch changes the snapshot: no flash of the
  // previous one in between.
  const [pending, setPending] = createSignal<string | undefined>(undefined);
  createEffect(on(saved, () => { setPending(undefined); }, { defer: true }));

  // The page stays mounted when `?ws=` names another workspace: what was typed, said or waited
  // for here was about the previous one, and must not be saved to this one.
  createEffect(on(() => props.workspace.slug, () => {
    setDraft(null);
    setError(null);
    setDone(null);
    setPending(undefined);
    setClearing(null);
  }, { defer: true }));

  // Reached from a plugin's "Set the folder" link, at once or later on the same page: brought into
  // view, its field focused (the page rings the card, SettingsView).
  let input: HTMLInputElement | undefined;
  createEffect(on(fragment, (f) => {
    if (f !== ANCHOR) return;
    input?.scrollIntoView({ block: "center" });
    input?.focus({ preventScroll: true });
  }));

  const fieldText = () => folderFieldText(draft(), pending(), saved());
  const current = () => shownFolder(pending(), saved());
  const clearState = () => clearButton(pending(), saved());
  const browser = shellBrowser();
  /** Typed or chosen: the draft, until Save. */
  const edit = (text: string) => { setDraft(text); setPending(undefined); setError(null); setDone(null); };

  const send = async (clear: boolean) => {
    if (saving()) return;
    setError(null);
    setDone(null);
    setSaving(true);
    const slug = props.workspace.slug;
    const outcome = await saveFolder(slug, draft(), saved(), clear, setSettings);
    setSaving(false);
    // Switched to another workspace while the request ran: its answer is not about this page.
    if (props.workspace.slug !== slug) return;
    switch (outcome.kind) {
      case "invalid":
        setError(outcome.error);
        return;
      case "failed":
        setError(messageOf(outcome.error));
        return;
      case "unchanged":
      case "saved":
        // Back to showing the snapshot, which the topic's patch updates; until it does, the
        // folder just saved.
        if (outcome.kind === "saved") setPending(pendingAfterSave(outcome.folder, saved()));
        setDraft(null);
        setDone(savedNote(outcome));
    }
  };

  return (
    <form
      class={CARD}
      id="workspace-folder"
      aria-labelledby="folder-h"
      novalidate
      onSubmit={(e) => { e.preventDefault(); void send(false); }}
    >
      <div>
        <h2 id="folder-h">{tw("folder.title")}</h2>
        <p class="text-xs text-muted" id="folder-hint">{tw("folder.intro")}</p>
      </div>
      <div class={SETROW_STACK}>
        <div class={NMAIN}>
          <b>{tw("folder.current")}</b>
          <span class={WS_FOLDER_NOW} data-folder-current="">
            <Show when={current()} fallback={<span class="text-muted">{tw("folder.none")}</span>}>
              {(path) => <>{path()}</>}
            </Show>
          </span>
        </div>
      </div>
      <div class={WS_FOLDER_FIELD}>
        {/* The shell's own picker: the whole machine the server runs on. Choose only fills the
            field, as typing does; Save (and the server's check) records it. */}
        <PathField
          ref={(el) => { input = el; }}
          id="folder-input"
          label={tw("folder.path")}
          mode="folder"
          browser={browser}
          verify={false}
          name="folder"
          data-setting="folder"
          placeholder={folderPlaceholder(HOST_OS)}
          aria-describedby={error() ? "folder-hint folder-error" : "folder-hint"}
          aria-invalid={error() ? "true" : undefined}
          value={fieldText()}
          start={current() ?? undefined}
          onInput={edit}
          onChange={(pick) => { if (pick.kind !== null) edit(pick.path); }}
        />
      </div>
      <div class={WS_ACTIONS}>
        <Button type="submit" tone="primary" disabled={saving()} data-action="save-workspace-folder">
          {saving() ? lim("saving") : lim("save")}
        </Button>
        <Show when={clearState() !== "hidden"}>
          <Button
            disabled={saving() || clearState() === "disabled"}
            aria-haspopup="dialog"
            data-action="clear-workspace-folder"
            onPress={() => { setClearing(current()); }}
          >
            {tw("folder.clear")}
          </Button>
        </Show>
        {/* Clear acts on what the person read in the question: the folder shown when it was asked. */}
        <Confirm
          open={clearing() !== null}
          title={tw("folder.clearTitle", { workspace: props.workspace.name })}
          text={tw("folder.clearText", { workspace: props.workspace.name, folder: clearing() ?? "" })}
          confirmLabel={tw("folder.clear")}
          data-node="clear-workspace-folder"
          onConfirm={() => { const asked = clearing(); setClearing(null); if (asked !== null && asked === current()) void send(true); }}
          onClose={() => { setClearing(null); }}
        />
        <Show when={error()}>
          {(m) => <><p class="text-xs text-bad-text" role="alert" id="folder-error" data-save-error="">{m()}</p><InvestigateError surface="settings" area="Workspace: folder" message={m()} /></>}
        </Show>
        <output class="block text-xs text-muted">{done() ?? ""}</output>
      </div>
    </form>
  );
}
