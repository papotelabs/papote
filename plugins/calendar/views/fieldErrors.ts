// The event form's errors, each under its own field (wiki: UI guidelines › Patterns › Forms): what
// `checkDraft` finds wrong is set on every wrong field at once, and a field's error goes when the
// field is edited. Fields come and go (the times, the repeat's), built again from the draft: a field
// built while its error stands is built with it, and a field no longer shown loses its error.

import { send, setProp, type ElementNode } from "@papote/plugin/view";
import type { Field } from "./model.ts";

/** A field node that takes an `error`. */
type FieldNode = ElementNode<"ui-text-field" | "ui-text-area" | "ui-date-field" | "ui-time-field" | "ui-number-field">;

export class FieldErrors {
  private readonly errors = new Map<Field, string>();
  private readonly nodes = new Map<Field, FieldNode>();

  /** The props a field is built with: its standing error, if any. */
  props(field: Field): { error?: string } {
    const error = this.errors.get(field);
    return error === undefined ? {} : { error };
  }

  /** `node` is the field shown for `field` from now on. */
  shown<N extends FieldNode>(field: Field, node: N): N {
    this.nodes.set(field, node);
    return node;
  }

  /** These fields are no longer shown: their errors go with them. */
  gone(...fields: Field[]): void {
    for (const f of fields) {
      this.nodes.delete(f);
      this.errors.delete(f);
    }
  }

  /** Sets `field`'s error (none for undefined) on the field shown. */
  set(field: Field, error: string | undefined): void {
    if (this.errors.get(field) === error) return;
    if (error === undefined) this.errors.delete(field);
    else this.errors.set(field, error);
    const node = this.nodes.get(field);
    if (node) send(setProp(node, "error", error ?? null));
  }

  /** Every field's error at once: `errors` in the place of those shown before. */
  setAll(errors: Partial<Record<Field, string>>): void {
    for (const f of new Set<Field>([...this.errors.keys(), ...(Object.keys(errors) as Field[])])) this.set(f, errors[f]);
  }
}
