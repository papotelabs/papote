// Investigate, on an error the interface shows: starts a conversation in the current workspace
// whose first message, sent at once, holds the error and its context (state/investigate.ts), then
// opens it. Greyed while it starts; a start that fails says why beside it for a few seconds.

import { Show, createSignal, onCleanup } from "solid-js";
import { messageOf } from "../state/client";
import { areaContext, investigate, type ErrorContext, type ErrorSurface } from "../state/investigate";
import { ivs } from "../state/investigateStrings";
import { Button } from "./lib";

/** How long a failed start says why. */
const FAILED_MS = 6000;

export function InvestigateButton(props: {
  /** The error's context, or what gives it at the press (so it reads the surface's state then). */
  context: ErrorContext | (() => ErrorContext);
  class?: string;
}) {
  const [busy, setBusy] = createSignal(false);
  const [failed, setFailed] = createSignal<string | null>(null);
  let timer: ReturnType<typeof setTimeout> | undefined;
  onCleanup(() => { clearTimeout(timer); });
  const press = async () => {
    if (busy()) return;
    const c = props.context;
    const ctx = typeof c === "function" ? c() : c;
    setBusy(true);
    setFailed(null);
    clearTimeout(timer);
    try {
      await investigate(ctx);
    } catch (err) {
      setFailed(ivs("button.failed", { message: messageOf(err) }));
      timer = setTimeout(() => setFailed(null), FAILED_MS);
    } finally {
      setBusy(false);
    }
  };
  return (
    <span class={props.class ?? "inline-flex flex-wrap items-center gap-2"} data-investigate="">
      <Button
        size="small"
        emphasis="low"
        icon="search"
        disabled={busy()}
        title={ivs("button.title")}
        data-action="investigate"
        onPress={() => void press()}
      >
        {busy() ? ivs("button.busy") : ivs("button")}
      </Button>
      <Show when={failed()}>{(m) => <span class="text-xs text-bad-text" role="alert">{m()}</span>}</Show>
    </span>
  );
}

/**
 * Investigate beside an error a page, section or dialog shows (`areaContext`): where it showed,
 * the page or section name, its text, and the plugin when the page is a plugin's.
 */
export function InvestigateError(props: {
  surface: ErrorSurface;
  /** The page, section or dialog that shows the error. */
  area: string;
  message: string;
  plugin?: string | undefined;
  details?: Readonly<Record<string, string>>;
  class?: string;
}) {
  const shownAt = new Date();
  return (
    <InvestigateButton
      {...(props.class === undefined ? {} : { class: props.class })}
      context={() => areaContext(props.surface, props.area, props.message, {
        plugin: props.plugin,
        ...(props.details === undefined ? {} : { details: props.details }),
        at: shownAt,
      })}
    />
  );
}
