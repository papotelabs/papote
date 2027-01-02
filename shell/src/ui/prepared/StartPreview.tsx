// The Start dialog's right column (mockups 2 and 2b): the message as the core rendered it, each
// value marked by its source (legend below; in words for a screen reader), the warning naming
// every env value the message holds and where it goes, and the line saying why Start is off or
// what failed (a failed request with Retry).

import type { ChoicePatch } from "@bindings/ChoicePatch";
import type { PartSource } from "@bindings/PartSource";
import type { PreparedRenderResult } from "@bindings/PreparedRenderResult";
import type { RenderPart } from "@bindings/RenderPart";
import { For, Match, Show, Switch, createMemo } from "solid-js";
import { listText } from "../../state/catalog";
import { Button, Panel } from "../lib";
import * as S from "./startLook";
import type { StartModel } from "./startModel";
import { sdt, type StartStringKey } from "./startStrings";

/** Where the message goes, as the warning names it: the model and provider set, else the agent, else the default. */
export function destinationOf(choice: ChoicePatch | undefined): string {
  const named = [choice?.model, choice?.provider].filter((s): s is string => s !== undefined && s !== "");
  if (named.length > 0) return named.join(" · ");
  return choice?.agent ?? sdt.t("to.default");
}

/** The env values a render printed as they are, by name, in order of first use. */
export function envValues(parts: readonly RenderPart[]): [string, string][] {
  const out = new Map<string, string>();
  for (const p of parts) if (p.from === "env" && p.missing !== true && p.name !== undefined && !out.has(p.name)) out.set(p.name, p.text);
  return [...out];
}

/**
 * The warning's items: every env name whose value the message holds (set on the machine, or given
 * a one-off value), with its value when a part shows it, else said to be used (a filtered or
 * joined value has no part of its own). A failed render names the values its preview shows.
 */
export function envWarnings(result: PreparedRenderResult, typed: Readonly<Record<string, string>>): string[] {
  const shown = new Map(envValues(result.parts));
  const names = result.status === "rendered"
    ? result.env.filter((e) => e.set || (typed[e.name] ?? "") !== "").map((e) => e.name)
    : [...shown.keys()];
  return names.map((name) => {
    const value = shown.get(name);
    return value === undefined ? sdt.t("warn.used", { name }) : sdt.t("warn.value", { name, value });
  });
}

const FROM_KEY: Record<PartSource, StartStringKey> = { env: "from.env", papote: "from.papote", fact: "from.fact", input: "from.input" };

function Part(props: { part: RenderPart }) {
  const name = () => props.part.name ?? "";
  return (
    <Switch fallback={props.part.text}>
      <Match when={props.part.missing === true}>
        <span class={S.VALUE_MISSING} data-from="env" data-missing="">
          <span class="sr-only">{sdt.t("from.env", { name: name() })} </span>
          {sdt.t("env.undefined", { name: name() })}
        </span>
      </Match>
      <Match when={props.part.from}>
        {(from) => (
          <span class={S.VALUE_BY[from()]} data-from={from()}>
            <span class="sr-only">{sdt.t(FROM_KEY[from()], { name: name() })} </span>
            {props.part.text}
          </span>
        )}
      </Match>
    </Switch>
  );
}

const LEGEND: { from: PartSource; key: "legend.env" | "legend.papote" | "legend.input" }[] = [
  { from: "env", key: "legend.env" },
  { from: "papote", key: "legend.papote" },
  { from: "input", key: "legend.input" },
];

/** `choice`: the setup the start gets, the fields the workspace lacks already left out. */
export function StartPreview(props: { model: StartModel; choice: ChoicePatch | undefined; test: boolean }) {
  const shown = () => props.model.shown();
  const parts = createMemo(() => shown()?.result.parts ?? []);
  const failed = () => {
    const r = shown()?.result;
    return r?.status === "failed" ? r : null;
  };
  const warnings = createMemo(() => {
    const s = shown();
    return s === null ? [] : envWarnings(s.result, props.model.env);
  });
  /** Why Start is off, or what failed, in one line. */
  const offLine = () => {
    const f = failed();
    if (f !== null) {
      // The env panel on the left says which and where; this line says why Start is off.
      if (f.missingEnv.length > 0) return sdt.t("off.env");
      return f.line === undefined ? f.message : sdt.t("error.line", { line: f.line, message: f.message });
    }
    const empty = props.model.emptyRequired();
    return empty.length > 0 ? sdt.t("off.inputs", { names: listText(empty) }) : null;
  };
  return (
    <div class={S.COLUMN} data-part="start-preview">
      <p class={S.NOTE}>{sdt.t("preview.head")}</p>
      <div class={S.PREVIEW} role="region" aria-label={sdt.t("preview.label")} aria-busy={props.model.rendering()} tabindex="0" data-part="preview-text">
        <Show when={parts().length > 0} fallback={props.model.rendering() ? sdt.t("preview.rendering") : failed() === null && shown() !== null ? sdt.t("preview.empty") : ""}>
          <For each={parts()}>{(part) => <Part part={part} />}</For>
        </Show>
      </div>
      <ul class={S.LEGEND} aria-label={sdt.t("legend.label")}>
        <For each={LEGEND}>
          {(l) => <li class={S.LEGEND_ITEM}><span class={S.VALUE_BY[l.from]} aria-hidden="true">abc</span>{sdt.t(l.key)}</li>}
        </For>
      </ul>
      <Show when={warnings().length > 0}>
        <Panel tone="warning" data-part="env-warning">
          <p class="m-0 text-sm font-semibold">{sdt.count("warn.head", warnings().length)}</p>
          <p class="m-0 text-xs">
            {sdt.count("warn.goes", warnings().length, { values: listText(warnings()), to: destinationOf(props.choice) })}
            {" "}
            {sdt.t("warn.only")}
          </p>
        </Panel>
      </Show>
      <Show when={props.model.changed()}>
        <p class={S.ERROR_LINE} role="alert" data-part="start-changed">{sdt.t("changed")}</p>
      </Show>
      <Show when={props.model.unknown()}>
        <p class={S.ERROR_LINE} role="alert" data-part="start-unknown">{sdt.t("unknown")}</p>
      </Show>
      <Show when={props.model.error()}>
        {(message) => (
          <div class={S.ERROR_ROW}>
            <p class={S.ERROR_LINE} role="alert" data-part="start-error">{message()}</p>
            <Show when={props.model.renderFailed()}>
              <Button emphasis="low" data-action="retry-render" onPress={props.model.retry}>{sdt.t("retry")}</Button>
            </Show>
          </div>
        )}
      </Show>
      <Show when={!props.test || failed() !== null ? offLine() : null}>
        {(line) => <p class={S.ERROR_LINE} aria-live="polite" data-part="start-off">{line()}</p>}
      </Show>
    </div>
  );
}
