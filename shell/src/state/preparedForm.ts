// The Start dialog's state (wiki: Prepared conversations › Screens › 2, 2b): the inputs' values,
// the one-off env values, and the preview, which is `prepared.render` asked again, after a pause,
// each time one of them changes. Start is on only when every required input has a value and the
// last render succeeded. The effects come in as `StartDeps`, so this is tested without a socket.

import type { EnvUse } from "@bindings/EnvUse";
import type { PreparedDraft } from "@bindings/PreparedDraft";
import type { PreparedPreset } from "@bindings/PreparedPreset";
import type { PreparedRenderResult } from "@bindings/PreparedRenderResult";
import type { PreparedRunParams } from "@bindings/PreparedRunParams";
import { createEffect, createSignal, on, onCleanup, type Accessor } from "solid-js";
import { emptyRequired, initialValues, wireInputs, type InputValues } from "./preparedInputs";
import { envRows, markSources, marksOf, type EnvRow, type Segment } from "./preparedSources";

/** The pause between the last change and the render it asks for. */
export const PREVIEW_DELAY_MS = 250;

/** What a start needs of the click: the preset, the place and what the place gives. */
export interface StartRequest {
  workspace: string;
  preset: PreparedPreset;
  /** The place as the preset lists it in `places`. */
  place: string;
  /** The facts of the place as the wire carries them, `workspace` and `plugin` included. */
  facts: Record<string, string>;
  file?: string;
  selection?: string;
  /** Test start: the dialog renders and sends nothing. */
  test: boolean;
  /** Draft mode (Test start of an unsaved preset): renders this draft, not the saved preset; never starts. */
  draft?: PreparedDraft;
}

export interface StartDeps {
  render: (params: PreparedRunParams) => Promise<PreparedRenderResult>;
  /** Creates the conversation and sends the message; answers its id. */
  start: (params: PreparedRunParams) => Promise<string>;
  /** Opens the new conversation. */
  open: (conversation: string, workspace: string) => void;
  /** Words an error of the socket. */
  messageOf: (error: unknown) => string;
}

export interface StartForm {
  values: Accessor<InputValues>;
  setValue: (name: string, value: string | boolean) => void;
  oneOff: Accessor<Record<string, string>>;
  setOneOff: (name: string, value: string) => void;
  /** The last answer of the core for the current values; null before the first. */
  result: Accessor<PreparedRenderResult | null>;
  /** A render is due or on its way: the preview is not the current values' yet. */
  pending: Accessor<boolean>;
  /** The socket refused the render or the start (not a template's fault). */
  error: Accessor<string | null>;
  /** The inputs required and still empty. */
  empty: Accessor<string[]>;
  env: Accessor<EnvRow[]>;
  /** The rendered text cut into marked segments; null when there is none. */
  segments: Accessor<Segment[] | null>;
  /** The env names whose values go to the model: those the template uses, set or given. */
  sent: Accessor<string[]>;
  canStart: Accessor<boolean>;
  starting: Accessor<boolean>;
  /** Starts the conversation; true when it was made and opened. */
  start: () => Promise<boolean>;
}

/** The params of a render or a start of `request` with the form's values. */
export function paramsOf(request: StartRequest, values: InputValues, oneOff: Readonly<Record<string, string>>): PreparedRunParams {
  const params: PreparedRunParams = {
    workspace: request.workspace,
    place: request.place,
    facts: request.facts,
    inputs: wireInputs(request.preset.inputs, values),
  };
  if (request.draft === undefined) params.preset = request.preset.id;
  else params.draft = request.draft;
  if (request.file !== undefined) params.file = request.file;
  if (request.selection !== undefined) params.selection = request.selection;
  const given = Object.fromEntries(Object.entries(oneOff).filter(([, v]) => v !== ""));
  if (Object.keys(given).length > 0) params.env = given;
  return params;
}

/** Builds the dialog's form for `request`; call inside a component (it holds effects). */
export function createStartForm(request: Accessor<StartRequest>, deps: StartDeps, delay: number = PREVIEW_DELAY_MS): StartForm {
  const [values, setValues] = createSignal<InputValues>(initialValues(request().preset.inputs));
  const [oneOff, setOneOffs] = createSignal<Record<string, string>>({});
  const [result, setResult] = createSignal<PreparedRenderResult | null>(null);
  const [pending, setPending] = createSignal(true);
  const [error, setError] = createSignal<string | null>(null);
  const [known, setKnown] = createSignal<string[]>([]);
  const [machine, setMachine] = createSignal<ReadonlyMap<string, boolean>>(new Map());
  const [starting, setStarting] = createSignal(false);

  const empty = () => emptyRequired(request().preset.inputs, values());
  let asked = 0;
  const learn = (names: readonly string[]) => {
    const fresh = [...new Set(names)].filter((n) => !known().includes(n));
    if (fresh.length > 0) setKnown([...known(), ...fresh]);
  };
  const take = (answer: PreparedRenderResult) => {
    setResult(answer);
    if (answer.status === "rendered") {
      setKnown(answer.env.map((e: EnvUse) => e.name));
      setMachine(new Map(answer.env.map((e: EnvUse) => [e.name, e.set] as const)));
      return;
    }
    // A render that failed for env values lists every missing name, and what it knows of the others.
    const missing = answer.missingEnv ?? [];
    learn([...(answer.env ?? []).map((e: EnvUse) => e.name), ...missing]);
    setMachine(new Map([
      ...machine(),
      ...(answer.env ?? []).map((e: EnvUse) => [e.name, e.set] as const),
      ...missing.map((name) => [name, false] as const),
    ]));
  };
  const render = async (mine: number) => {
    try {
      const answer = await deps.render(paramsOf(request(), values(), oneOff()));
      if (mine !== asked) return;
      setError(null);
      take(answer);
    } catch (e) {
      if (mine !== asked) return;
      setResult(null);
      setError(deps.messageOf(e));
    }
    setPending(false);
  };
  // Each change of a value starts the wait again; a required input still empty renders nothing.
  createEffect(on([values, oneOff, request], () => {
    const mine = ++asked;
    if (empty().length > 0) {
      setResult(null);
      setPending(false);
      return;
    }
    setPending(true);
    const timer = setTimeout(() => { void render(mine); }, mine === 1 ? 0 : delay);
    onCleanup(() => { clearTimeout(timer); });
  }));
  onCleanup(() => { asked += 1; });

  const rendered = () => {
    const r = result();
    return r?.status === "rendered" ? r : null;
  };
  const env = () => envRows(known(), machine(), oneOff());
  const segments = () => {
    const r = rendered();
    if (r === null) return null;
    return markSources(r.text, marksOf({ inputs: request().preset.inputs, values: values(), oneOff: oneOff(), facts: request().facts, papote: r.papote }));
  };
  const canStart = () => !request().test && request().draft === undefined && !starting() && !pending() && rendered() !== null && empty().length === 0 && env().every((r) => r.state !== "missing");

  return {
    values,
    setValue: (name, value) => { setValues({ ...values(), [name]: value }); },
    oneOff,
    setOneOff: (name, value) => { setOneOffs({ ...oneOff(), [name]: value }); },
    result,
    pending,
    error,
    empty,
    env,
    segments,
    sent: () => rendered()?.env.map((e) => e.name) ?? [],
    canStart,
    starting,
    start: async () => {
      if (!canStart()) return false;
      setStarting(true);
      try {
        const conversation = await deps.start(paramsOf(request(), values(), oneOff()));
        deps.open(conversation, request().workspace);
        return true;
      } catch (e) {
        setError(deps.messageOf(e));
        return false;
      } finally {
        setStarting(false);
      }
    },
  };
}
