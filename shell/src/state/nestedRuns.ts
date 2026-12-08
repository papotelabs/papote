// The nested runs of a conversation (`papote.call_agent` with mode `nested`): turns whose record
// names the call that started them. Their messages and cards sit in the conversation with the
// rest, in time order; the conversation view draws them set in under a line saying who runs
// them and who called, one step further for each call down.

import type { Turn } from "@bindings/Turn";

/** What the view needs of one nested run. */
export interface NestedRun {
  /** The called agent's name. */
  agent: string;
  /** The agent that called it: the calling run's, or the conversation's for a top turn. */
  caller: string;
  /** 1 for a call from a top turn, 2 under that; the engine nests at most 3, a broken record is cut at 8. */
  depth: number;
}

/**
 * The nested runs among `turns`, by turn id. `topAgent` is the conversation's agent, the caller
 * of a run its person's turn started. A parent that is not (yet) in `turns` counts as a top turn.
 */
export function nestedRunsOf(turns: Record<string, Turn | undefined>, topAgent: string): Map<string, NestedRun> {
  const out = new Map<string, NestedRun>();
  for (const [id, turn] of Object.entries(turns)) {
    const parent = turn?.parent;
    if (!parent) continue;
    let depth = 1;
    let up = turns[parent.turn]?.parent;
    // Bounded: a record can never loop, but a broken one must not hang the view.
    while (up && depth < 8) {
      depth += 1;
      up = turns[up.turn]?.parent;
    }
    out.set(id, { agent: parent.agent, caller: turns[parent.turn]?.parent?.agent ?? topAgent, depth });
  }
  return out;
}
