// A minimal PDF for the tests: one empty page per size given, with a correct cross-reference table.

/** A standard security handler whose user password is not empty: a reader asks for one. */
const LOCK = `<</Filter/Standard/V 1/R 2/O <${"ab".repeat(32)}>/U <${"cd".repeat(32)}>/P -4>>`;
const ID = `/ID[<${"01".repeat(16)}><${"01".repeat(16)}>]`;

/**
 * A PDF of empty pages of `sizes` (points), as Latin-1 text (one character per byte); `locked`, it
 * is encrypted with a password nobody knows.
 */
export function minimalPdf(sizes: readonly (readonly [number, number])[], locked = false): string {
  const objects = [
    "<</Type/Catalog/Pages 2 0 R>>",
    `<</Type/Pages/Kids[${sizes.map((_, i) => `${i + 3} 0 R`).join(" ")}]/Count ${sizes.length}>>`,
    ...sizes.map(([w, h]) => `<</Type/Page/Parent 2 0 R/MediaBox[0 0 ${w} ${h}]>>`),
    ...(locked ? [LOCK] : []),
  ];
  const lock = locked ? `/Encrypt ${objects.length} 0 R${ID}` : "";
  let text = "%PDF-1.4\n";
  const offsets: number[] = [];
  objects.forEach((body, i) => {
    offsets.push(text.length);
    text += `${i + 1} 0 obj\n${body}\nendobj\n`;
  });
  const xref = text.length;
  text += `xref\n0 ${objects.length + 1}\n0000000000 65535 f \n`;
  for (const at of offsets) text += `${String(at).padStart(10, "0")} 00000 n \n`;
  text += `trailer\n<</Size ${objects.length + 1}/Root 1 0 R${lock}>>\nstartxref\n${xref}\n%%EOF\n`;
  return text;
}
