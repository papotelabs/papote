// The browser sign-in's logic (ui/SignIn.tsx draws it): the key being typed, whether a request is
// out, and what its answer said in words. The key lives only in this controller's signal until the
// request is made, then is dropped; api/session.ts keeps the session, never the key. (The browser's
// password manager may keep it: the field is one it can save and fill.)

import { createSignal, type Accessor } from "solid-js";
import { isHexToken, trimmedLower } from "../api/hexText";
import { lnt } from "../api/launchStrings";
import type { SignInResult } from "../api/session";
import type { NotReached } from "./browserAuth";
import { sit, type SignInStringKey } from "./signInStrings";

/** The words that say why `result` is not a sign-in; null for `ok`. */
export function signInError(result: SignInResult): string | null {
  // The same refusal the sign-in screen gives in place of the form (main.tsx).
  if (result.kind === "not-https") return lnt("browser.notHttps");
  const key: Record<Exclude<SignInResult["kind"], "ok" | "not-https">, SignInStringKey> = {
    "wrong-key": "error.wrong",
    "too-many": "error.tooMany",
    unreachable: "error.unreachable",
    unexpected: "error.unexpected",
  };
  return result.kind === "ok" ? null : sit(key[result.kind]);
}

/**
 * What the sign-in screen says first, from the notes the page before left (state/browserAuth.ts):
 * the session ended, or a sign-out could not reach the server. Undefined when there is nothing to say.
 */
export function signInNotice(ended: boolean, notReached: NotReached | null): string | undefined {
  if (ended) return sit("expired");
  if (notReached === null) return undefined;
  return sit(notReached === "everywhere" ? "everywhere.notReached" : "signOut.notReached");
}

export interface SignInController {
  key: Accessor<string>;
  setKey: (value: string) => void;
  busy: Accessor<boolean>;
  /** The refusal in words (with the wait left, while a blocked address waits), or null. */
  error: Accessor<string | null>;
  /** Whether the error is about the key typed (empty, misshaped, refused), as opposed to a notice or the server. */
  invalid: Accessor<boolean>;
  /** Seconds left of the wait the server asked for after too many attempts; 0 when none. */
  wait: Accessor<number>;
  /** Signs in with the typed key; calls `onDone` once signed in. One request at a time, none while a wait runs. */
  submit: () => Promise<void>;
  /** Stops the wait's timer; the screen calls it when it goes away. */
  dispose: () => void;
}

/** The controller; `signIn` is api/session.ts's, `onDone` starts the shell. `notice` is shown first (a session that ended). */
export function createSignIn(deps: { signIn: (key: string) => Promise<SignInResult>; onDone: () => void; notice?: string; autoKey?: string }): SignInController {
  const [key, setKey] = createSignal("");
  const [busy, setBusy] = createSignal(false);
  const [error, setError] = createSignal<string | null>(deps.notice ?? null);
  const [invalid, setInvalid] = createSignal(false);
  const [wait, setWait] = createSignal(0);
  let ticker: ReturnType<typeof setTimeout> | null = null;
  const dispose = (): void => {
    if (ticker !== null) clearTimeout(ticker);
    ticker = null;
  };
  // One second at a time, so the count follows the clock the screen runs on.
  const tick = (): void => {
    ticker = setTimeout(() => {
      ticker = null;
      const left = wait() - 1;
      setWait(left);
      if (left > 0) tick();
      else setError(null);
    }, 1000);
  };
  const startWait = (seconds: number): void => {
    dispose();
    setWait(seconds);
    tick();
  };
  const refuse = (words: string, aboutKey: boolean): void => {
    setError(words);
    setInvalid(aboutKey);
  };
  const submit = async (): Promise<void> => {
    // A second submit while one is out, or while the server's wait runs, does nothing.
    if (busy() || wait() > 0) return;
    // Trimmed and lowercased, then its shape checked here: a typo or a pasted word never reaches
    // the server, where each wrong key counts against the allowance of failures. Done without a
    // String method or a RegExp (api/hexText.ts): a replaced `trim` or `exec` would receive the key.
    const typed = trimmedLower(key());
    if (typed === "") {
      refuse(sit("error.empty"), true);
      return;
    }
    if (!isHexToken(typed)) {
      refuse(sit("error.shape"), true);
      return;
    }
    setBusy(true);
    setError(null);
    setInvalid(false);
    try {
      const result = await deps.signIn(typed);
      if (result.kind === "ok") {
        setKey("");
        deps.onDone();
      } else {
        refuse(signInError(result) ?? "", result.kind === "wrong-key");
        if (result.kind === "too-many" && result.retryAfterS !== undefined) startWait(result.retryAfterS);
      }
    } finally {
      setBusy(false);
    }
  };
  const words = (): string | null => (wait() > 0 ? sit("error.tooMany.wait", { seconds: wait() }) : error());
  // A key the page's address brought (a phone that scanned a pairing QR): used once, at
  // once, and dropped whatever the answer, so a refused one is not left in the field.
  if (deps.autoKey !== undefined) {
    setKey(deps.autoKey);
    // eslint-disable-next-line solid/reactivity -- a one-time start, not a reaction.
    void submit().finally(() => { setKey(""); });
  }
  return { key, setKey, busy, error: words, invalid, wait, submit, dispose };
}
