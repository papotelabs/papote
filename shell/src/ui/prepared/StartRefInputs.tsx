// The Start dialog's controls for the two inputs that name something of the workspace (wiki:
// Prepared conversations › A preset). `file`: a path field with Browse… over the workspace folder,
// a pick made relative to it and one outside refused beside the field; typing stays possible, and
// with no folder (or none read yet) the field is plain text and says why. `conversation`: a
// searchable picker of the workspace's conversations by title, most recent first, which sends the
// id; loading, none, no match and a failed read (with Retry) are each said. Enter in the picker
// chooses, never starts. The workspace's snapshot comes in as `read`, so tests give their own.

import type { PresetInput } from "@bindings/PresetInput";
import { Match, Show, Switch, createMemo, createSignal, untrack } from "solid-js";
import { pathValueOf } from "../../state/pluginSettings";
import { chosenTitle, conversationChoices, fileFaultText, fileValueOf, type FileFault, type WorkspaceRead } from "../../state/preparedRefs";
import { prf } from "../../state/preparedRefsStrings";
import { Button, IconButton, PathField, TextField, type FileBrowser } from "../lib";
import { Combobox } from "../lib/Combobox";
import { resolveIn } from "../lib/fileBrowse";
import * as S from "./startLook";
import type { StartModel } from "./startModel";

export interface RefControlProps {
  input: PresetInput;
  /** The label the control shows, "(required)" included. */
  label: string;
  model: StartModel;
  read: WorkspaceRead;
  browser: FileBrowser;
  onRetry: () => void;
  onStart: () => void;
}

const valueOf = (model: StartModel, name: string): string => {
  const v = model.values[name];
  return typeof v === "string" ? v : "";
};

/** What the server said of this input's value, when it refused it. */
const refusalOf = (model: StartModel, name: string): string | undefined => {
  const f = model.inputFault();
  return f?.name === name ? f.message : undefined;
};

/** A line under a control: quiet, or a failure with Retry. */
function ReadNote(props: { read: WorkspaceRead; loading: string; failed: (message: string) => string; onRetry: () => void }) {
  return (
    <Switch>
      <Match when={props.read.kind === "loading"}>
        <output class={S.NOTE} data-part="ref-loading">{props.loading}</output>
      </Match>
      <Match when={props.read.kind === "failed" ? props.read : null}>
        {(f) => (
          <div class={S.ERROR_ROW} data-part="ref-failed">
            <p class={S.ERROR_LINE} role="alert">{props.failed(f().message)}</p>
            <Button emphasis="low" data-action="retry-workspace" onPress={props.onRetry}>{prf.t("retry")}</Button>
          </div>
        )}
      </Match>
    </Switch>
  );
}

/** With a workspace folder: the library's path field, Browse… opening in the folder. */
function BrowsedFile(props: RefControlProps & { folder: string }) {
  const name = () => props.input.name;
  // What the field shows once committed: a pick, or a typed path checked. Typing sets the value
  // the preview uses at each key (relative when typed whole inside the folder), not the field's.
  const [committed, setCommitted] = createSignal(untrack(() => valueOf(props.model, props.input.name)));
  const commit = (path: string) => {
    const v = fileValueOf(props.folder, path);
    setCommitted(v.value);
    props.model.setValue(name(), v.value);
  };
  return (
    <PathField
      label={props.label}
      mode="file"
      browser={props.browser}
      value={committed()}
      placeholder={prf.t("file.placeholder")}
      start={props.folder}
      resolve={(text) => resolveIn(props.folder, text)}
      accept={(path) => (pathValueOf(props.folder, path) === null ? prf.t("file.outside") : null)}
      error={refusalOf(props.model, name()) ?? null}
      aria-required={props.input.required === true}
      data-input={name()}
      onInput={(text) => { props.model.setValue(name(), fileValueOf(props.folder, text).value); }}
      onChange={(pick) => { commit(pick.path); }}
    />
  );
}

/** No folder to browse (none set, or not read yet): a plain field, its path checked when left. */
function TypedFile(props: RefControlProps) {
  const name = () => props.input.name;
  const [fault, setFault] = createSignal<FileFault | null>(null);
  const check = (text: string) => { setFault(fileValueOf(null, text).fault); };
  const error = () => {
    const f = fault();
    return f === null ? refusalOf(props.model, name()) : fileFaultText(f);
  };
  const errorId = () => `start-file-${name()}-error`;
  return (
    <div class="flex min-inline-0 flex-col gap-1">
      <TextField
        label={props.label}
        value={valueOf(props.model, name())}
        placeholder={prf.t("file.placeholder")}
        spellcheck={false}
        autocomplete="off"
        class="font-mono"
        aria-required={props.input.required === true}
        aria-invalid={error() === undefined ? undefined : "true"}
        aria-describedby={error() === undefined ? undefined : errorId()}
        data-input={name()}
        onInput={(text) => { setFault(null); props.model.setValue(name(), text); }}
        onChange={(e) => { check(e.currentTarget.value); }}
        onSubmit={(text) => { check(text); props.onStart(); }}
      />
      <Show when={error()}>{(m) => <p class={S.ERROR_LINE} role="alert" id={errorId()} data-part="path-error">{m()}</p>}</Show>
    </div>
  );
}

export function FileInput(props: RefControlProps) {
  const folder = () => (props.read.kind === "ready" ? props.read.snapshot.workspace.folder : null);
  return (
    <div class="flex min-inline-0 flex-col gap-1" data-ref-input="file">
      <Show when={folder()} keyed fallback={<TypedFile {...props} />}>
        {(f) => <BrowsedFile {...props} folder={f} />}
      </Show>
      <Switch fallback={<p class={S.NOTE}>{prf.t("file.hint")}</p>}>
        <Match when={props.read.kind === "ready" && folder() === null}>
          <p class={S.NOTE} data-part="file-no-folder">{prf.t("file.noFolder")}</p>
        </Match>
        <Match when={props.read.kind !== "ready"}>
          <ReadNote read={props.read} loading={prf.t("file.loading")} failed={(message) => prf.t("file.failed", { message })} onRetry={props.onRetry} />
        </Match>
      </Switch>
    </div>
  );
}

const WHEN = new Intl.DateTimeFormat(undefined, { dateStyle: "medium", timeStyle: "short" });

export function ConversationInput(props: RefControlProps) {
  const name = () => props.input.name;
  const chosen = () => valueOf(props.model, name());
  /** What the person typed since the last choice, kept with the dialog; null: the field shows the chosen title. */
  const query = () => props.model.query(name());
  const setQuery = (q: string | null) => { props.model.setQuery(name(), q); };
  const conversations = () => (props.read.kind === "ready" ? props.read.snapshot.conversations : undefined);
  const options = createMemo(() => {
    const all = conversations();
    return all === undefined ? [] : conversationChoices(all, query() ?? "", (ms) => WHEN.format(new Date(ms)));
  });
  const none = () => {
    const all = conversations();
    return all !== undefined && Object.values(all).every((c) => c === null);
  };
  const unmatched = () => {
    const q = query();
    return q !== null && q.trim() !== "" && !none() && options().length === 0 ? q.trim() : null;
  };
  const choose = (id: string) => {
    setQuery(null);
    props.model.setValue(name(), id);
  };
  return (
    <div class="flex min-inline-0 flex-col gap-1" data-ref-input="conversation">
      {/* From the top, past the label: a hint or an error under the field never moves the clear button. */}
      <div class="flex min-inline-0 items-start gap-2">
        <Combobox
          class="flex-1"
          label={props.label}
          value={query() ?? chosenTitle(conversations(), chosen())}
          options={options()}
          placeholder={prf.t("conversation.placeholder")}
          disabled={props.read.kind !== "ready" || none()}
          hint={prf.t("conversation.hint")}
          error={refusalOf(props.model, name())}
          aria-required={props.input.required === true}
          data-input={name()}
          data-chosen={chosen()}
          // Typing searches again: the choice is dropped until another is made.
          onInput={(text) => {
            setQuery(text);
            if (chosen() !== "") props.model.setValue(name(), "");
          }}
          onPick={choose}
        />
        <Show when={props.input.required !== true && chosen() !== ""}>
          <IconButton class="mt-[1.35rem]" icon="x" label={prf.t("conversation.clear", { label: props.label })} data-action="clear-conversation" onPress={() => { choose(""); }} />
        </Show>
      </div>
      <Switch>
        <Match when={props.read.kind !== "ready"}>
          <ReadNote
            read={props.read}
            loading={prf.t("conversation.loading")}
            failed={(message) => prf.t("conversation.failed", { message })}
            onRetry={props.onRetry}
          />
        </Match>
        <Match when={none()}>
          <p class={S.NOTE} data-part="conversation-none">{prf.t("conversation.none")}</p>
        </Match>
        <Match when={unmatched()}>
          {(q) => <p class={S.NOTE} aria-live="polite" data-part="conversation-no-match">{prf.t("conversation.noMatch", { query: q() })}</p>}
        </Match>
      </Switch>
    </div>
  );
}
