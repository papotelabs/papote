// The New workspace dialog (Home, and the top bar's workspace switcher): a Name (required), an
// optional Folder, an existing folder on this computer as a full path, typed or chosen with Browse…
// (Papote's own folder browser, as Settings › This workspace › Folder has: wiki, File selector),
// which opens at the folder last chosen, else the home folder: pressed before the settings that say
// where that is are read, it waits for them in its loading state. Then "Start with": Dashboard,
// Files, Git and Terminal, ticked (StarterPicker.tsx). A name left empty is the dialog's own check: said under
// the Name field, which takes the focus, without Investigate. `workspace.create` derives the slug.
// Its refusal of one field (`data.field`, name or folder) is the person's input too: said under
// that field on the first step (the folder's through PathField's `error`), which is marked invalid
// and takes the focus, without Investigate. A refusal that names no field is said as it is at the
// bottom, with Investigate. With no starter ticked, Create creates it and it opens; with any,
// Continue shows what they ask for (StarterAsks.tsx), and Create and add creates it and adds them
// (state/newWorkspaceFlow.ts); what was not added is said, with Retry (StarterResult.tsx).
// `plugin.details` is read only while the dialog is open (it is mounted on Home and in the top bar).

import { Show, createEffect, createUniqueId, on } from "solid-js";
import { InvestigateError } from "../InvestigateButton";
import { connection, createWorkspace, messageOf } from "../../state/client";
import { pickerStarts, pickerStartsPending, rememberPickedFolder, shellBrowser } from "../../state/fs";
import { startGeneral } from "../../state/generalSettings";
import { ALL_TICKED, createNewWorkspaceFlow } from "../../state/newWorkspaceFlow";
import { keepNewWorkspaceDraft, newWorkspaceDraft, type NewWorkspaceOpener } from "../../state/newWorkspaceFlowDraft";
import { readPluginDetails } from "../../state/pluginDetails";
import { addPlugin, planAdd } from "../../state/plugins";
import { navigate, workspaceHref } from "../../state/router";
import { stt } from "../../state/starterStrings";
import { cleanName } from "../../state/workspaceMenu";
import { wt } from "../../state/workspaceStrings";
import { Button, Dialog, DialogFooter, PathField, TextField } from "../lib";
import { FieldNote } from "../lib/FieldNote";
import { SCROLL_FOCUS } from "../lib/scrollFocus";
import { FORM_ERROR, LOADING_LINE } from "../look";
import { PLUG_BODY, PLUG_DIALOG } from "../settings/marketLook";
import { DIALOG_ACTIONS, DIALOG_NOTE } from "./look";
import { StarterAsks } from "./StarterAsks";
import { StarterPicker } from "./StarterPicker";
import { StarterResult } from "./StarterResult";

/** A step's heading, which takes the focus as the step shows. */
const STEP_HEADING = "m-0 text-md outline-none";

/** `opener`: where it opens from, which its draft is kept for (newWorkspaceFlowDraft.ts); none keeps no draft. */
export function NewWorkspaceDialog(props: { open: boolean; opener?: NewWorkspaceOpener; onClose: () => void }) {
  const browser = shellBrowser();
  const id = createUniqueId();
  const nameErrorId = `ws-new-name-error-${id}`;
  const folderHintId = `ws-new-folder-hint-${id}`;
  let nameField: HTMLInputElement | undefined;
  let folderField: HTMLInputElement | undefined;
  let asksHeading: HTMLElement | undefined;
  let resultHeading: HTMLElement | undefined;
  const flow = createNewWorkspaceFlow(
    { readDetails: readPluginDetails, create: createWorkspace, explain: messageOf, planAdd, addPlugin, connected: () => connection.status().kind === "ready" },
    {
      focusField: (field) => { (field === "name" ? nameField : folderField)?.focus(); },
      focusStep: (step) => { (step === "asks" ? asksHeading : resultHeading)?.focus(); },
      finish: (slug) => {
        props.onClose();
        navigate(workspaceHref(slug));
      },
    },
  );
  // Each opening starts empty, or as its draft was left, and reads the starters again; the settings say where the home folder is, for Browse….
  createEffect(on(() => props.open, (open) => {
    if (!open) return;
    startGeneral();
    flow.open(props.opener === undefined ? null : newWorkspaceDraft(props.opener));
  }));
  // The form is a draft while nothing was sent; from Create on it is not, so a reload never replays it.
  createEffect(() => {
    if (!props.open || props.opener === undefined) return;
    const sent = flow.created() !== null || flow.phase() === "creating" || flow.phase() === "adding";
    const form = sent ? null : { name: flow.name(), folder: flow.folder(), ticks: flow.choice() };
    keepNewWorkspaceDraft(props.opener, form, ALL_TICKED);
  });
  const shownName = () => cleanName(flow.name()) ?? flow.name();
  const errorLine = () => (
    <Show when={flow.error()}>{(m) => <><p class={FORM_ERROR} role="alert" data-form-error="">{m()}</p><InvestigateError surface="workspace" area="New workspace dialog" message={m()} /></>}</Show>
  );
  const addingLine = () => (
    <Show when={flow.adding()}>{(plugin) => <output class={LOADING_LINE} data-part="adding">{stt("asks.adding", { plugin: plugin() })}</output>}</Show>
  );
  const mainLabel = () => {
    if (flow.phase() === "checking") return stt("checking");
    if (flow.phase() === "creating") return wt("new.creating");
    return flow.action() === "continue" ? stt("continue") : wt("new.create");
  };
  return (
    <Dialog
      open={props.open}
      title={wt("new.title")}
      size={flow.step() === "form" ? "regular" : "wide"}
      class={flow.step() === "form" ? undefined : PLUG_DIALOG}
      data-dialog="new-workspace"
      data-step={flow.step()}
      onClose={() => { flow.requestClose(props.onClose); }}
    >
      {/* Kept while the next steps show, so Back finds everything as it was left. */}
      <form class={flow.step() === "form" ? "flex flex-col gap-3" : "hidden"} novalidate onSubmit={(e) => { e.preventDefault(); void flow.submitForm(); }}>
        <div class="flex flex-col gap-1">
          <TextField
            label={wt("new.name")}
            value={flow.name()}
            name="name"
            placeholder={wt("new.namePlaceholder")}
            autofocus
            required
            autocomplete="off"
            aria-invalid={flow.nameError() !== null ? "true" : undefined}
            aria-describedby={flow.nameError() !== null ? nameErrorId : undefined}
            data-field="workspace-name"
            ref={(el: HTMLInputElement) => { nameField = el; }}
            onInput={(value) => { flow.setName(value); }}
          />
          <FieldNote id={nameErrorId} error={flow.nameError() ?? undefined} />
        </div>
        <PathField
          label={wt("new.folder")}
          // The placeholder is a hint, in the words' font: in the path's own it reads as a value.
          class="[&_.ui-text-field::placeholder]:font-sans"
          mode="folder"
          browser={browser}
          start={pickerStarts()}
          startPending={pickerStartsPending()}
          verify={false}
          name="folder"
          data-field="workspace-folder"
          placeholder={wt("new.folderPlaceholder")}
          aria-describedby={folderHintId}
          error={flow.folderError()}
          ref={(el: HTMLInputElement) => { folderField = el; }}
          value={flow.folder()}
          onInput={(text) => { flow.setFolder(text); }}
          onChange={(pick) => {
            if (pick.kind === null) return;
            flow.setFolder(pick.path);
            rememberPickedFolder(pick.path);
          }}
        />
        <p class={DIALOG_NOTE} id={folderHintId}>{wt("new.folderHint")}</p>
        <StarterPicker rows={flow.rows()} onTick={flow.tick} disabled={flow.sending()} />
        <Show when={flow.step() === "form"}>{errorLine()}</Show>
        <div class={DIALOG_ACTIONS}>
          <Button size="large" disabled={flow.busy() && flow.phase() !== "checking"} data-action="cancel-new-workspace" onPress={() => { flow.requestClose(props.onClose); }}>{wt("cancel")}</Button>
          <Button size="large" type="submit" tone="primary" disabled={flow.busy()} data-action="create-workspace" data-next={flow.action()}>
            {mainLabel()}
          </Button>
        </div>
      </form>

      <Show when={flow.step() === "asks"}>
        <form class="flex min-block-0 flex-1 flex-col gap-3" novalidate onSubmit={(e) => { e.preventDefault(); void flow.createAndAdd(); }}>
          {/* Only this scrolls: the title above and the buttons under stay put. */}
          <div class={PLUG_BODY} data-part="asks-body" role="region" aria-label={stt("asks.heading")} {...SCROLL_FOCUS}>
            <h3 class={STEP_HEADING} tabindex="-1" ref={(el) => { asksHeading = el; }}>{stt("asks.heading")}</h3>
            <p class="m-0 text-sm">{stt("asks.body", { workspace: shownName() })}</p>
            <StarterAsks asked={flow.chosen()} declined={flow.declined()} onToggle={flow.toggleItem} disabled={flow.sending()} />
          </div>
          {errorLine()}
          {addingLine()}
          <DialogFooter>
            <Button size="large" emphasis="low" disabled={flow.busy()} data-action="starters-back" onPress={flow.back}>{stt("asks.back")}</Button>
            <Button size="large" type="submit" tone="primary" disabled={flow.busy()} data-action="create-and-add">
              {flow.phase() === "creating" ? wt("new.creating") : stt("asks.create")}
            </Button>
          </DialogFooter>
        </form>
      </Show>

      <Show when={flow.step() === "result" ? flow.created() : null}>
        {(ws) => (
          <>
            <div class={PLUG_BODY} data-part="result-body" role="region" aria-label={stt("result.created", { name: ws().name })} {...SCROLL_FOCUS}>
              <StarterResult
                workspaceName={ws().name}
                failures={flow.failures()}
                declined={flow.declined()}
                onToggle={flow.toggleItem}
                disabled={flow.sending()}
                headingRef={(el) => { resultHeading = el; }}
              />
            </div>
            {addingLine()}
            <DialogFooter>
              <Button size="large" emphasis="low" disabled={flow.busy()} data-action="open-new-workspace" onPress={() => { flow.requestClose(props.onClose); }}>{stt("result.open")}</Button>
              <Button size="large" tone="primary" disabled={flow.busy()} data-action="retry-starters" onPress={() => void flow.retry()}>
                {flow.phase() === "adding" ? stt("result.retrying") : stt("result.retry")}
              </Button>
            </DialogFooter>
          </>
        )}
      </Show>
    </Dialog>
  );
}
