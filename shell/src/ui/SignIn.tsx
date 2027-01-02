// The browser's sign-in screen: shown instead of the shell when Papote runs as a page served by a
// remote papote-server and holds no live session (api/session.ts). One field for the access key
// (masked, in a real form, so a password manager can save and fill it: the key is a long random
// secret a person cannot remember) and Sign in. The logic is state/signIn.ts, the words
// state/signInStrings.ts.

import { Show, onCleanup, untrack } from "solid-js";
import { lnt } from "../api/launchStrings";
import { signIn } from "../api/session";
import { createSignIn } from "../state/signIn";
import { sit } from "../state/signInStrings";
import { Button, Heading, Stack, Text, TextField } from "./lib";
import { SIGNIN_ERROR, SIGNIN_FORM, SIGNIN_SCREEN } from "./signInLook";

/**
 * The sign-in screen's refusal for a page that is not https (and not this machine): the key would
 * cross the network in clear, so there is no form to type it in.
 */
export function SignInRefused() {
  return (
    <main class={SIGNIN_SCREEN} data-screen="sign-in" data-sign-in-refused="">
      <Stack gap={3}>
        <Heading level={1}>{sit("title")}</Heading>
        <p class={SIGNIN_ERROR} role="alert" data-sign-in-error>{lnt("browser.notHttps")}</p>
      </Stack>
    </main>
  );
}

/** The id of the error text, which the key field is described by. */
const ERROR_ID = "sign-in-error";

/** `autoKey`: the access key the page's address brought (api/hashKey.ts), signed in with at once and never shown. */
export function SignIn(props: { onDone: () => void; notice?: string; autoKey?: string }) {
  // Read once, at the screen's start: none changes while it shows.
  const form = untrack(() => createSignIn({ signIn: (key) => signIn(key), onDone: props.onDone, ...(props.notice === undefined ? {} : { notice: props.notice }), ...(props.autoKey === undefined ? {} : { autoKey: props.autoKey }) }));
  onCleanup(form.dispose);
  return (
    <main class={SIGNIN_SCREEN} data-screen="sign-in">
      <form
        class={SIGNIN_FORM}
        onSubmit={(e) => {
          e.preventDefault();
          void form.submit();
        }}
      >
        <Stack gap={3}>
          <Heading level={1}>{sit("title")}</Heading>
          <Text emphasis="low">{sit("lead")}</Text>
          <TextField
            label={sit("key.label")}
            type="password"
            autocomplete="current-password"
            autocapitalize="off"
            spellcheck={false}
            name="papote-access-key"
            value={form.key()}
            disabled={form.busy()}
            autoFocus
            onInput={(value) => { form.setKey(value); }}
            aria-invalid={form.invalid() ? true : undefined}
            aria-describedby={form.error() === null ? undefined : ERROR_ID}
          />
          <Show when={form.error()}>{(message) => <p id={ERROR_ID} class={SIGNIN_ERROR} role="alert" data-sign-in-error>{message()}</p>}</Show>
          <Button type="submit" tone="primary" disabled={form.busy() || form.wait() > 0}>
            {form.busy() ? sit("button.busy") : sit("button")}
          </Button>
        </Stack>
      </form>
    </main>
  );
}
