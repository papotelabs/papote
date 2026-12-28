# Diagrams

With this plugin added, a fenced `mermaid` or `salt` block is drawn as a diagram wherever Papote shows Markdown: files in the Files tab, Wiki pages, Dashboard notes, and your replies.

- Write a diagram as a fenced block: ` ```mermaid ` (a `flowchart`, `sequenceDiagram`, `classDiagram`, `stateDiagram-v2`, `erDiagram`…) or ` ```salt ` for a wireframe (`{+ … }` a framed group, rows on lines, cells separated by `|`; `[Button]`, `"text field"`, `^dropdown^`, `[X] checkbox`, `(X) radio`).
- A block that cannot be drawn shows its text with Mermaid's or the parser's reason under it: read it, fix the block.
- Mermaid 13 runs with `securityLevel: 'stricter'`, which a block cannot change: no `click` handlers, no links out, no images from outside the document.
- Labels are text, not HTML: `<br/>`, `<b>`, `<i>`, `<u>`, `<s>`, `<sub>`, `<sup>` and Markdown strings (`` "`**bold**`" ``) format a label; any other tag shows as written.
- Not drawn: math (`$$…$$`) and Font Awesome icons (`fa:fa-…`) show as written; `look: handDrawn` and `layout: elk` fall back to the plain look and the built-in layout.
