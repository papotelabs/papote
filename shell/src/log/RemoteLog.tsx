// `ui-log`, as a plugin view places it (wiki: Log widget, "The node"): the lines come from the
// shell's log store by the view's `log` id, fed by the view's `append` commands or straight from
// the backend's notices named in `feed`. Commands that change the buffer apply at once; those
// that move the view (`reveal`, `follow`) wait for the drawing (the runtime keeps them until the
// widget registers).

import { LOG_COMMANDS, type LogTimestamps, type LogToolbarControl } from "@papote/plugin";
import { createEffect, createMemo, createSignal, onCleanup, Show, untrack } from "solid-js";
import { keptIdOf } from "../editor/keptWidget";
import { keepLog, seedLog } from "./keptLog";
import { textOf } from "../plugins/components";
import { currentLocale } from "../state/locale";
import { flag, type Part } from "../ui/plugins/remoteCtx";
import { dividerOf, viewFilterOf, viewFindOf } from "./args";
import { drainLogFeedTo } from "./feedBuffer";
import { logStore } from "./shared";
import { logKey, maxLinesOf } from "./store";
import { LogWidget, type LogApi } from "./LogWidget";
import type { LogEntry } from "./store";
import { LOG, LOG_STATE } from "./look";
import { t } from "./strings";

// The feed's route is set when the node is built (ui/plugins/RemoteLogNode.tsx); notices that came
// before this module loaded are handed to the store now.
drainLogFeedTo((workspace, plugin, data) => { logStore.feed(workspace, plugin, data); });

/** The toolbar's controls, in their order. */
const DRAWN: readonly LogToolbarControl[] = ["filter", "levels", "find", "time", "wrap", "follow", "copy"];

function controlsOf(value: unknown): LogToolbarControl[] {
  if (!Array.isArray(value)) return [...DRAWN];
  const asked = new Set(value.filter((v): v is LogToolbarControl => typeof v === "string"));
  return DRAWN.filter((c) => asked.has(c));
}

const num = (v: unknown): number | null => (typeof v === "number" && Number.isFinite(v) ? v : null);

const bool = (value: unknown, fallback: boolean): boolean => (value === undefined ? fallback : flag(value));

/** The `timestamps` prop: `time`, `elapsed`, else `off`. */
const timestampsOf = (v: unknown): LogTimestamps => (v === "time" || v === "elapsed" ? v : "off");

type Emit = (name: string, payload: unknown) => void;

/** The first of the `log` and `label` props that is empty, or null. */
function missingProp(log: string, label: string): "log" | "label" | null {
  if (log === "") return "log";
  return label === "" ? "label" : null;
}

function dividerCommand(e: LogEntry, args: Record<string, unknown>, emit: Emit): void {
  const d = dividerOf(args);
  if (d) e.buffer.divider(d.label, d.tone);
  else emit("error", { code: "bad-args", message: "divider: label is required." });
}

function revealCommand(api: LogApi | null, args: Record<string, unknown>, emit: Emit): void {
  const line = num(args.line);
  const align = args.align === "start" || args.align === "center" ? args.align : "nearest";
  if (line === null) emit("error", { code: "bad-args", message: "reveal: line is required." });
  else api?.reveal(line, align);
}

function selectCommand(api: LogApi | null, args: Record<string, unknown>, emit: Emit): void {
  const from = num(args.from);
  const to = num(args.to);
  if (from === null || to === null) emit("error", { code: "bad-args", message: "select: from and to are required." });
  else api?.select(from, to);
}

export const RemoteLog: Part = (props) => {
  const id = () => props.node.id;
  const p = () => props.node.props;
  const logId = () => textOf(p().log);
  const label = () => textOf(p().label);
  const missing = () => missingProp(logId(), label());
  const key = () => logKey(props.ctx.workspace, props.ctx.plugin, logId());
  /** Whether the log follows its end, as last told (kept with its choices); null before it is known. */
  let following: boolean | null = null;
  const entry = createMemo(() => {
    if (missing() !== null) return null;
    const e = logStore.open(key());
    // The choices kept past a reload go in before the widget reads them (keptLog.ts); a card keeps nothing.
    untrack(() => {
      const kept = keptIdOf(props.ctx, logId());
      const ts = p().timestamps;
      const explicit = { wrap: p().wrap === undefined ? undefined : flag(p().wrap), timestamps: ts === undefined ? undefined : timestampsOf(ts) };
      following = kept === null ? null : (seedLog(e, kept, explicit) ?? null);
      e.keep = kept === null ? null : () => { keepLog(kept, e.ui, following ?? true); };
    });
    return e;
  });
  const [api, setApi] = createSignal<LogApi | null>(null);
  const emit = (name: string, payload: unknown) => {
    if (name === "follow") {
      following = (payload as { on?: unknown } | null)?.on === true;
      entry()?.keep?.();
    }
    props.ctx.rt.event(id(), name, payload);
  };

  // The store tells this node (errors of `feed` notices) while it shows the log.
  createEffect(() => {
    const e = entry();
    if (!e) return;
    e.emit = emit;
    onCleanup(() => { if (e.emit === emit) e.emit = null; });
  });
  createEffect(() => {
    const e = entry();
    if (!e) return;
    e.buffer.detectLevel = flag(p().detectLevel);
    logStore.setViewMax(e, maxLinesOf(p().maxLines));
  });

  const command = (name: string, args: Record<string, unknown>): boolean => {
    if (!(LOG_COMMANDS as readonly string[]).includes(name)) return false;
    const e = entry();
    if (!e) return true;
    switch (name) {
      case "append": {
        const refused = logStore.append(e, args);
        if (refused) emit("error", refused);
        return true;
      }
      case "clear":
        e.buffer.clear();
        emit("cleared", {});
        return true;
      case "divider":
        dividerCommand(e, args, emit);
        return true;
      case "reveal":
        revealCommand(api(), args, emit);
        return true;
      case "follow":
        api()?.follow(args.on === true);
        return true;
      case "find.open": {
        const find = viewFindOf(args);
        api()?.openFind(find.query, find.options);
        return true;
      }
      case "find.close":
        api()?.closeFind();
        return true;
      case "filter.set":
        api()?.setFilter(viewFilterOf(args));
        return true;
      case "select":
        selectCommand(api(), args, emit);
        return true;
    }
    return false;
  };
  const shown = (a: LogApi) => {
    setApi(a);
    onCleanup(props.ctx.rt.registerTarget(id(), command));
    // The widget of another log replaces this one: this one's moves are no longer the node's.
    onCleanup(() => { if (api() === a) setApi(null); });
  };
  // An invalid node takes no drawing: it still answers commands (and refuses unknown ones).
  createEffect(() => {
    if (missing() !== null) onCleanup(props.ctx.rt.registerTarget(id(), command));
  });

  const timestamps = () => timestampsOf(p().timestamps);
  return (
    <Show
      when={entry()}
      keyed
      fallback={
        <div class={LOG} data-node={id()}>
          <p class={LOG_STATE} role="alert">{t("log.invalid", { missing: missing() ?? "log" })}</p>
        </div>
      }
    >
      {(e) => (
        <LogWidget
          entry={e}
          id={`${props.ctx.domId}-log-${id()}`}
          label={label()}
          placeholder={textOf(p().placeholder)}
          density={p().density === "regular" ? "regular" : "compact"}
          lineNumbers={bool(p().lineNumbers, true)}
          timestamps={timestamps()}
          wrap={flag(p().wrap)}
          cwd={textOf(p().cwd)}
          announce={p().announce === "summary" ? "summary" : "off"}
          ansi={bool(p().ansi, true)}
          controls={controlsOf(p().toolbar)}
          follow={p().follow === undefined ? (following ?? true) : flag(p().follow)}
          locale={currentLocale()}
          emit={emit}
          onApi={shown}
        />
      )}
    </Show>
  );
};
