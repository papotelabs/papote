# Frontend performance principles

Rules for the app shell, the component library and plugin views: streaming must never slow typing or scrolling. The numbers are the ones code comments cite ("principle 6", "principle 12"), so they have gaps.

**Checked against the code on 2026-12-18.**

| No. | Rule | Where |
|---|---|---|
| 1 | Render progressively: a streamed Markdown text keeps showing its latest parse | [parsedMarkdown.ts](file:shell/src/state/parsedMarkdown.ts) |
| 5 | Fine-grained store: patches go through `produce`, so only the signals on their paths fire | [topics.ts](file:shell/src/api/topics.ts) |
| 6 | Batch live updates once per animation frame | [topics.ts](file:shell/src/api/topics.ts) |
| 7 | Debounce input work, never the echo | [searchParamSync.ts](file:shell/src/state/searchParamSync.ts) |
| 11 | A plugin view runs in a stoppable Web Worker; a failed one shows "view failed" with **Reload** | [plugins.ts](file:shell/src/state/plugins.ts), [RemoteView.tsx](file:shell/src/ui/plugins/RemoteView.tsx), [ViewFailed.tsx](file:shell/src/ui/plugins/ViewFailed.tsx) |
| 12 | Long lists are virtual; where not, off-screen rows skip layout with `content-visibility: auto` (still in the DOM, so not virtualization) | [VirtualList.tsx](file:shell/src/ui/lib/VirtualList.tsx), [dock/look.ts](file:shell/src/ui/dock/look.ts), [ActivityPane.tsx](file:shell/src/ui/frame/ActivityPane.tsx), [gitLook.ts](file:shell/src/ui/lib/git/gitLook.ts) |
| 12 | Relative times share one minute clock when their text cannot change within a minute | [minuteClock.ts](file:shell/src/ui/lib/meters/minuteClock.ts) |
| 13 | Markdown over 8 KiB, or with over 256 `[`, `*`, `_`, is parsed in a pool of two Web Workers; a parse past its budget (2 s + 4 ms per KiB) shows plain text | [markdownJob.ts](file:shell/src/state/markdownJob.ts), [markdownPool.ts](file:shell/src/state/markdownPool.ts), [markdown.worker.ts](file:shell/src/state/markdown.worker.ts) |

## Transport

Each view subscribes to a topic: a snapshot at `seq`, then patches with `seq` + 1, + 2…; a gap or a patch that does not fit subscribes again, up to 3 times (`MAX_RESUBSCRIBES`) in [topics.ts](file:shell/src/api/topics.ts). The server side is in [[Backend › Transport]].
