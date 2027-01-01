// The Start dialog's state (wiki: Prepared conversations › Sending, Screens › 2 and 2b): the inputs'
// values, the one-off env values (never stored: they live as long as the dialog), the preview the
// core renders (debounced; a late answer never replaces a newer one), and the start, which sends
// exactly the preview shown: `expect` and `at` of that render, `changed` rendered again and said.
// Test start (`draft`) renders the same way and never starts. The effects come in as `StartDeps`.

import type { ChoicePatch } from "@bindings/ChoicePatch";
import type { MissingSetup } from "@bindings/MissingSetup";
import type { PresetInput } from "@bindings/PresetInput";
import { batch, createEffect, createMemo, createSignal, on, onCleanup, untrack, type Accessor } from "solid-js";
import { createStore } from "solid-js/store";
import type { PreparedRenderResult, PreparedRunParams, PreparedStartResult } from "../../api/preparedWire";
import { RpcFailure, codes } from "../../api/rpc";
import { messageOf } from "../../state/client";
import type { StartDialogDraft, StartDialogRequest } from "../../state/preparedDialog";
import { inputFaultOf, type InputFault } from "../../state/preparedRefs";
import { prt } from "../../state/preparedStrings";

/** How long typing rests before the preview is asked again. */
export const RENDER_DEBOUNCE_MS = 250;

export interface StartDeps {
  render: (params: PreparedRunParams) => Promise<PreparedRenderResult>;
  start: (params: PreparedRunParams) => Promise<PreparedStartResult>;
  /** Opens the started conversation in the window's panel. */
  opened: (conversation: string, workspace: string) => void;
  /** A start answered after its dialog was dropped: says so, with a way to open the conversation. */
  lost: (conversation: string, workspace: string) => void;
}

/** A control's value: text (a list as its lines) or a switch. */
export type InputValue = string | boolean;

/** A render the dialog shows, with the values it was rendered for. */
export interface Shown {
  key: string;
  result: PreparedRenderResult;
}

/** The inputs the dialog asks for: the draft's (Test start), else the preset's. */
export function inputsOf(request: StartDialogRequest): PresetInput[] {
  return request.draft?.inputs ?? request.preset.inputs;
}

/** A control's first value: the input's default, as its control holds it. */
export function initialValue(input: PresetInput): InputValue {
  const d = input.default;
  if (input.type === "bool") return d === true;
  if (Array.isArray(d)) return d.join("\n");
  return typeof d === "string" ? d : "";
}

/** A control's value as `prepared.render` takes it: a list's lines, blank ones dropped. */
export function wireValue(input: PresetInput, value: InputValue | undefined): string | boolean | string[] {
  if (input.type === "bool") return value === true;
  const text = typeof value === "string" ? value : "";
  if (input.type === "list") return text.split(/\r?\n/).filter((line) => line.trim() !== "");
  return text;
}

/** Whether a required input still lacks a value (a yes/no never does). */
export function isEmpty(input: PresetInput, value: InputValue | undefined): boolean {
  const wire = wireValue(input, value);
  if (typeof wire === "boolean") return false;
  return Array.isArray(wire) ? wire.length === 0 : wire.trim() === "";
}

/** The one-off env values typed, the blank ones left out. */
function typedEnv(env: Readonly<Record<string, string>>): Record<string, string> {
  const out: Record<string, string> = {};
  for (const [name, value] of Object.entries(env)) if (value !== "") out[name] = value;
  return out;
}

/** The params of a render or a start at the values given, without `at` and `expect`. */
export function paramsOf(request: StartDialogRequest, values: Readonly<Record<string, InputValue>>, env: Readonly<Record<string, string>>): PreparedRunParams {
  const inputs: Record<string, unknown> = {};
  for (const input of inputsOf(request)) inputs[input.name] = wireValue(input, values[input.name]);
  const once = typedEnv(env);
  const preset = request.preset.id;
  return {
    workspace: request.workspace,
    place: request.place,
    facts: { ...request.facts },
    ...(preset === "" ? {} : { preset }),
    ...(request.draft === undefined ? {} : { draft: request.draft }),
    inputs,
    ...(request.selection === undefined ? {} : { selection: request.selection }),
    ...(request.file === undefined ? {} : { file: request.file }),
    ...(Object.keys(once).length === 0 ? {} : { env: once }),
  };
}

/** What tells two renders' values apart: the inputs and the one-off env values. */
function keyOf(params: PreparedRunParams): string {
  return JSON.stringify([params.inputs ?? {}, params.env ?? {}]);
}

export interface StartModel {
  /** The workspace the dialog starts in: its folder and conversations feed the `file` and `conversation` inputs. */
  workspace: string;
  inputs: PresetInput[];
  values: Readonly<Record<string, InputValue>>;
  setValue: (name: string, value: InputValue) => void;
  /** What was typed in a picker's search since its last choice; null: it shows the choice. */
  query: (name: string) => string | null;
  setQuery: (name: string, query: string | null) => void;
  env: Readonly<Record<string, string>>;
  setEnv: (name: string, value: string) => void;
  /** The env names asked a one-off value: each stays for the dialog's life once a render lacked it. */
  missingEnv: Accessor<string[]>;
  shown: Accessor<Shown | null>;
  /** A render is asked or waits for typing to rest. */
  rendering: Accessor<boolean>;
  /** The labels of the required inputs still empty. */
  emptyRequired: Accessor<string[]>;
  /** A request that failed (offline, refused): said on the error line. */
  error: Accessor<string | null>;
  /** The error line is a failed render request: it offers Retry. */
  renderFailed: Accessor<boolean>;
  /** The input a refused value names (`-32602`, `input "<name>": …`): its field says why, until a render of newer values answers. */
  inputFault: Accessor<InputFault | null>;
  /** Asks the preview again now. */
  retry: () => void;
  /** The start answered `changed`: the preview was rendered again. */
  changed: Accessor<boolean>;
  /** The connection was lost or timed out during the start: the message may have been sent; Start stays off. */
  unknown: Accessor<boolean>;
  starting: Accessor<boolean>;
  canStart: Accessor<boolean>;
  start: () => void;
}

/** What was typed in a dialog before (state/preparedDialog.ts), and where to keep what is typed now. */
export interface KeptStart {
  draft: StartDialogDraft | null;
  keep: (draft: StartDialogDraft) => void;
}

/** A kept value, when it still fits the input: a switch's boolean, a text's string, a choice still offered; else undefined. */
export function keptValue(input: PresetInput, value: InputValue | undefined): InputValue | undefined {
  if (value === undefined) return undefined;
  if (input.type === "bool") return typeof value === "boolean" ? value : undefined;
  if (typeof value !== "string") return undefined;
  if (input.type === "choice" && value !== "" && !(input.choices ?? []).includes(value)) return undefined;
  return value;
}

/** The label of an input, as its control shows it. */
export function labelOf(input: PresetInput): string {
  return input.label !== undefined && input.label.trim() !== "" ? input.label : input.name;
}

/** The setup the start gets: `choice` without the fields the workspace lacks (the server uses its default for them). */
export function setupUsed(choice: ChoicePatch | undefined, missing: readonly MissingSetup[]): ChoicePatch | undefined {
  if (choice === undefined) return undefined;
  const lacking = (field: MissingSetup["field"]) => missing.some((m) => m.field === field && choice[field] === m.value);
  const out: ChoicePatch = { ...choice };
  if (lacking("agent")) delete out.agent;
  if (lacking("provider")) delete out.provider;
  if (lacking("model")) delete out.model;
  return out;
}

/** What of `choice` the workspace's default replaces, in the words of the unsent path's note. */
export function setupReplacedLines(choice: ChoicePatch | undefined, missing: readonly MissingSetup[]): string[] {
  return missing.filter((m) => choice?.[m.field] === m.value).map((m) => prt(`use.${m.field}`, { wanted: m.value }));
}

/** A start that failed with no answer: the server may have sent the message all the same. */
function outcomeUnknown(e: unknown): boolean {
  return e instanceof RpcFailure && (e.code === codes.disconnected || e.code === codes.timeout);
}

/** A value the server refused (`-32602`: a path outside the folder, a conversation not here): changing it is the fix, not Retry. */
function valueRefused(e: unknown): boolean {
  return e instanceof RpcFailure && e.code === codes.invalidParams;
}

/**
 * Call in the dialog's component: everything is dropped with it, but a start still running, whose
 * conversation `deps.lost` then names. `done` closes the dialog after a start.
 */
export function createStartModel(request: StartDialogRequest, deps: StartDeps, done: () => void, kept?: KeptStart): StartModel {
  const inputs = inputsOf(request);
  const before = kept?.draft ?? null;
  const [values, setValues] = createStore<Record<string, InputValue>>(Object.fromEntries(inputs.map((i) => [i.name, keptValue(i, before?.values[i.name]) ?? initialValue(i)])));
  const [queries, setQueries] = createStore<Record<string, string | undefined>>(Object.fromEntries(
    Object.entries(before?.queries ?? {}).filter(([name]) => inputs.some((i) => i.name === name && i.type === "conversation")),
  ));
  /** What was typed, for a reload to find; env values are never in it. */
  const keep = () => {
    const typed: Record<string, string> = {};
    for (const [name, q] of Object.entries(queries)) if (q !== undefined) typed[name] = q;
    kept?.keep({ values: { ...values }, queries: typed });
  };
  // The one-off env values live as long as the dialog: never kept.
  const [env, setEnvs] = createStore<Record<string, string>>({});
  const [shown, setShown] = createSignal<Shown | null>(null);
  const [waiting, setWaiting] = createSignal(true);
  const [error, setError] = createSignal<string | null>(null);
  /** What the error line says failed: a render (Retry), a value the server refused (fixed by changing it), a start. */
  const [errorFrom, setErrorFrom] = createSignal<"render" | "value" | "start" | null>(null);
  const [inputFault, setInputFault] = createSignal<InputFault | null>(null);
  const [changed, setChanged] = createSignal(false);
  const [unknown, setUnknown] = createSignal(false);
  const [starting, setStarting] = createSignal(false);
  /** The instant of `papote.date` and `papote.time`: the first render's, kept so the preview does not move. */
  let at: string | undefined;
  let asked = 0;
  let timer: ReturnType<typeof setTimeout> | undefined;
  let alive = true;
  onCleanup(() => {
    alive = false;
    clearTimeout(timer);
  });

  /**
   * Says a failure: a refused value (`-32602`) names its input, and a render's offers no Retry. A
   * start's stays until the next start, as a render of the same values may well pass.
   */
  const failed = (e: unknown, from: "render" | "start") => {
    const message = messageOf(e);
    const refused = valueRefused(e);
    setError(message);
    setErrorFrom(from === "start" ? "start" : refused ? "value" : "render");
    setInputFault(refused ? inputFaultOf(message) : null);
  };
  const params = createMemo(() => paramsOf(request, values, env), undefined, { equals: (a, b) => keyOf(a) === keyOf(b) });
  const ask = (p: PreparedRunParams) => {
    const mine = ++asked;
    setWaiting(true);
    deps.render(at === undefined ? p : { ...p, at }).then(
      (result) => {
        if (!alive || mine !== asked) return;
        if (result.status === "rendered") at ??= result.at;
        batch(() => {
          setShown({ key: keyOf(p), result });
          // A render of the current values answers what a failed render or a refused value said.
          if (errorFrom() === "render" || errorFrom() === "value") {
            setError(null);
            setErrorFrom(null);
            setInputFault(null);
          }
          setWaiting(false);
        });
      },
      (e: unknown) => {
        if (!alive || mine !== asked) return;
        batch(() => {
          setShown(null);
          failed(e, "render");
          setWaiting(false);
        });
      },
    );
  };
  // The first render at once; then once typing rests.
  createEffect(on(params, (p, before) => {
    clearTimeout(timer);
    if (before === undefined) {
      ask(p);
      return;
    }
    setWaiting(true);
    timer = setTimeout(() => { ask(untrack(params)); }, RENDER_DEBOUNCE_MS);
  }));
  const retry = () => {
    clearTimeout(timer);
    ask(untrack(params));
  };

  // A field once asked stays: emptying it must not take away the field being typed in.
  const [askedEnv, setAskedEnv] = createSignal<string[]>([]);
  createEffect(on(shown, (s) => {
    const names = s?.result.status === "failed" ? s.result.missingEnv : [];
    const more = names.filter((n) => !untrack(askedEnv).includes(n));
    if (more.length > 0) setAskedEnv([...untrack(askedEnv), ...more]);
  }));
  const emptyRequired = createMemo(() => inputs.filter((i) => i.required === true && isEmpty(i, values[i.name])).map(labelOf));
  const canStart = createMemo(() => {
    const s = shown();
    return request.draft === undefined && !starting() && !unknown() && !waiting() && s !== null && s.key === keyOf(params())
      && s.result.status === "rendered" && s.result.missingInputs.length === 0 && emptyRequired().length === 0;
  });

  const start = () => {
    const s = shown();
    if (!canStart() || s === null || s.result.status !== "rendered") return;
    const sent = { ...params(), expect: s.result.text, at: s.result.at };
    batch(() => {
      setStarting(true);
      setChanged(false);
      setError(null);
      setErrorFrom(null);
      setInputFault(null);
    });
    deps.start(sent).then(
      (result) => {
        if (result.status === "started") {
          // Dropped meanwhile (the window moved, another dialog replaced it): the message went all the same.
          if (!alive) {
            deps.lost(result.conversation, request.workspace);
            return;
          }
          done();
          deps.opened(result.conversation, request.workspace);
          request.onStarted?.();
          return;
        }
        if (!alive) return;
        // The message is no longer the one shown: shown again, at a new instant, and nothing sent.
        at = undefined;
        batch(() => {
          setStarting(false);
          setChanged(true);
        });
        ask(params());
      },
      (e: unknown) => {
        if (!alive) return;
        batch(() => {
          setStarting(false);
          if (outcomeUnknown(e)) setUnknown(true);
          else failed(e, "start");
        });
        // A value refused since the preview (a conversation deleted meanwhile): the preview is asked
        // again, so Start stays off until the value is changed.
        if (valueRefused(e)) ask(params());
      },
    );
  };

  return {
    workspace: request.workspace,
    inputs,
    values,
    setValue: (name, value) => { setValues(name, value); keep(); },
    // Read as a property, so the store tracks it even before it is set; a name such as `constructor` reads no function.
    query: (name) => { const q: unknown = queries[name]; return typeof q === "string" ? q : null; },
    setQuery: (name, query) => {
      // Back to the choice: the search is dropped (undefined removes a store's key).
      setQueries(name, query ?? undefined);
      keep();
    },
    env,
    setEnv: (name, value) => { setEnvs(name, value); },
    missingEnv: askedEnv,
    shown,
    rendering: waiting,
    emptyRequired,
    error,
    renderFailed: () => errorFrom() === "render",
    inputFault,
    retry,
    changed,
    unknown,
    starting,
    canStart,
    start,
  };
}
