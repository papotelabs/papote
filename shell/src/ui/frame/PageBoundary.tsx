// A page loaded when first opened (`lazyPage`: Settings), and what shows when it fails. Solid's
// `lazy` throws its import's rejection where the page is drawn; with no boundary that blanked the
// window (a stale dev server's module, a chunk the network lost). `PageBoundary` catches it, and
// any error the page throws while drawn, and says so in the page's place, with Reload and, in the
// desktop dev loop (state/devLoop.ts, `active`), Rebuild and restart through its pre-flight
// (DevRestartHost): the files the window asked for may be newer than the dev server's.
//
// No Try again: `lazy` keeps its rejected promise, and a browser keeps a module that failed to
// load, so only a reload loads it anew. The boundary goes with its page: another address draws
// another page, and coming back finds the same failure until a reload.

import { ErrorBoundary, Show, lazy, type Component, type JSX } from "solid-js";
import { restartBlock } from "../../state/devLoop";
import { devLoop, reloadWindow } from "../../state/devLoopStart";
import { dl } from "../../state/devLoopStrings";
import { et, pageFailedLine } from "../../state/emptyStrings";
import { DevRestartNote } from "../cards/DevRestartNote";
import { Button } from "../lib/Button";
import { VIEW_ERROR } from "../look";

/** The import of a page's module failed: it was never drawn. */
export class PageLoadError extends Error {
  constructor(cause: unknown) {
    super(reasonOf(cause) ?? "", { cause });
    this.name = "PageLoadError";
  }
}

/** Whether `error` is a failed load: by its name, so a second copy of this module (a hot update) still tells it. */
function isLoadError(error: unknown): boolean {
  return error instanceof Error && error.name === "PageLoadError";
}

/** An error's words, or null when it carries none. */
function reasonOf(error: unknown): string | null {
  if (error instanceof Error) return error.message === "" ? null : error.message;
  return typeof error === "string" && error !== "" ? error : null;
}

/** A page whose module is loaded when it is first drawn; a failed load throws a `PageLoadError` there. */
export function lazyPage<P extends object>(load: () => Promise<Component<P>>) {
  return lazy(() => load().then(
    (page) => ({ default: page }),
    (err: unknown) => { throw new PageLoadError(err); },
  ));
}

/** The restart this notice asks for, as the dev loop's notes name its origin. */
const ORIGIN = "page-failed";

/**
 * Catches what `children` throw (a failed load included) and shows `PageFailed` instead, drawn by
 * `frame` when the page sits in one (the conversations beside it), else in place. The error still
 * reaches the console, where the window's console is read.
 */
export function PageBoundary(props: { page: string; frame?: (failed: () => JSX.Element) => JSX.Element; children: JSX.Element }) {
  return (
    <ErrorBoundary
      fallback={(error: unknown) => {
        console.error(`${props.page} could not be shown:`, error);
        const failed = () => <PageFailed page={props.page} error={error} />;
        return props.frame === undefined ? failed() : props.frame(failed);
      }}
    >
      {props.children}
    </ErrorBoundary>
  );
}

/** The failure in the page's place: what failed and why, Reload, and Rebuild and restart in the dev loop. */
export function PageFailed(props: { page: string; error: unknown }) {
  return (
    <div class={VIEW_ERROR} role="alert" data-view-error="page">
      <p class="m-0 [overflow-wrap:anywhere]">{pageFailedLine(props.page, !isLoadError(props.error), reasonOf(props.error))}</p>
      <div class="mbs-2 flex flex-wrap items-center gap-2">
        <Button icon="rotate-cw" title={et("failed.reloadTitle")} data-action="page-reload" onPress={reloadWindow}>{et("failed.reload")}</Button>
        <Show when={devLoop.state.active}>
          <Button
            icon="refresh-cw"
            title={dl("act.restartTitle")}
            disabled={restartBlock(devLoop.state) !== null}
            data-action="page-restart"
            onPress={() => { devLoop.request(ORIGIN); }}
          >
            {dl("act.restart")}
          </Button>
          <DevRestartNote origin={ORIGIN} error={false} />
        </Show>
      </div>
    </div>
  );
}
