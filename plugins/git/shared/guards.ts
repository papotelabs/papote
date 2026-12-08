// The checks the answers' readers share (`types.ts` for the Changes pane and the diff, `branches.ts`
// for the branch switcher): what a value is, and the part every refused write has.

export type Rec = Record<string, unknown>;

export const isRec = (v: unknown): v is Rec => typeof v === "object" && v !== null && !Array.isArray(v);
export const isNum = (v: unknown): v is number => typeof v === "number" && Number.isFinite(v);
export const isStr = (v: unknown): v is string => typeof v === "string";
/** `v` when it is a list of strings, else null. */
export const strings = (v: unknown): string[] | null => (Array.isArray(v) && v.every(isStr) ? v : null);

/** What every refused write answers: `reason`, the backend's sentence, and the remote when it names one. */
export interface RefusalBase {
  ok: false;
  reason: string;
  message: string;
  remote?: string;
}

/** The common part of a refused write, or null when `v` is not one. */
export function asRefusalBase(v: unknown): RefusalBase | null {
  if (!isRec(v) || v.ok !== false || !isStr(v.reason) || !isStr(v.message)) return null;
  const refusal: RefusalBase = { ok: false, reason: v.reason, message: v.message };
  if (isStr(v.remote)) refusal.remote = v.remote;
  return refusal;
}
