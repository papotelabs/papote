// The browser sign-in's logic (ui/SignIn.tsx draws it): the key being typed, whether a request is
// out, and what its answer said in words. The key lives only in this controller's signal until the
// request is made, then is dropped; api/session.ts keeps the session, never the key.

import { createSignal, type Accessor } from "solid-js";
import { isHexToken, trimmedLower } from "../api/hexText";
import { lnt } from "../api/launchStrings";
import type { SignInResult } from "../api/session";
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

export interface SignInController {
  key: Accessor<string>;
  setKey: (value: string) => void;
  busy: Accessor<boolean>;
  /** The refusal in words, or null. */
  error: Accessor<string | null>;
  /** Signs in with the typed key; calls `onDone` once signed in. One request at a time. */
  submit: () => Promise<void>;
}

/** The controller; `signIn` is api/session.ts's, `onDone` starts the shell. `notice` is shown first (a session that ended). */
export function createSignIn(deps: { signIn: (key: string) => Promise<SignInResult>; onDone: () => void; notice?: string }): SignInController {
  const [key, setKey] = createSignal("");
  const [busy, setBusy] = createSignal(false);
  const [error, setError] = createSignal<string | null>(deps.notice ?? null);
  const submit = async (): Promise<void> => {
    if (busy()) return;
    // Trimmed and lowercased, then its shape checked here: a typo or a pasted word never reaches
    // the server, where each wrong key counts against the allowance of failures. Done without a
    // String method or a RegExp (api/hexText.ts): a replaced `trim` or `exec` would receive the key.
    const typed = trimmedLower(key());
    if (typed === "") {
      setError(sit("error.empty"));
      return;
    }
    if (!isHexToken(typed)) {
      setError(sit("error.shape"));
      return;
    }
    setBusy(true);
    setError(null);
    try {
      const result = await deps.signIn(typed);
      if (result.kind === "ok") {
        setKey("");
        deps.onDone();
      } else {
        setError(signInError(result));
      }
    } finally {
      setBusy(false);
    }
  };
  return { key, setKey, busy, error, submit };
}
