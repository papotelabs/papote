// The Markdown parsing worker: parses one job (markdownJob.ts) per message and answers its
// blocks, or `failed` when the parse throws. The page stops it when a parse runs too long
// (markdownPool.ts); it keeps no state between jobs.

import { parseJob } from "./markdownJob";
import type { ParseAnswer, ParseRequest } from "./markdownPool";

/** The worker's global, as far as it is used (the shell compiles against the DOM lib, not webworker's). */
interface WorkerScope {
  onmessage: ((event: MessageEvent<ParseRequest>) => void) | null;
  postMessage(message: ParseAnswer): void;
}

const scope = self as unknown as WorkerScope;

scope.onmessage = (event: MessageEvent<ParseRequest>) => {
  const { id, job } = event.data;
  let answer: ParseAnswer;
  try {
    answer = { id, blocks: parseJob(job) };
  } catch {
    answer = { id, failed: true };
  }
  scope.postMessage(answer);
};
