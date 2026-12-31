// The question before a multi-line paste where the program did not ask for bracketed paste
// (wiki: Terminal widget, "Input", `warnMultilinePaste`): how many lines, the first of them, and
// Paste or Cancel. Cancel comes first and nothing is focused on Paste, so Enter does not send it.

import { For, Show } from "solid-js";
import { SCROLL_FOCUS } from "../ui/lib/scrollFocus";
import { Button } from "../ui/lib/Button";
import { Dialog } from "../ui/lib/Dialog";
import type { PasteQuestion } from "./clipboardControl";
import { TERM_PASTE_ACTIONS, TERM_PASTE_PREVIEW } from "./look";
import { t } from "./strings";

export function TerminalPasteDialog(props: { question: PasteQuestion | null; locale?: string; onAnswer: (send: boolean) => void }) {
  const lines = () => props.question?.lines ?? 0;
  const title = () => {
    const one = new Intl.PluralRules(props.locale).select(lines()) === "one";
    return t(one ? "term.paste.titleOne" : "term.paste.titleMany", { count: lines() }, props.locale);
  };
  const more = () => lines() - (props.question?.preview.length ?? 0);
  return (
    <Dialog
      open={props.question !== null}
      title={title()}
      size="regular"
      data-dialog="terminal-paste"
      data-lines={lines()}
      onClose={() => { props.onAnswer(false); }}
    >
      <p class="m-0 text-sm">{t("term.paste.body")}</p>
      <pre class={TERM_PASTE_PREVIEW} role="region" aria-label={t("term.paste.preview")} data-paste-preview="" {...SCROLL_FOCUS}>
        <For each={props.question?.preview ?? []}>{(line) => <>{line}{"\n"}</>}</For>
        <Show when={more() > 0}>{t("term.paste.more", { count: more() }, props.locale)}</Show>
      </pre>
      <div class={TERM_PASTE_ACTIONS}>
        <Button data-action="cancel-paste" onPress={() => { props.onAnswer(false); }}>{t("term.paste.cancel")}</Button>
        <Button tone="primary" data-action="confirm-paste" onPress={() => { props.onAnswer(true); }}>{t("term.paste.confirm")}</Button>
      </div>
    </Dialog>
  );
}
