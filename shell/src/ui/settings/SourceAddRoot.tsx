// Add a source's root (mockup settings-marketplace's `#src-add`, "Root to trust" and
// "Fingerprint"): where the root comes from, the address's `metadata/1.root.json` or a root.json
// file the publisher gave, and the fingerprint read from it, for the person to check against the
// publisher's. The file is picked with the system's file picker and read here, in the shell: the
// server's file dialog gives only a path, which the shell cannot read (there is no `fs.read`).

import { Match, Show, Switch } from "solid-js";
import type { PluginSourceProbeResult } from "@bindings/PluginSourceProbeResult";
import { MAX_ROOT_BYTES, type Probe, type RootFile, type RootFrom } from "../../state/sourceAdd";
import { dateText } from "../../state/sourceRows";
import { sx, sxCount } from "../../state/sourceStrings";
import { Button, RadioGroup, pickFiles, type FullChoice } from "../lib";
import { BADGE_ACCENT, ADD_ERR, ADD_FP, ADD_FPBOX, ADD_ROOTFILE } from "./marketLook";
import { WithPart } from "./WithPart";

/** What picking a root file came to: its text, or why it could not be read. */
export type RootPick = { kind: "file"; file: RootFile } | { kind: "error"; text: string } | { kind: "none" };

/** Opens the system's file picker for a root.json and reads it, at most MAX_ROOT_BYTES. */
export async function pickRootFile(): Promise<RootPick> {
  const [file] = await pickFiles({ accept: ".json,application/json", multiple: false });
  if (file === undefined) return { kind: "none" };
  if (file.size > MAX_ROOT_BYTES) return { kind: "error", text: sx("add.rootTooBig", { name: file.name }) };
  try {
    return { kind: "file", file: { name: file.name, text: await file.text() } };
  } catch (error: unknown) {
    return { kind: "error", text: sx("add.rootUnreadable", { name: file.name, message: error instanceof Error ? error.message : String(error) }) };
  }
}

/** The two places a root comes from, as radios; the file's own line is drawn under the second. */
export function RootChoice(props: {
  from: RootFrom;
  file: RootFile | null;
  error: string | null;
  disabled: boolean;
  onFrom: (from: RootFrom) => void;
  onChoose: () => void;
}) {
  const options = (): FullChoice[] => [
    { value: "fetch", label: sx("add.rootFetch"), detail: sx("add.rootFetchDetail") },
    { value: "file", label: sx("add.rootFile") },
  ];
  return (
    <>
      <span id="add-root-l" class="text-muted">{sx("add.root")}</span>
      <RadioGroup
        aria-labelledby="add-root-l"
        value={props.from}
        options={options()}
        disabled={props.disabled}
        data-field="source-root-from"
        onChange={(v) => { if (v === "fetch" || v === "file") props.onFrom(v); }}
        after={(o) => (
          <Show when={o.value === "file"}>
            <div class={ADD_ROOTFILE}>
              <Button icon="file" disabled={props.disabled} aria-label={sx("add.rootChooseLabel")} data-action="source-root-file" onPress={() => { props.onChoose(); }}>
                {sx("add.rootChoose")}
              </Button>
              <span class="font-mono" data-part="root-file">{props.file?.name ?? sx("add.rootFileNone")}</span>
              <Show when={props.error}>{(text) => <span class={ADD_ERR} role="alert" data-error="root-file">{text()}</span>}</Show>
            </div>
          </Show>
        )}
      />
    </>
  );
}

/** The fingerprint to check: what is needed first, reading, failed, or read with how it verified. */
export function FingerprintBox(props: {
  probe: Probe;
  idle: string;
  fileName: string | null;
  /** The address is a folder: its root was read there, not fetched. */
  folder: boolean;
  changed: boolean;
  onRetry: () => void;
}) {
  return (
    <>
      <span class="text-muted">{sx("add.fingerprint")}</span>
      <output class={ADD_FPBOX} data-part="fingerprint" data-probe={props.probe.status}>
        <Switch>
          <Match when={props.probe.status === "idle"}>
            <span class="text-muted">{props.idle}</span>
          </Match>
          <Match when={props.probe.status === "reading"}>
            <span class="text-muted">{sx("add.fpReading")}</span>
          </Match>
          <Match when={props.probe.status === "failed" ? props.probe : false}>
            {(failed) => (
              <>
                <span class={ADD_ERR} data-error="probe">{failed().text}</span>
                <Button data-action="source-probe-retry" onPress={() => { props.onRetry(); }}>{sx("add.fpRetry")}</Button>
              </>
            )}
          </Match>
          <Match when={props.probe.status === "read" ? props.probe.result : false}>
            {(result) => <ReadRoot result={result()} fileName={props.fileName} folder={props.folder} changed={props.changed} />}
          </Match>
        </Switch>
      </output>
    </>
  );
}

function ReadRoot(props: { result: PluginSourceProbeResult; fileName: string | null; folder: boolean; changed: boolean }) {
  const now = Date.now();
  const how = () => {
    const values = { version: props.result.rootVersion, date: dateText(props.result.rootExpires, now) };
    if (!props.result.fetched && props.fileName !== null) return sx("add.fpGiven", { ...values, file: props.fileName });
    return props.folder ? sx("add.fpFolder", values) : sx("add.fpFetched", values);
  };
  return (
    <>
      <span class={ADD_FP} data-part="fingerprint-value">{props.result.fingerprint}</span>
      <Show when={props.changed}>
        <span class={ADD_ERR} role="alert" data-error="root-changed">{sx("add.fpChanged")}</span>
      </Show>
      <span class="text-muted">{how()} {sx("add.fpCheck")}</span>
      <Show when={props.result.badge}>
        {(badge) => (
          <span data-part="root-grants">
            <WithPart text={sx("add.fpGrants")} key="badge" part={<span class={BADGE_ACCENT}>{badge()}</span>} />
          </span>
        )}
      </Show>
      <Switch>
        <Match when={props.result.problem}>
          {(problem) => (
            <span class={problem() === "untrusted" ? ADD_ERR : "text-pending-text"} data-part="probe-problem" data-problem={problem()}>
              {sx(`add.fpProblem.${problem()}`, { message: props.result.message ?? "" })}
            </span>
          )}
        </Match>
        <Match when={props.result.pluginCount !== null}>
          <span class="text-muted" data-part="plugin-count">{sxCount("add.fpCount", props.result.pluginCount ?? 0)}</span>
        </Match>
      </Switch>
    </>
  );
}
