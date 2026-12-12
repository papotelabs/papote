# Conversations and agents

## Conversations
The panel shows the workspace's conversations; the full page lists all, with cost and changes (✦). Using and changing a workspace happen in the same conversation. A conversation may also live **outside any workspace**, started from Home; the person moves it into one ([[App shell and workspace#Home]]). It has no plugins and no working folder until then.

### Conversation states
```mermaid
stateDiagram-v2
    [*] --> Awaiting: ✎ proposed by an agent
    Awaiting --> Working: person starts it
    [*] --> YourTurn: new conversation
    Working --> NeedsYou: ⏸ question or confirmation
    NeedsYou --> Working: answered
    Working --> YourTurn: ↩ something left for the person
    YourTurn --> Working: ◐ person sends a message
    Working --> Done: ✓ nothing left
    Done --> Ended: – closed
    YourTurn --> Ended
```
⏸ is counted by a badge.

The backend's `ConversationState` has five values: `your-turn`, `working`, `needs-you`, `done` and `ended` (`crates/papote-core/src/conversation.rs`, `bindings/ConversationState.ts`). The diagram's Awaiting (a conversation proposed by an agent, [[Learning from conversations]]) has no value in the code, and the engine never sets `done` itself.

**Who sets which.** The engine sets `working`, `needs-you` and `your-turn` as turns run; `ended` is also set by `papote.close` when the turn that called it completes. The **person** sets the others with `conversation.setState` `{ conversation, state }` → `{ conversation }` (`crates/papote-core/src/engine/lifecycle.rs`). The shell's menu items (`shell/src/state/conversationMenu.ts`) offer Mark done, Reopen and End conversation, those allowed from the state; while `working` or `needs-you` only End shows, disabled with "stop it first" or "answer it first".
- **Mark done** (`done`, from `your-turn`), **End** (`ended`, from `your-turn` or `done`) and **Reopen** (`your-turn`, from `done` or `ended`).
- Refused (`-32002`) while `working` or `needs-you`: the person stops the turn first (a waiting turn would otherwise go on in a closed conversation as soon as its card is answered). An ended conversation is reopened, not marked done (`-32002`). `working` and `needs-you` cannot be set (`-32602`). Setting the state it already has changes nothing.
- **Sending:** a message to a `done` conversation resumes it like one on `your-turn` (it goes `working`, then back to `your-turn`); a message to an `ended` one is refused (`-32002`, "reopen it first"). A `done` conversation outside any workspace may be moved like one on `your-turn`.

**Deleting.** `conversation.delete` `{ conversation }` → `{ undoMs }` hides the conversation at once: `set ["conversations", id]` to `null` on `conversations` and its workspace's topic (the snapshots' entries are `Conversation | null` for this; a client treats `null` as absent), and every method on it answers `-32001` from then on. `conversation.restore` `{ conversation }` → `{ conversation }` brings it back whole (messages, cards, a waiting turn and its card) within the **undo window, 10 s** (`undoMs`, the shell's Undo toast; `DEFAULT_UNDO_WINDOW_MS`, not a person's setting, [[Design principles#Limits are settings]]); after it, `-32002`, and once purged `-32001`. When the window ends the server purges it for good: its row in the SQLite store with its messages, turns, cards, attachments and saved command outputs, in one transaction. A deletion still pending when the server stops is **completed at the next start**, before anything else reads the store (an Undo belongs to the run it was offered in). Refused (`-32002`) while `working`; a conversation waiting on a card may be deleted. A deletion never touches the workspace folder, and a Claude Code session the conversation ran is left at Claude Code. Store: `conversations.deleted_at` (migration 14). **The shell keeps the conversation’s draft (its text and images) until the undo window ends** (`state/conversationDelete.ts`), so a restored conversation comes back as it was left; it forgets the draft then, or at once when a restore fails; a bulk delete does the same. The draft text is also kept in `localStorage`, so the first time Home’s conversation list loads in a session (`useConversations`, `state/client.ts`) the shell forgets the stored drafts of conversations that list no longer holds, and the setup notes of [[Prepared conversations]] with them.

### Rename
`conversation.rename` `{ conversation, title }` → `{ conversation }` lets the person give a conversation a title; the agent's `papote.rename` does the same inside a turn.
- **Core.** `Engine::rename_conversation` (`engine/lifecycle.rs`) checks the title with `housekeeping::parse_title`, the check `papote.rename` uses: trimmed, one line of 1 to 60 characters, not quoted, no final full stop. It holds the conversation as `set_state` does, commits the header and publishes it on `conversation/<id>`, `conversations` and the workspace topic. A rename sent while a finishing turn still holds the conversation (just after `your-turn` is published, while the loop notifies and settles what was handed to it) waits for the loop to let go and then applies, instead of answering `Busy`; a rename during a running turn (`working` or `needs-you`) is still refused with `-32002` Conflict. The same title changes nothing and publishes nothing. It works outside any workspace (only `conversations` is patched).
- **Errors.** A refused title or an unknown field: `-32602`. Unknown conversation: `-32001`. A turn `working` or waiting on a card (`needs-you`): `-32002` Conflict, since the run would write the old title back (`papote.rename` differs: it acts inside the turn). Server: `papote-server/src/conversation_rename.rs`, one arm in `core_methods.rs`.
- **Shell.** `Rename…` is in the conversation's ⋯ menu, the header's right-click menu and the list rows' right-click menu (so Home's panel too), through `ui/dock/RenameDialog.tsx` (a field with `maxLength` 60 and the refusal under it). While a turn runs the item shows disabled with its reason; the server's "Wait for the turn to finish, then rename." shows if a race gets past that. It is not in the bulk menu. Code: `state/conversationRename.ts`, `dockMenus.ts`, `ConversationMenu.tsx`, `RowMenu.tsx`.
- Tests: `engine/tests/lifecycle.rs` and `tests/lifecycle_ws.rs` (the three topics, refused titles, Conflict, outside a workspace), `conversationRename.test.ts`.

### Auto title
A conversation's first message gives it a title at once: its first line, cut at 60 characters (`Image` for images alone). A model then writes a better one beside the turn. **Server built 2026-12-09; the two settings are not shown in the shell yet.**
- **When.** Only for the turn whose message gave the title, and only when that message has text. Never for a conversation titled when it was made (`papote.call_agent`'s `new`, a learning run), a later turn, the demo provider, or with the setting off. The job is kept in memory: a restart before the answer leaves the first line.
- **Settings**, Papote-wide (`general.get` / `general.set`, [[Backend design]]): `autoTitle` (default on) and `autoTitleModel`, an `AgentModel` (default the `fast` tier). A tier is mapped on the conversation's provider as an agent file's is (the nearest mapped tier; none mapped: the conversation's own model); an exact `provider/model` runs there whatever the conversation's provider.
- **The call.** One call with no tools, effort `low` when the model takes one, 256 output tokens at most, the first 2,000 characters of the message. It is the side call Papote's compaction summarises with (`engine/side_call.rs`): on Claude Code a segment of its own in a new session, capped at $0.05. Its cost counts in the conversation, not in the turn.
- **The answer** is held to the rules of `papote.rename` once the quotes around it and a final full stop are taken off. A failed call or an answer that is no title is logged and the first line stays; the turn never waits on the call nor fails with it (the server drops the call after 90 s).
- **Never over another title.** The model's title is given only while the conversation still has the title its first message gave: a `conversation.rename` or a `papote.rename` made meanwhile stays.
- **Again after a compaction.** Compacting a conversation has a model write its title anew, by the same two settings and rules, and that one replaces whatever title it has ([[Agent protocol#The title afterwards]]).
- **Publishing.** Outside a running turn the header is saved and published as a rename's is. While a turn runs, the loop owns the record: the title is handed to it (its saves carry it) and only the title is published at once, `set ["conversation", "title"]` on `conversation/<id>` and `set ["conversations", id, "title"]` on `conversations` and the workspace topic; the loop's next save publishes the whole header.
- Code: `engine/auto_title.rs` (`Engine::auto_title`, awaited by the server for each turn it starts, `core_methods.rs` `spawn_auto_title`), `engine/signal.rs` (`offer_title`), `engine/run.rs` (`sync_title`), `crates/papote-core/src/general.rs`. Tests: `engine/tests/auto_title.rs`, `tests/auto_title_ws.rs`.

### Export
**Export conversation** (Lucide `download` icon) saves the conversation as a file, from `conversation.export` ([[Backend design#`conversation.export`]]): the shell writes the document under the result's `suggestedFileName`. It is in the header's ⋯ menu (`#cv-menu`), the list row's right-click menu and the header's right-click menu, in the Compact group, right after **Learn from this conversation** and before the divider above **Delete…**; its detail line reads "a file to attach to a pull request". It is not in the bulk menu.

It saves the file as a browser download (a Blob and an `<a download>`) under `suggestedFileName`; WebView2 puts it in Downloads. A native Save dialog is not used: the app grants only `dialog:allow-open` and has no file-writing path. Success toast: "Conversation exported as <name>."; failure: "The conversation could not be exported: …"; error -32001: "This conversation no longer exists."

**Built 2026-12-03**, backend method and shell item. Code: `shell/src/state/conversationExport.ts`, `shell/src/state/conversationExportToast.ts`, `ui/dock/ConversationMenu.tsx`, `ui/dock/dockMenus.ts`.

### Images in messages
A person pastes or drops an image into the composer, sees it as a thumbnail, removes it if wrong, and sends it with their text; the model reads it. It is how a screenshot reaches a conversation ([[Screenshot plugin]]).

#### The parts
| Part | What it does | Where |
|---|---|---|
| Message blocks | `Text`, `Thinking`, `RedactedThinking`, `ToolCall`, `ToolResult` and `Image { attachment, mime, width, height, size }`. The bytes never enter the message `body` | `crates/papote-core/src/message.rs` |
| Sending | `conversation.send` takes `{ conversation, text, attachments? }`; `text` may be empty when there are attachments | `crates/papote-server/src/rpc.rs`, `crates/papote-core/src/engine/send.rs` |
| Composer | A textarea, **Send**, paste, drop and an Attach button; the draft is per conversation: its text is also kept in `localStorage`, its images in memory | `shell/src/ui/dock/Composer.tsx`, `shell/src/state/drafts.ts`, `draftImages.ts`, `attach.ts` |
| A sent message | `MessageView` draws the images first, then the text | `shell/src/ui/dock/MessageView.tsx`, `MessageImages.tsx` |
| Store | The SQLite table `attachments` (`id` as `a_…`, `conversation_id`, `message_id`, `mime`, `width`, `height`, `size`, `created_at`, `bytes` BLOB), migration 15 | `crates/papote-store-sqlite/src/attachments.rs` |
| WebSocket | No size configuration, so tungstenite's defaults: a test pins 16 MiB per frame | `crates/papote-server/src/connection.rs`, `tests/hostile_rpc.rs` |
| Page security policy | `img-src 'self' data: https:`, no `blob:`: a `data:` image shows, a `blob:` one does not. `https:` is there for the Markdown images the person clicks to load (below, [[#Images in a reply's text]]) | `shell/index.html`, `crates/papote-app/tauri.conf.json`, tested in `shell/test/csp.test.ts` |

Why the bytes are in SQLite, in a table of its own: the engine rereads every message at every step and the conversation snapshot sends them all on `sub`, so a 5 MiB image inside the message would be reread and resent each time. Files in the workspace folder are no fit either: the folder may be in git, and a conversation outside a workspace has none ([[Backend design#Storage]]).

#### The flow
```mermaid
sequenceDiagram
    participant P as Person
    participant C as Composer (shell)
    participant S as Server
    participant D as Store (SQLite)
    participant M as Provider
    P->>C: Ctrl+V, drop, or Attach
    C->>C: check type and size, shrink if too big, make a thumbnail
    C->>S: attachment.add (one image, base64)
    S->>D: attachments row, message_id empty
    S-->>C: id, mime, width, height, size
    P->>C: text, Send
    C->>S: conversation.send { text, attachments: [ids] }
    S->>D: message with Image blocks, rows tied to it
    S->>M: history, image bytes loaded for the request
```

#### In the composer
- **Three ways in:** **Ctrl+V** on the message box, a **drop** on the composer, and the **Attach** button (`aria-label="Attach"`; it opens the system file picker for images, so a keyboard user has a way in).
- **Paste:** if the clipboard holds an image **and no text**, the image is attached and nothing is typed. With both (copying from a spreadsheet gives text and a picture) the **text wins** and the browser's paste goes on as usual. A pasted file that is not an image is ignored.
- **Drop:** the composer shows a dashed outline and "Drop an image to attach it" while one is dragged over it. Files that are not images are refused with "Only images can be attached for now".
- **Thumbnails** in a strip inside the box above the text: 64 px square, `alt` "Image 1 of 2, 1280×720 PNG", each with a **✕** (`aria-label="Remove image 1"`; Delete or Backspace on a focused thumbnail also removes it). Three states: *uploading* (a spinner), *ready*, *failed* (the reason on the thumbnail; ✕ still removes it). **Send is off while one is uploading.** Images that failed to upload do not count toward the limit of 8, and only ready ones are sent.
- **Send** needs text **or** at least one ready image. An image alone is allowed; a message of images only titles the conversation "Image" (`engine/send.rs`).
- **Where the draft lives:** the text in `drafts.ts`, per conversation, written to `localStorage` (`papote.draft.<id>`) after a short pause and read back the first time it is asked for, so a reload keeps it; the images in `draftImages.ts`, in memory only. A reload empties the images, and those it had uploaded are dropped by the server after 24 hours.
- **Typing during a send is kept.** When the send goes through, only what was sent leaves the draft: the text typed meanwhile stays (the draft whole, when it no longer starts with what was sent), and an image attached meanwhile stays too (`draftAfterSend`, `draftImages.sent`).
- **The start form** (a first message that has no conversation yet) holds its images in the page and uploads them once Start has made the conversation. Each image goes through the composer’s own check as it is added (`shrink` in `ui/dock/StartForm.tsx`, by its first bytes, then `prepareImage`): shrunk to the same limit, or refused with the reason, and the thumbnail is made from the shrunk copy, which is what Start uploads. A large file is never held whole as a `data:` URL.
- **A provider that cannot read images:** paste, drop and Attach are refused with "<Provider> cannot read images" (the demo); the check reads the model's `takesImages` from `conversation.choices`, as `takesEffort` is read. While the choices have not loaded, images are allowed. The server does not refuse images for a model with `takesImages: false`; the engine sends a placeholder instead.
- **Seeing before sending is the safeguard.** A screenshot may show a secret; Papote does nothing to the picture, as it blanks nothing elsewhere ([[Screenshot plugin]]). The thumbnail, opened larger by a click, is where the person sees it first.

#### Types and limits
By [[Design principles#Limits are settings]] these are defaults. The engine holds them (`Engine::with_image_limits`); there is no setting yet.

| Limit | Value | Why |
|---|---|---|
| Types | PNG, JPEG, WebP, GIF, **by the file's first bytes** (`attachment/sniff.rs`), never by the name or the declared type, which is ignored. SVG is refused (scriptable, and the API does not take it) | The Anthropic API takes exactly these four. A GIF counts as its first frame |
| Size of one image | 5 MiB of bytes; over it, the shell re-encodes as PNG, then JPEG (`shell/src/state/imageCodec.ts`), before it refuses | Base64 makes 6.7 MiB: under the API's 10 MB per image and one 16 MiB WebSocket frame |
| Pixels | The shell scales a longer side above **2576** px down to 2576 (`shell/src/state/images.ts`); the core refuses over 8000 px a side | 8000×8000 is the API's limit; the API itself shrinks larger images, so more only costs bytes |
| Images per message | 8 | Keeps one send readable and bounded |
| Unsent images | Purged at server start when older than 24 h (`UNSENT_KEPT_MS`) | A reload empties the draft’s images |

The core code is in `crates/papote-core/src/attachment/` (`mod.rs`, `sniff.rs`), `engine/attachments.rs`, `engine/send.rs`; the server's in `crates/papote-server/src/attachment_methods.rs`. A new not-found reason, `unknown-attachment` (`not_found.rs`, `bindings/NotFoundReason.ts`). Bindings: `Attachment*.ts`, `ImageMime.ts`.

#### Life of an image
- `conversation.delete` purges the rows with the conversation, in the same transaction as its messages (`crates/papote-store-sqlite/src/deletions.rs` lists the tables by hand), and `conversation.restore` still works inside the undo window because nothing was purged. An image **not sent** (`message_id` empty) is removed by `attachment.remove`, and by the server at its next start when older than 24 hours.
- **Files outside the database:** an outside provider may keep its own copy of an image. When a conversation is purged the engine (`engine/lifecycle.rs`) calls `OutsideAgent::forget_conversation` of each outside provider. Claude Code removes `<data dir>/claude-code/tmp/<conversation id>/`, where its `CLAUDE_CODE_TMPDIR` points; a sweep at server start removes the folders of conversations that no longer exist ([[Claude Code provider]]).
- The database grows with every image; nothing prunes sent ones and there is no cap on the total.

#### Methods
| Method | Params | Result |
|---|---|---|
| `attachment.add` | `{ conversation, mime, data, name? }`: `data` base64, **one image per call** | `{ attachment: { id, mime, width, height, size } }`. `-32602`: bad type, too big, corrupt, over the pixel limit; `-32001` unknown conversation; `-32002` ended conversation |
| `attachment.remove` | `{ attachment }` | `{}`; `-32002` once the image is in a message |
| `attachment.get` | `{ conversation, attachment }` | `{ mime, data }`, base64; only for an attachment of that conversation |
| `conversation.send` | `{ conversation, text, attachments?: AttachmentId[] }` | `{ turn }`; `-32602` for an id that is unknown, of another conversation or already sent |

One image per `attachment.add` so a frame stays under the limit and a failure names its image. The images of a message are tied to it in the same commit as the message, so a failed send leaves none half tied.

#### How a sent message shows it
- A user message draws its **images first**, then its text, in the order of the blocks. Each is a thumbnail within 240×180 CSS px, `alt` as in the composer; a click opens it larger in a dialog (`ImageDialog.tsx`). The bytes come from `attachment.get` as a `data:` URL (the policy has no `blob:`), fetched when the image is within 200 px of scrolling into view (`ui/dock/MessageImages.tsx`) and kept in a cache of about 48 MB of `data:` text, least recently used dropped first (`state/attachmentCache.ts`). While it loads, a box of the right proportions shows (the block has `width` and `height`).
- If the bytes are gone, "Image unavailable" shows in the same box.
- Other shell files: `ui/dock/DraftImageStrip.tsx`, `imageLook.ts`, `ui/lib/pickFiles.ts`.

#### What reaches each provider
Providers built: Anthropic, Claude Code and the demo (`Picked` in `crates/papote-server/src/provider_factory.rs`, [[Providers]]).

| Provider | What it does with an image |
|---|---|
| **Anthropic API** | `ModelRequest.attachments` carries the bytes of the images in the history; the engine loads them **only for a model that takes images** (`engine/images.rs`). `AnthropicPresentation` (`crates/papote-provider-anthropic/src/presentation.rs`) emits `{ "type": "image", "source": { "type": "base64", "media_type": …, "data": … } }` **before the text of its message**. Images are resent at every step, with the prompt cache as for text |
| **Claude Code** | The prompt is plain text on stdin. Only when the **new** message has images, the segment adds `--input-format stream-json` and writes **one** user line, text first, then the images, and closes stdin (`crates/papote-provider-claude-code/src/input.rs`, `command.rs`; `SegmentRequest.images` in `crates/papote-core/src/outside.rs`). A resumed session already holds earlier images; a fresh session's transcript names an earlier image as `[image 1280×720 PNG]` (`engine/outside_prompt.rs`). A corrupt image makes Claude Code emit a synthetic `API Error: an image in the conversation could not be processed and was removed` and carry on; **Papote fails the turn on that message** (`parse.rs`). Verified against the real CLI with `--session-id`, `--resume`, a 5 MiB image and Stop (`tests/live_images.rs`) |
| **Demo** | Calls no model and echoes; the composer refuses images (`takesImages` false). A history that holds one echoes "[image]" for it |

**Placeholders** keep a history valid when the model cannot see an image: `not_sent()` writes `[image 1280×720 PNG: not sent, this model cannot read images]` for a model that takes none (the person switched provider midway); `unavailable()` writes `[image 1280×720 PNG: unavailable]` for bytes the store no longer has, so a missing image does not fail the turn. Papote's record is whole; only the request changes.

**Capability.** `ModelOption` has `takesImages` (`crates/papote-core/src/choice.rs`, beside `takesEffort`); the chip and the composer read it from `conversation.choices`. Anthropic's models and Claude Code's four aliases (`default`, `opus`, `sonnet`, `haiku`) say true; the demo false.

#### Images in a reply's text
An image an agent writes in Markdown (`![alt](address)`) is not an attachment: the shell draws it from the reply's text, by the same rules as a `ui-markdown` document ([[Remote rendering#`ui-markdown`, a Markdown document]]). **Built 2026-12-12.** Code: `imagePolicy` and `messageMarkdown` in `shell/src/state/markdown.ts`, `shell/src/ui/dock/MessageMarkdown.tsx`, `shell/src/ui/lib/MarkdownImages.tsx`, `MarkdownFileImage.tsx`, `shell/src/state/workspaceImages.ts`.

| Address | What shows |
|---|---|
| A file of the workspace: a relative path (from the workspace's root, as a reply has no folder), `/x`, or `file:x` | Loaded at once, when its placeholder comes within 400 px of the window: read through the Files plugin's handler `file.image { path }` (the path resolved inside the workspace folder again, the type read from the first bytes, PNG, JPEG, GIF, WebP or SVG, over 2.5 MiB refused) and drawn as an `<img>` on a `data:` URL. An answer is kept 30 s. Without the Files plugin, or for a missing file or no image, the placeholder stays. A path above the root, another disk or a `file:` address of elsewhere is never loaded |
| `https:` | A button with the alt text and the host, loaded only when the person clicks it (a remote image tells its host who reads); the address is then shown wherever it is drawn again until the window closes. Sent without a referrer |
| Any other (`http:`, `data:`, `javascript:`, `blob:`…) | A placeholder with the alt text, never loaded |

- An image among a link's words stays a placeholder, since a click there follows the link.
- **While a reply streams**, every image is a placeholder; files load and `https:` buttons appear once it is settled.
- At most 64 images (`MAX_IMAGES`) load per reply, files and web images together; the rest are placeholders.

## Agents
- The Assistant is the main agent; plugins lend others (`runner.engineer`). Outside their plugin they are prefixed with its id; a workspace's own agents (`.papote/agents/`) have bare names ([[Agent protocol#Names of agents]]).
- The **conversation header** changes agent, provider, model and effort at any time, through **one combined chip** ([[Agent protocol#The agent chip]]); switching agent also takes the new agent's model and effort, unless the person set them; per-workspace defaults on Settings › Agents ([[Agent protocol#Settings › Agents]], [papote/generic#settings-agents](../../../.papote/design/papote/generic/settings-agents.html)).
- An agent can call another, even on another provider: a card with result and cost, nested ([[Agent protocol#Calling another agent]], [[Providers]]).
- It can ask a question, propose a plugin (add-plugin card) or propose a conversation ([[Learning from conversations]], [[Agent protocol#The core's tools]]).
- Plugin tool results are that plugin's cards; schedules and triggers start conversations too ([[Workflows plugin#Step kinds]], an `agent` step).

See [[Agent–user interaction]]. Mockups: [papote/generic#conversations-list](../../../.papote/design/papote/generic/conversations-list.html), [papote/generic#conversation-cards](../../../.papote/design/papote/generic/conversation-cards.html).

## Worktrees
Owned by the **Git plugin**, not the core. The core has a `conversation.workingFolder` slot, kind *one* per conversation ([[Plugin runtime#When several plugins fill one slot]]), filled by a `handler` ([[Plugin manifest#4. Contributions: one map keyed by slot id]]; methods in [[Core slot handlers#conversation.workingFolder]]). Git fills it with a worktree and Finish and merge; any plugin may fill it. With no filler the conversation works **directly in the workspace folder**. Copies live **inside the workspace folder** (e.g. `.papote/work/`), so the folder grant covers them.

- **Chosen at start**: an "Own working folder" switch, shown only if a filler exists, defaulting from a workspace setting; the folder is made **before the first turn** (`crates/papote-core/src/engine/working_folder.rs`), found again after a restart, and handed to every tool call.
- **Failure is a card, not a fallback**: the turn does not start; `working-folder-failed` offers **Retry** and **Work in the workspace folder** ([[Core tools and cards#working-folder-failed]]).
- **Close keeps the folder.** Deleting a conversation never touches it.
- The header shows the filler's label (e.g. `worktree fix/runner-restart`).
