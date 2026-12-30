// How the Docker tab tells a failure (plugin authoring guide › Failures and starts go through
// toasts): never as text or a callout in its layout. A failed action (Up, Start, Stop, the
// engine's, a scan, its Stop, a log) is a danger toast naming it and its target, with Docker's or
// the backend's words: refused at once by its call, or answered failed, which the backend leaves to
// this tab; or failed in the background and read with the jobs, each told once. A job the backend
// told in the bell (`noticed`: an up or an action its timer found failed) is not told here, for the
// shell shows that bell entry as a toast too: one toast either way. A scan has no bell entry: the
// tab tells it. Jobs already failed at the tab's first read of them ended before it opened. A
// failed read of a page is a toast with Retry (`ReadTeller`, in `tab.ts`).

import { fail, plain } from "@papote/plugin/view";
import type { Action, Container, Scan, UpRun } from "./model.ts";

/** A failure's toast: its id (the same target's next failure replaces it) and what failed. */
export interface Failure {
  id: string;
  title: string;
}

/** Tells a failure in a danger toast: what failed, then Docker's or the backend's words, whole in `cause`. */
export function tellFailure(failure: Failure, said: string | null | undefined): void {
  const cause = plain(said ?? "").trim() || "Docker said nothing more.";
  fail(toastText(`${failure.title}: ${cause}`), { id: failure.id, cause });
}

/** The most of a toast's text the shell keeps; it cuts the rest with no ellipsis. */
const TOAST_TEXT_MAX = 200;
/** How far before the cut a space may end the text, so a word is not cut through. */
const WORD_BACK = 40;

/** `text` in at most 200 characters, ending with "…" when cut: after a whole word when one ends near the cut, never through a surrogate pair. */
export function toastText(text: string): string {
  if (text.length <= TOAST_TEXT_MAX) return text;
  const room = TOAST_TEXT_MAX - 1;
  const space = text.slice(0, room + 1).search(/\s\S*$/);
  let head = text.slice(0, space >= room - WORD_BACK ? space : room);
  if (/[\uD800-\uDBFF]$/.test(head)) head = head.slice(0, -1);
  return `${head.trimEnd()}…`;
}

/** A toast's id is at most 64 characters: `what`'s end is kept, which tells two paths apart. */
const TOAST_ID_MAX = 64;
export const toastId = (prefix: string, what: string): string => prefix + what.slice(Math.max(0, what.length - (TOAST_ID_MAX - prefix.length)));

/** What a containers action works on: the container's name when it is one, else how many. */
export function targetOf(ids: readonly string[], containers: readonly Container[]): string {
  const [only] = ids;
  if (ids.length !== 1 || only === undefined) return `${ids.length} containers`;
  return plain(containers.find((c) => c.id === only)?.name ?? only);
}

/** What an action was, for its quiet row once it failed: "Starting shop-web-1", "Stopping the engine". */
export function actionWhat(kind: Action["kind"], target: string): string {
  const what = { engineStart: "Starting the engine", engineStop: "Stopping the engine", start: `Starting ${target}`, stop: `Stopping ${target}` };
  return what[kind];
}

export const actionFailure = (kind: Action["kind"], target: string): Failure => ({ id: `docker-action-${kind}`, title: `${actionWhat(kind, target)} failed` });
export const upFailure = (file: string): Failure => ({ id: toastId("docker-up-", file), title: `Bringing up ${plain(file)} failed` });
export const scanFailure = (project: string): Failure => ({ id: toastId("docker-scan-", project), title: `Scanning the connections of ${plain(project)} failed` });

/** The jobs as the tab reads them at each poll. */
export interface JobsRead {
  ups: readonly UpRun[];
  actions: readonly Action[];
  scans: readonly Scan[];
}

/** A job as the teller reads it. */
type Job = Pick<UpRun, "state" | "message" | "noticed">;

/** What tells a job from another: what it works on and when it started. */
export const upKey = (u: Pick<UpRun, "file" | "startedAt">): string => `up:${u.file}@${u.startedAt}`;
export const actionKey = (a: Pick<Action, "kind" | "startedAt">): string => `action:${a.kind}@${a.startedAt}`;

/** The failed jobs this tab tells, each once: a job is what it works on and when it started. */
export class JobTeller {
  private readonly told = new Set<string>();
  private first = true;

  /** Tells the failures among the jobs just read, but those the bell told; at the tab's first read, takes them as told. `target`: what an action works on. */
  tellRead(read: JobsRead, target: (action: Action) => string): void {
    const found: [string, Job, () => Failure][] = [
      ...read.ups.map((u): [string, Job, () => Failure] => [upKey(u), u, () => upFailure(u.file)]),
      ...read.actions.map((a): [string, Job, () => Failure] => [actionKey(a), a, () => actionFailure(a.kind, target(a))]),
      ...read.scans.map((s): [string, Job, () => Failure] => [`scan:${s.project}@${s.startedAt}`, s, () => scanFailure(s.project)]),
    ];
    for (const [key, job, failure] of found) {
      if (job.state !== "failed" || this.told.has(key)) continue;
      this.told.add(key);
      if (!this.first && job.noticed !== true) tellFailure(failure(), job.message);
    }
    this.first = false;
  }

  /** A job its call answered failed (it could not even start): told now, whether or not the tab read the jobs before, and never again. */
  answered(key: string, job: Job, failure: Failure): void {
    if (job.state !== "failed" || this.told.has(key)) return;
    this.told.add(key);
    tellFailure(failure, job.message);
  }
}
