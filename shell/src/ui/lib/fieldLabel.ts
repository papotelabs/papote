// Where a text field's label goes (`labelHidden`, ui/lib/fields.tsx). Pure: the tests read it.

/** Where a field's label goes: drawn `above` it, or its accessible `name` only when hidden. */
export function fieldLabel(label: string | undefined, hidden: boolean | undefined): { above: string | undefined; name: string | undefined } {
  return hidden === true ? { above: undefined, name: label } : { above: label, name: undefined };
}
