// What a conversation an agent prepared is set up with, in its review before Send (ReviewPanel.tsx):
// its title (`conversation.rename`), what it runs with, as one picker each for the agent, provider,
// model, effort and approval level (`conversation.choose`, the agent chip's options:
// state/choices.ts), where it works (`conversation.setWorkPlace`) and its tags
// (`conversation.setTags`). Each change is saved at once; the conversation's patch brings the new
// value back. A failure is said where Send's are (the panel's `onError`), and the picker shows the
// value it had.

import type { ChoicePatch } from "@bindings/ChoicePatch";
import type { Conversation } from "@bindings/Conversation";
import type { WorkPlace as WirePlace } from "@bindings/WorkPlace";
import { Match, Show, Switch, createEffect, createSignal, on, onMount } from "solid-js";
import { agentsOf, choices, chooseFor, loadChoices, loadWorkspaceAgents } from "../../state/choices";
import { knownConversation, messageOf, renameConversation, setConversationTags, setWorkPlace, useWorkspace } from "../../state/client";
import { cvt, type ConversationStringKey } from "../../state/conversationStrings";
import { keptRead, keptStore } from "../../state/kept";
import { levelChoices, levelLine, loadLevels } from "../../state/levels";
import { EFFORTS, agentsHere, effortLabel, effortNotSetLabel, modelDefaultEffort, modelOffered, providerOf, takesEffort } from "../../state/pame";
import { usePlugins } from "../../state/plugins";
import { TAGS_MAX, TAG_MAX_LENGTH, normalTags, placesOffered, wirePlace } from "../../state/review";
import { sharedFolderNote, workPlace } from "../../state/sharedFolder";
import { fillsWorkingFolder } from "../../state/startChoice";
import { Button, Code, Select, TextField, type Choice } from "../lib";
import { TagInput } from "../lib/TagInput";
import { FORM_ERROR } from "../look";
import * as L from "./look";
import { WorkingFolderChip } from "./WorkingFolderChip";

/** The longest title `conversation.rename` takes. */
const TITLE_MAX = 60;

/** The title being typed in a prepared conversation's review, per conversation; null: none typed. */
const titleDrafts = keptStore<string | null>("dock.review.title", null, (v) => (v === null ? null : keptRead.text(TITLE_MAX * 4)(v)), { scope: "conversation", draft: true });

const PLACE_WORDS: Record<WirePlace, ConversationStringKey> = {
  workspace: "review.place.workspace",
  own: "review.place.own",
  shared: "review.place.shared",
};
const PLACES: readonly WirePlace[] = ["workspace", "own", "shared"];

/** `options`, with the current value first when they do not list it, so the select never shows a blank. */
function withCurrent(options: Choice[], value: string, label = value): Choice[] {
  return options.some((o) => o.value === value) ? options : [{ value, label }, ...options];
}

/** A labelled select saved at once: on a refusal it shows the value it had again. */
function Pick(props: { label: string; name: string; value: string; options: Choice[]; disabled: boolean; describedBy?: string; onPick: (value: string) => Promise<boolean> }) {
  let select: HTMLSelectElement | undefined;
  return (
    <Select
      ref={(el: HTMLSelectElement) => { select = el; }}
      label={props.label}
      value={props.value}
      options={props.options}
      disabled={props.disabled}
      aria-describedby={props.describedBy}
      data-review-pick={props.name}
      onChange={(value) => {
        if (value === props.value) return;
        void props.onPick(value).then((ok) => { if (!ok && select) select.value = props.value; });
      }}
    />
  );
}

export function ReviewSetup(props: {
  conversation: Conversation;
  /** The conversation that prepared it: Works in offers its folder when it has one. */
  preparer: string;
  /** The workspace folder's path, when it is known. */
  workspaceFolder: string | null;
  /** Send runs or ran: nothing changes any more. */
  locked: boolean;
  /** A change failed (its words), or a new one started (null). */
  onError: (message: string | null) => void;
}) {
  const id = () => props.conversation.id;
  const where = () => props.conversation.workspace;
  const outside = () => where() === null;
  const [busy, setBusy] = createSignal(0);
  // The approval level's name, when it is one of the conversation's workspace's own levels.
  createEffect(on(where, (ws) => { void loadLevels(ws); }));
  onMount(() => {
    const w = where();
    if (w !== null) loadWorkspaceAgents(w);
  });

  /** Runs one change; a failure goes to the panel. Answers whether it went through. */
  const run = async (change: () => Promise<unknown>): Promise<boolean> => {
    setBusy((n) => n + 1);
    props.onError(null);
    try {
      await change();
      return true;
    } catch (err) {
      props.onError(messageOf(err));
      return false;
    } finally {
      setBusy((n) => n - 1);
    }
  };
  const choose = (patch: ChoicePatch) => {
    const conversation = id();
    return run(() => chooseFor(conversation, patch));
  };

  // The title as typed, saved when the field commits it (Enter, or leaving it after an edit); kept
  // under the conversation meanwhile (a reload finds it).
  const title = () => titleDrafts.get(id()) ?? props.conversation.title;
  const saveTitle = () => {
    const conversation = id();
    const typed = titleDrafts.get(conversation);
    if (typed === null) return;
    const text = typed.trim();
    // A blank title is none the server takes: the field shows the one it has again.
    if (text === "" || text === props.conversation.title) {
      titleDrafts.forget(conversation);
      return;
    }
    void run(() => renameConversation(conversation, text)).then((ok) => {
      // Typed on meanwhile: that newer text stays.
      if (ok && titleDrafts.get(conversation) === typed) titleDrafts.forget(conversation);
    });
  };

  const agentOptions = (): Choice[] =>
    withCurrent(agentsHere(agentsOf(where()) ?? [], outside()).map((a) => ({ value: a.name, label: a.label })), props.conversation.agent);
  const providerOptions = (): Choice[] =>
    withCurrent((choices.options?.providers ?? []).map((p) => ({ value: p.id, label: p.label })), props.conversation.provider);
  const modelOptions = (): Choice[] => {
    const c = props.conversation;
    const listed = (providerOf(choices.options, c.provider)?.models ?? []).map((m) => ({ value: m.id, label: m.label }));
    return modelOffered(choices.options, c) ? listed : [{ value: c.model, label: cvt("review.modelGone", { model: c.model }), disabled: true }, ...listed];
  };
  const noEffort = () => !takesEffort(choices.options, props.conversation);
  // A function, not a ternary in the prop: a change reads `value` outside any owner, where the
  // compiled ternary's memo would never be disposed.
  const effort = () => (noEffort() ? "" : (props.conversation.effort ?? ""));
  // "Not set (High)": the level the model then runs at, never "default".
  const effortOptions = (): Choice[] => {
    const c = props.conversation;
    const unset = effortNotSetLabel(modelDefaultEffort(choices.options, c.provider, c.model));
    return [{ value: "", label: unset }, ...EFFORTS.map((e) => ({ value: e, label: effortLabel(e) }))];
  };
  const approvalOptions = (): Choice[] =>
    withCurrent(levelChoices().map((l) => ({ value: l.id, label: l.name, detail: l.description })), props.conversation.approvalMode);

  // Where it works: its own folder only where a plugin makes one, the preparer's only when it has one.
  const plugins = usePlugins(where);
  const workspace = useWorkspace(where);
  const preparerFolder = () => (workspace().data?.conversations[props.preparer] ?? knownConversation(props.preparer))?.workingFolder;
  const place = () => workPlace(props.conversation);
  const placeOptions = (): Choice[] =>
    placesOffered(wirePlace(place()), { own: fillsWorkingFolder(plugins().data), shared: preparerFolder() !== undefined })
      .map((p) => ({ value: p, label: cvt(PLACE_WORDS[p]) }));
  const folder = () => {
    const p = place();
    return p.kind === "shared" || p.kind === "own" ? p.folder : undefined;
  };

  // The tags as last changed, shown until the server's answer: its patch has the kept ones by then.
  const [pendingTags, setPendingTags] = createSignal<{ conversation: string; tags: string[] } | null>(null);
  const tags = () => {
    const p = pendingTags();
    return p !== null && p.conversation === id() ? p.tags : props.conversation.tags;
  };
  const changeTags = (next: string[]) => {
    const mine = { conversation: id(), tags: normalTags(next) };
    setPendingTags(mine);
    void run(async () => { await setConversationTags(mine.conversation, mine.tags); }).finally(() => {
      setPendingTags((now) => (now === mine ? null : now));
    });
  };

  const lineId = () => `review-approval-${id()}`;
  return (
    <div class={L.REVIEW_SETUP} aria-busy={busy() > 0} data-review-setup="">
      <TextField
        label={cvt("review.titleField")}
        class={L.REVIEW_TITLE_FIELD}
        value={title()}
        maxLength={TITLE_MAX}
        disabled={props.locked}
        data-review-field="title"
        onInput={(text) => { titleDrafts.set(id(), text); }}
        onChange={saveTitle}
      />
      <div class={L.REVIEW_ROW} role="group" aria-label={cvt("review.runsWith")} data-review-fact="runs-with">
        <Show
          when={choices.options}
          fallback={
            <Show when={choices.status === "error"} fallback={<output class={L.HINT}>{cvt("review.choicesLoading")}</output>}>
              <p class={FORM_ERROR} role="alert">{cvt("review.choicesFailed", { message: choices.error ?? "" })}</p>
              <Button onPress={() => { loadChoices(); }}>{cvt("review.retry")}</Button>
            </Show>
          }
        >
          <Pick label={cvt("review.agent")} name="agent" value={props.conversation.agent} options={agentOptions()} disabled={props.locked || outside()} onPick={(agent) => choose({ agent })} />
          <Pick label={cvt("review.provider")} name="provider" value={props.conversation.provider} options={providerOptions()} disabled={props.locked} onPick={(provider) => choose({ provider })} />
          <Pick label={cvt("review.model")} name="model" value={props.conversation.model} options={modelOptions()} disabled={props.locked} onPick={(model) => choose({ model })} />
          <Pick
            label={cvt("review.effort")}
            name="effort"
            value={effort()}
            options={effortOptions()}
            disabled={props.locked || noEffort()}
            onPick={(v) => choose({ effort: EFFORTS.find((e) => e === v) ?? null })}
          />
        </Show>
        <Pick
          label={cvt("review.approval")}
          name="approval"
          value={props.conversation.approvalMode}
          options={approvalOptions()}
          disabled={props.locked}
          describedBy={lineId()}
          onPick={(approvalMode) => choose({ approvalMode })}
        />
      </div>
      <p class={L.REVIEW_NOTE} id={lineId()} data-review-fact="approval" data-approval={props.conversation.approvalMode}>
        {levelLine(props.conversation.approvalMode)}
        <Show when={choices.options !== null && noEffort()}> {cvt("review.noEffort")}</Show>
      </p>
      <div class={L.REVIEW_ROW} data-review-fact="works-in" data-work-place={place().kind}>
        <Pick
          label={cvt("review.worksIn")}
          name="place"
          value={wirePlace(place())}
          options={placeOptions()}
          disabled={props.locked}
          onPick={(v) => {
            const p = PLACES.find((x) => x === v);
            const conversation = id();
            return p === undefined ? Promise.resolve(false) : run(() => setWorkPlace(conversation, p));
          }}
        />
        <span class={L.REVIEW_PLACE} data-review-place="">
          <Switch>
            <Match when={folder()}>
              {(f) => (
                <>
                  <WorkingFolderChip folder={f()} panelId={`review-wf-${id()}`} workspace={where()} note={sharedFolderNote(props.conversation)} />
                  <Code>{f().path}</Code>
                  <span class={L.HINT}>{cvt(place().kind === "shared" ? "review.folder.shared" : "review.folder.own")}</span>
                </>
              )}
            </Match>
            <Match when={place().kind === "own-pending"}><span class={L.HINT}>{cvt("review.folder.ownPending")}</span></Match>
            <Match when={props.workspaceFolder}>{(path) => <Code>{path()}</Code>}</Match>
          </Switch>
        </span>
      </div>
      <TagInput
        label={cvt("review.tags")}
        class={L.REVIEW_TITLE_FIELD}
        value={tags()}
        placeholder={cvt("review.tagPlaceholder")}
        removeLabel={cvt("review.tagRemove")}
        maxTags={TAGS_MAX}
        maxLength={TAG_MAX_LENGTH}
        disabled={props.locked}
        data-review-field="tags"
        onChange={changeTags}
      />
    </div>
  );
}
