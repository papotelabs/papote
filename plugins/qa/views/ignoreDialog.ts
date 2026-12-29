// The Ignore prompt: one `ui-form-dialog` that asks why a finding is ignored. Built once and opened
// for each finding. The reason is required (told in a toast when empty, as the toolkit wants a
// refusal told, with no line of its own in the dialog); a quick chip fills it.

import { el, send, setProp, setText, text, type ElementNode } from "@papote/plugin/view";
import type { Finding } from "../shared/types.ts";
import { TOAST, tell } from "./failures.ts";
import type { Key, Strings } from "./strings.ts";

const KIND_KEY = { bug: "kindBug", spec: "kindSpec", ui: "kindUi" } as const satisfies Record<Finding["kind"], Key>;
const CHIPS: readonly Key[] = ["chipIntended", "chipOutdated", "chipWontFix", "chipDuplicate"];

/** What the dialog does once a reason is given: answers whether the finding was ignored. */
export type IgnoreSave = (finding: Finding, reason: string) => Promise<boolean>;

export interface IgnoreDialog {
  node: ElementNode<"ui-form-dialog">;
  /** Opens it for `finding`, with an empty reason. */
  open(finding: Finding): void;
}

export function ignoreDialog(s: Strings, save: IgnoreSave): IgnoreDialog {
  let reason = "";
  let target: Finding | null = null;

  const aboutText = text("");
  const about = el("ui-text", { emphasis: "high" }, [aboutText]);
  const field = el("ui-text-area", { label: s.t("ignoreReason"), hint: s.t("ignoreReasonHint"), rows: 3 }, [], {
    input: ({ value }) => { reason = value; },
  });
  const chips = CHIPS.map((key) => el("ui-chip", { label: s.t(key) }, [], {
    press: () => {
      reason = s.t(key);
      send(setProp(field, "value", reason));
    },
  }));
  const dialog: ElementNode<"ui-form-dialog"> = el(
    "ui-form-dialog",
    { open: false, title: s.t("ignoreTitle"), submitLabel: s.t("ignoreConfirm"), cancelLabel: s.t("cancel"), size: "small" },
    [
      about,
      field,
      el("ui-row", { gap: 2, wrap: true }, chips),
      el("ui-text", { size: "small", emphasis: "low" }, [s.t("ignoreNote")]),
    ],
    {
      submit: () => void submit(),
      close: () => send(setProp(dialog, "open", false)),
    },
  );

  async function submit(): Promise<void> {
    const finding = target;
    if (!finding) return;
    const given = reason.trim();
    if (given === "") {
      tell(s, TOAST.ignore, s.t("reasonRequired"));
      return;
    }
    send(setProp(dialog, "busy", true));
    const done = await save(finding, given);
    send(setProp(dialog, "busy", null));
    if (done) send(setProp(dialog, "open", false));
  }

  return {
    node: dialog,
    open(finding) {
      target = finding;
      reason = "";
      send(
        setText(aboutText, ignoreAbout(s, finding)),
        setProp(field, "value", ""),
        setProp(dialog, "open", true),
      );
    },
  };
}

/** The line naming the finding in the dialog: its title and kind. */
export function ignoreAbout(s: Strings, finding: Finding): string {
  return s.t("ignoreOf", { title: finding.title, kind: s.t(KIND_KEY[finding.kind]) });
}
