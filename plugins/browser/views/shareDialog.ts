// The share dialog (mockup 3a): the tab it shares, named, then a conversation, an access level and
// a duration. The agent then works in that tab itself, not a copy.

import { el, setProp, send, text, type Child, type ElementNode, type WireText } from "@papote/plugin/view";
import type { Candidate, ShareDraft } from "./tabsModel.ts";
import type { Words } from "./strings.ts";

export interface ShareDialogOptions {
  w: Words;
  /** The conversations to offer, already named. */
  conversations: readonly Candidate[];
  /** Why the conversations carry no titles, shown as a warning; `null` when nothing went wrong. */
  note?: string | null;
  /** The words that name the tab shared (tabParts.ts `tabWords`), a text node the caller may change. */
  tab: WireText;
  /** Whether it is the tab the person sees: else the dialog does not say "the one you see". */
  shown: boolean;
  /** Shares the draft: the failure's words, or `null` when it was done (the caller then closes the dialog). */
  submit: (draft: ShareDraft) => Promise<string | null>;
  close: () => void;
}

/** The dialog, open, with the first conversation chosen, read only, until stopped. */
export function shareDialog(o: ShareDialogOptions): ElementNode<"ui-form-dialog"> {
  const { w } = o;
  const draft: ShareDraft = { conversation: o.conversations[0]?.id ?? "", level: "read", duration: "untilStopped" };
  const submitLabel = () => w.t(draft.level === "read" ? "shSubmitRead" : "shSubmitControl");

  const body: Child[] = [];
  if (o.note) body.push(el("ui-callout", { tone: "warning", icon: "triangle-alert" }, [text(o.note)]));
  if (o.conversations.length === 0) {
    body.push(el("ui-text", { tone: "warning" }, [text(w.t("shNone"))]));
  } else {
    body.push(el("ui-select", {
      label: w.t("shConversation"),
      value: draft.conversation,
      options: o.conversations.map((c) => ({ value: c.id, label: c.title })),
    }, [], { change: (e) => { draft.conversation = e.value; refresh(); } }));
  }
  body.push(
    el("ui-radio-group", {
      label: w.t("shAccess"),
      value: draft.level,
      options: [
        { value: "read", label: w.t("shRead"), detail: w.t("shReadDetail") },
        { value: "control", label: w.t("shControl"), detail: w.t("shControlDetail") },
      ],
    }, [], { change: (e) => { draft.level = e.value === "control" ? "control" : "read"; refresh(); } }),
    el("ui-radio-group", {
      label: w.t("shDuration"),
      value: draft.duration,
      options: [
        { value: "untilStopped", label: w.t("shUntil") },
        { value: "turn", label: w.t("shTurn") },
      ],
    }, [], { change: (e) => { draft.duration = e.value === "turn" ? "turn" : "untilStopped"; } }),
    el("ui-callout", { tone: "warning", icon: "shield-alert" }, [text(w.t("shProfile"))]),
  );

  let submitting = false;
  const dialog: ElementNode<"ui-form-dialog"> = el("ui-form-dialog", {
    open: true,
    title: w.t("shTitle"),
    size: "regular",
    submitLabel: submitLabel(),
    cancelLabel: w.t("shCancel"),
    submitDisabled: draft.conversation === "",
  }, [el("ui-text", {}, [o.tab]), el("ui-text", { emphasis: "low" }, [text(w.t(o.shown ? "shSub" : "shSubOther"))]), ...body], {
    submit: () => { void submit(); },
    close: () => { o.close(); },
  });

  function refresh(): void {
    send(setProp(dialog, "submitLabel", submitLabel()), setProp(dialog, "submitDisabled", draft.conversation === ""));
  }

  async function submit(): Promise<void> {
    // A second press sent before `busy` reached the screen must not share past a warning not read yet.
    if (submitting || draft.conversation === "") return;
    submitting = true;
    send(setProp(dialog, "busy", true), setProp(dialog, "error", null));
    const failure = await o.submit({ ...draft });
    if (failure === null) return;
    submitting = false;
    send(setProp(dialog, "busy", false), setProp(dialog, "error", failure));
  }

  return dialog;
}
