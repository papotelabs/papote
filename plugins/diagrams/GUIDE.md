# Diagrams

With this plugin added, a fenced `mermaid` or `salt` block is drawn as a diagram wherever Papote shows Markdown: files in the Files tab, Wiki pages, Dashboard notes, and your replies.

- Write a diagram as a fenced block: ` ```mermaid ` (a `flowchart`, `sequenceDiagram`, `classDiagram`, `stateDiagram-v2`, `erDiagram`…) or ` ```salt ` for a wireframe (`{+ … }` a framed group, rows on lines, cells separated by `|`; `[Button]`, `"text field"`, `^dropdown^`, `[X] checkbox`, `(X) radio`).
- A block that cannot be drawn shows its text with Mermaid's or the parser's reason under it: read it, fix the block.
- Mermaid runs with `securityLevel: 'strict'`: no `click` handlers, no HTML in labels, no links out.
