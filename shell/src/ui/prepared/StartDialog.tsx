// The Start dialog (wiki: Prepared conversations › Screens › 2 and 2b), mounted once in the frame
// and opened by `openStartDialog` (state/preparedDialog.ts): a preset with inputs or env values asks
// for them, shows the message the core renders, and Start sends exactly it in a new conversation,
// which opens in the panel. Test start (`draft`) is the same dialog with real values and no start.
// Two columns when the dialog is wide enough, one below; the footer stays in sight. Ctrl+Enter
// starts from anywhere in it. No approval level is shown or set here.

import { For, Show, createEffect, on, untrack } from "solid-js";
import { connection, topics, useWorkspace } from "../../state/client";
import { shellBrowser } from "../../state/fs";
import { closeStartDialog, requestPresetEdit, startDialog, type OpenStartDialog } from "../../state/preparedDialog";
import { setupSummary } from "../../state/preparedMenu";
import { openPrepared, sayStartedLate } from "../../state/preparedStart";
import { framedWorkspace, navigate, settingsHref } from "../../state/router";
import { Badge, Button, Dialog } from "../lib";
import * as S from "./startLook";
import { createStartModel, setupReplacedLines, setupUsed, type StartDeps } from "./startModel";
import { StartInputs, type RefDeps } from "./StartInputs";
import { StartPreview } from "./StartPreview";
import { sdt } from "./startStrings";

const deps: StartDeps = {
  render: (params) => connection.request("prepared.render", params),
  start: (params) => connection.request("prepared.start", params),
  opened: openPrepared,
  lost: sayStartedLate,
};

/** The `file` and `conversation` inputs' workspace: its topic, shared with the frame's; Browse… lists the machine from the folder. */
const REFS: RefDeps = {
  workspace: useWorkspace,
  retry: (slug) => { topics.refresh((topic) => topic === `workspace/${slug}`); },
  browser: shellBrowser,
};

export function StartDialogHost() {
  // The page moved to another workspace's panel: a dialog of the last one closes, its answers
  // dropped with it. Home (no workspace framed) and Settings framed on the dialog's keep it.
  createEffect(on(framedWorkspace, (framed) => {
    const open = untrack(startDialog);
    if (open !== null && framed !== null && framed !== open.request.workspace) closeStartDialog(open.key);
  }, { defer: true }));
  return <Show when={startDialog()} keyed>{(open) => <StartDialog open={open} deps={deps} />}</Show>;
}

export function StartDialog(props: { open: OpenStartDialog; deps: StartDeps; refs?: RefDeps }) {
  // One opening per mount (the host is keyed): its request and effects do not change while it lives.
  /* eslint-disable solid/reactivity -- read once, as the dialog's own state */
  const request = props.open.request;
  const key = props.open.key;
  const drop = () => { closeStartDialog(key); };
  const model = createStartModel(request, props.deps, drop);
  /* eslint-enable solid/reactivity */
  // While a start runs the dialog stays: closing it would hide whether the message went.
  const close = () => { if (!model.starting()) drop(); };
  const test = request.draft !== undefined;
  const title = request.draft?.title ?? request.preset.title;
  const named = request.draft?.choice ?? request.preset.choice;
  // The server leaves out what the workspace lacks: the badge and the warning say what it uses.
  const choice = setupUsed(named, request.preset.missing);
  const replaced = setupReplacedLines(named, request.preset.missing);
  const setup = () => setupSummary(choice) || sdt.t("setup.default");
  const edit = () => {
    requestPresetEdit(request.workspace, request.preset.id);
    close();
    navigate(settingsHref("workspace/prepared-conversations", request.workspace));
  };
  const keys = (e: KeyboardEvent) => {
    if (e.defaultPrevented || e.key !== "Enter" || e.isComposing || !(e.ctrlKey || e.metaKey)) return;
    e.preventDefault();
    model.start();
  };
  return (
    <Dialog
      open
      size="large"
      title={test ? sdt.t("title.test", { title }) : title}
      data-dialog="prepared-start"
      data-preset={request.preset.id}
      data-test-start={test ? "" : undefined}
      onClose={close}
    >
      <div class={S.BODY} onKeyDown={keys}>
        <div class={S.HEAD_ROW}>
          <Show when={test} fallback={<span />}>
            <p class={S.NOTE}>{sdt.t("test.note")}</p>
          </Show>
          <span data-part="start-setup">
            <span class="sr-only">{sdt.t("setup.prefix")} </span>
            <Badge>{setup()}</Badge>
          </span>
        </div>
        <Show when={replaced.length > 0}>
          <ul class={S.NOTE_LIST} data-part="start-replaced">
            <For each={replaced}>{(line) => <li>{line}</li>}</For>
          </ul>
        </Show>
        <div class={S.COLUMNS}>
          <StartInputs model={model} refs={props.refs ?? REFS} onStart={model.start} />
          <StartPreview model={model} choice={choice} test={test} />
        </div>
        <div class={S.FOOT}>
          <Show when={!test && request.preset.id !== ""}>
            <Button emphasis="low" data-action="edit-prepared" disabled={model.starting()} onPress={edit}>{sdt.t("edit")}</Button>
          </Show>
          <div class={S.FOOT_END}>
            <Button data-action="cancel-start" disabled={model.starting()} onPress={close}>{test ? sdt.t("close") : sdt.t("cancel")}</Button>
            <Show when={!test}>
              <Button tone="primary" disabled={!model.canStart()} aria-busy={model.starting()} data-action="start-prepared" onPress={() => { model.start(); }}>
                {model.starting() ? sdt.t("starting") : sdt.t("start")} <span aria-hidden="true">↵</span>
              </Button>
            </Show>
          </div>
        </div>
      </div>
    </Dialog>
  );
}
