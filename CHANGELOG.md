# Changelog

All notable changes to Papote are listed here. The format follows [Keep a Changelog 1.1.0](https://keepachangelog.com/en/1.1.0/), and the project follows [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

Plugins keep their own release notes in their folders (for example `plugins/files/CHANGELOG.md`); this file covers Papote itself and the set of plugins it bundles.

## [Unreleased]

### Added

- **New workspace** offers Files, Git and Terminal to start with, ticked once the workspace has a folder. Before the workspace is created, it shows what each one asks for, and you can untick any of it; a plugin that could not be added is named with the reason, and **Retry** adds it without creating the workspace again.
- In a narrow window, a plugin's pane and its page take turns filling the work area: opening a file from the pane shows the page alone, with a **Back to …** button to the list, and focus follows each turn. Widening keeps what was typed, the scroll and the pane's width. Plugins get the same turns for their own split views: `ui-splitter`'s new `narrow` prop (`"first"` or `"second"`) and `narrow` event.
- A plugin's end action for a conversation's working folder may be marked `immediate` in its manifest: the shell then runs it at once, with no dialog. Git's **End and discard** uses it.
- **End and discard** (or **End and clean up**) in the End menu, a conversation's ⋯ or right-click menu, or an agent's card ends the conversation in one click, without the dialog. Its menu item has no "…", End reads **Ending…** meanwhile, and a refusal is shown in a toast with the conversation left open. A link with `?end=discard` still opens the dialog, so a link alone never discards work. Clicked as **End and clean up**, it deletes nothing if the worktree gained unsaved work since that title was shown: the red title comes back and a toast says why.
- In the end dialog, a press made while the plan is being refreshed runs only if the refreshed plan matches what was shown; otherwise the new plan is shown and a second press ends. A failed refresh turns the button off and says so above the fields, with Retry, and Cancel, Escape and ✕ work while the plan is being refreshed.
- **New workspace** also offers the **Dashboard**, first and ticked like the others once the workspace has a folder, so a new workspace opens on its Dashboard. What it asks for (its folder in the workspace, running automated notes, seeing the workspace's conversations) is shown before anything is created, like the others'.
- Plugins get a `grow` prop on `ui-row`: the row takes the free room of the row it is in, and in a row that wraps it goes to the next line as one block, as a growing text field does. The Browser toolbar uses it to keep its address bar and its menu together in a narrow window.

### Changed

- **Browser is no longer experimental**: the Marketplace lists it for everyone, and its tab stands after Terminal, among the stable plugins.

### Fixed

- **An agent's tab shows its title again**: in the Browser strip, the conversation's name pushed the title out and ran under the ✕. Now the name is cut first, down to its icon, and tabs keep their full width while the strip has room.
- **Stop sharing** in the Browser tab takes your tab back within about a second while an agent's call waits on it (a `wait_for`, a slow `open`, a `request_access` card), and the agent's call fails saying its access ended. It could wait for that call to end, or be lost after 15 s, and the tab list and the tab menu froze meanwhile. A plugin's runner now answers the calls a plugin only relays to Papote (the Browser tab's tab list and sharing, back, forward, reload) beside the call it is serving; Papote checks them exactly as before.
- Lowering a shared tab from control to read now stops the agent's control call already under way.
- An agent asking for access to your tab no longer fails after about two minutes while its card is still shown, and an **Allow** pressed after the agent's call ended grants nothing.
- The Browser's `open` waits at most 90 s for a page, under the call's own 120 s, so a slow page no longer ends as a plugin timeout and a restart.
- The Browser tab no longer shows a black block while a page loads when Papote is light and Windows is dark: the person's tabs now follow Papote's theme (`screencast.start` takes an optional `colorScheme`, and the shell sends it again when the theme changes). Agents' pages are unchanged.
- A browser tab's record says where a navigation under way goes (`loadingUrl`, absent when nothing loads), so a view reloaded while a tab loads can still show the address. An agent sees it only on its own page, or on a tab shared with it when the address is on the share's site.
- The top bar shows the workspace's name and branch whole (such as "QA look" and `feature/one` beside the folder chip in a 1280px window) before it cuts anything: the search field stays centred while there is room, then moves aside and narrows, down to its icon. In a narrow window the folder chip is cut with "…" instead of running past the edge. A detached HEAD's chip ends "detached" with "…" when cut, rather than clipping it mid-word.
- A worktree conversation with nothing to lose no longer offers a red **End and discard** because an earlier safety check went unanswered. The pane's badge counts the worktree being viewed, and counts again when that worktree changes. In a conflict, the focus moves to **Undo** after a choice and back to the first choice after Undo. Git History rows are read out with everything they show, refs and time included. A changed file's name keeps at least 8 characters beside large line counts, which shorten instead. An end option of a kind the shell does not know draws nothing.
- A plugin's error notification shows up to 600 characters instead of 200, ends with "…" when it is still too long, and offers **Investigate**, unless the plugin says there is nothing to look into. It also stays long enough to be read: 10 seconds, up to 30 for a long one.
- A new workspace with no plugin says "Nobody lives here yet" again, instead of saying its plugins lend no tab.
- A plugin whose new version asks for more permissions than you gave it no longer fails silently when the new version is read at start, without an update or a **Reload** (a plugin rebuilt while Papote was closed, or the dev loop's plugins). Papote now lists what is missing so you can be asked, and grants nothing until you confirm. What you left unticked, removed or dismissed is not asked again, unless a later version asks for something new. A permission already covered by a wider one you granted (a folder holding the one asked, a host matching a `*.` pattern) is no longer asked for after an update or a Reload either.
- Granting the new permissions of an installed plugin whose files changed on disk outside an update no longer accepts those files.
- In the top bar, the workspace's name and the Git branch after it no longer overlap in a narrow window, and the name is shown whole whenever there is room for it, instead of being cut beside empty space.
- In a 1280px window, a tab's side pane (Git's Changes and Review) now stands beside the tab rather than above it, and once stacked in a narrow window, the line between the pane and the tab can be dragged to share the height.
- In Git's Review pane, the line of keys is no longer drawn over the file list when the pane is short: the pane scrolls instead. In a narrow window, a diff keeps a readable height, and the page scrolls.
- A diff of a new or deleted file no longer shows an empty removed or numbered line on the side with no text.
- A diff too large to compare now says how large it is and where the limit lies.
- The **End** button beside Send, in a conversation with its own worktree, now offers the ways to end it (merge, push, discard…) instead of ending it at once.
- A setting saved at once now says "Saved." next to the setting changed, rather than at the bottom of a long form.
- A growing text field with an error no longer shrinks.
- In a picker's or a branch list's filter, ArrowDown moves to the list and Enter picks the first match. A branch's favourite star is pressed with Shift+Enter from the keyboard.
- The top bar shows a branch name such as `feature/one` whole in a 1280px window, and `main` beside **Publish**.
- Accessibility: the diff can be scrolled from the keyboard, Dashboard lists whose rows hold links are read as such, and "Grant again" buttons are named by their visible words.
- A new workspace with the name of a deleted one no longer opens the deleted workspace's ended terminals, pointing at its old folder. Deleting a workspace now also removes what its plugins kept for it on this computer (Terminal's tabs and custom profiles, Runner's history and script approvals, each plugin's data and cache); what earlier deletions left is removed when a workspace of the same name is created. Its conversations are still kept, moved to No workspace.
- **Browser: a tab you share with an agent answers for the shared site only, even when it moves during the agent's call.** If the tab is on another site when the call runs (you browsed on, the page moved itself, or the agent's own click left the site), the agent gets nothing of that site (no text, title, address or screenshot), only a message naming the shared site; `wait_for` stops as soon as the tab leaves the site.
- **Browser: an agent's page no longer reaches this computer's services through `localhost.`** (with a trailing dot) from a public page: it counts as `localhost`, as the other checks already read it.
- **Browser: a host added with Always allow is still refused when it leads to a private network address.** The card now writes it to **Other hosts agents may open** as `docs.rs (from a card)`; a host you type there yourself (and every entry saved before) keeps opening private addresses, as the setting says. Delete the mark to make a row your own.
- **Browser: the person wins over an agent's input on every field of the tab.** While you typed in a tab in the last 3 seconds, an agent's click, type or press there is refused, on your field or any other one (moving the focus would take your next keys), and it is checked again right before each focus and key, not only when the agent's call began.
- **Browser: an agent's `open` on a tab you share refuses a window size or `localStorage`** with a clear message, where it was accepted: your tab keeps its size and storage.
- **Browser: an agent's call stopped halfway lets go of the keys and mouse button it held**, and a page stopped while it was being made no longer leaves a blank window behind.
- **Browser: an agent listing the tabs no longer ends its own share** when it reads the tab on an old address while the tab is busy.
- **Browser: the access card keeps the end of a long site name** (`…example.co.uk`), the part that says whose site it is, where it cut the end off.
- **Browser: a page's words quoted in an error an agent gets are marked untrusted**, as the page's text already is.
- **Browser: an agent's page no longer gets a site's pages from a service worker your own browsing installed.** Such a worker answered the agent's page itself, where Papote's checks never saw the request; the agent's page now always asks the network. Your own tabs keep using the worker.
- **Browser: a `browser:` link with a `\` in its address is refused**: a browser reads `\` as `/`, so its chip could name another site than the one it opens.
- With **Ollama**, the model no longer forgets the earlier turns of a conversation. Ollama ran every call with its small default context (4,096 tokens on a 16 GB GPU) and silently dropped the start of anything longer. Papote now gives each call a context large enough for the conversation and the answer, up to the model's own maximum, and keeps that size so the model is not reloaded between turns. A conversation too long for the model now stops with "context full", where you can compact it or switch model, instead of being cut without a word. A large context takes more memory: a model that no longer fits on the GPU runs partly on the processor, slower.
- In the **Browser** tab, many open tabs no longer shrink until their icon and × pile onto the next tab, where a click on × closed the wrong one. Each tab keeps room for its icon, a few letters and its ×, then the strip scrolls sideways; the current tab stays in view, also after you close another, and **New tab** stays at hand.
- Clicking a web link in a reply no longer logs a warning about computations that are never disposed, a small leak at each click.

## [0.2.1] - 2026-12-30

### Changed

- The 25 bundled plugins are rebuilt for Papote 0.2.1: Anthropic API 0.1.7, Browser 0.3.4, Calendar 0.1.5, Claude 0.1.21, Dashboard 0.2.5, Diagrams 0.1.20, Docker 0.0.22, Files 0.15.9, Gemini 0.1.7, Git 0.6.5, Mammouth 0.1.6, Map 0.1.5, Mistral 0.1.6, Mockups 0.1.20, Monitor 0.1.20, Ollama 0.1.8, OpenAI 0.1.4, Runner 0.2.5, Rust 0.1.6, Screenshot 1.0.20, Security 0.1.6, Terminal 0.2.5, TypeScript 0.1.6, Web search 0.1.4 and Wiki 0.3.20.

### Fixed

- Papote starts on a freshly installed Windows. 0.2.0 needed the Microsoft Visual C++ runtime, which Windows does not include, and stopped with "its server stopped while starting (exit code: 0xc0000135)" on a computer where no other program had installed it. If you have that message, download and install this version over the old one.
- When a Windows component Papote needs is missing, it says so, with what to do, instead of trying again and showing a code.
- When Settings cannot be opened, the error is shown in its place, with **Reload**, and the conversation stays on screen. Both went blank before.

## [0.2.0] - 2026-12-29

### Added

- **Remote backend** (experimental, Settings › Experimental): run Papote's server on another machine and reach it from the app or a browser, a phone's included, with push notifications in the browser.
- **Web search**, a new bundled plugin (experimental): agents search the web through the Brave Search API, with your own key.
- **Map** and **Calendar**, two new bundled plugins (experimental): the workspace's places on an OpenStreetMap map, and its events, repeating ones included, by month, week or agenda, each with a Dashboard panel.
- **Browser** (experimental): several tabs, and a tab shared with an agent to read or to control. Agents can ask for a tab, check a page's layout and record a video.
- **Git**: a Review screen that compares any two branches, worktrees or conversations, one file at a time, and **See diff** in a conversation's menu.
- **Files**: PDF documents, open tabs that come back after a reload, and an editor with the language features the Rust and TypeScript plugins lend.
- **Dashboard**: twelve new panels across the plugins.
- **Search (Ctrl K)** is redesigned: results by kind, a best match, recent items, and conversations found by the text of their messages.
- **Conversations**: agents can start conversations that run at once, on their own budget, and show you files in a card; a button beside the bell lists the conversations working or waiting for you.
- **Question cards**: paste or drop images into an answer, and leave a question unanswered.
- **Marketplace** (experimental): plugins made outside Papote, built from a reviewed commit, with a **Reviewed by Papote** mark.
- **Home** hands a new workspace to an agent that sets it up with you.
- **OpenAI** as a provider: Papote calls OpenAI's API itself with an API key (`OPENAI_API_KEY`, else the key typed in the OpenAI plugin's settings, kept in Papote's secret store), offers the chat models the API lists with their effort, and maps the tiers to GPT-5 mini, GPT-5.1 and GPT-5.2. A new bundled plugin, **OpenAI** (experimental), shows its state, key, models and prices on a tab and a Dashboard panel. Built from OpenAI's documentation and not yet tried against the real API.

### Changed

- A review of every screen: clearer words, failures told in notifications, and better use on a phone and with a keyboard.
- Conversations and long lists open faster.
- Notifications stand at the top right, where they no longer cover the newest lines of a reply.
- Any agent may ask you for a tool it is missing.
- **Agents ask you less than before: check your approval level.** The approval level says when an agent must stop and ask you on a card. Two of the four built-in levels ask less after this update, in every workspace where you had not edited them. Rows that **Always allow** added do not count as an edit.
  - **Only most important** (the level you have if you never chose one) no longer asks before an agent uses a medium tool (a Git commit, reading an email), uses a plugin's tool for the first time, calls another agent, opens a web page, changes an ordinary setting, gives a plugin a small or medium permission, or adds a small or medium tool to its conversation. When an agent asks for your go-ahead by itself, it now gets it at once. This level still asks before a large tool (a Git push, deleting a file), a large permission for a plugin, adding a large tool, adding a plugin, deleting a workspace, a message to another conversation, a change of the security settings or to a level that asks less, and a command that reaches a new host.
  - **Never ask** now shows no card for any of these. It used to ask before a large permission for a plugin, adding a large tool, adding a plugin, deleting a workspace, a message to another conversation, a change of the security settings or to a level that asks less, and a command that reaches a new host. What you put on **Always deny** is still refused.
  - **To be asked as before:** if you used *Only most important*, choose **Ask for shells**. It asks before all of the above except opening a web page, and also before shells and build tools. For web pages too, add a rule to it in Settings › Agents & models › Approval levels: *Open a page*, `*`, *Ask*. If you used *Never ask*, choose **Only most important**, which also asks before large tools. You choose a conversation's level in its agent chip, and the level new conversations start with in Settings › Agents & models › Agent defaults.
  - **A level you edited, or made yourself, keeps its rows.** If none of them asks, it gets three new ones at the top, so that it still asks before a large permission for a plugin, deleting a workspace and adding a large tool, as it did in 0.1.17. It then also asks before a large tool that none of its rows allows. If you want that level to ask nothing, remove the three rows; you may have to do so if you made it in a 0.2.0 beta.
- **Files saves by itself:** a file you edit in the Files tab is saved a second after you stop typing, and at once when you leave it. This is on for everyone after the update, even if you had chosen *Off*. To turn it off, choose *Off* in Settings › Plugins › Files › **Auto save**, in each workspace.
- **No limit on how many Claude Code processes run at once.** The limit was 4, and further conversations waited for their turn; now they all start at once, which can use more memory. The same goes for Codex and Gemini. A workspace whose limit was 4 now has none, even if you had typed that 4 yourself; any other limit you set is kept. To set one, use **Processes at once** in Settings › Workspace › Limits.
- A conversation's worktree item in its right-click menu now reads **Switch to branch / worktree**.
- Test runs cost agents far fewer tokens. A Vitest run is summed up however it was started (`npm test`, `pnpm test`, `node …`): a few lines when it passes; when it fails, the counts, then each distinct error with one example test, its place and how many tests share it. `papote.trim_log` puts real failures first and joins repeated lines. Colour codes no longer reach the model; the saved output keeps them.
- A test command that exits with an error is never shown to an agent as a pass, even when the test summary names no failure.
- A Markdown document (a README in Files, a wiki page) draws the common HTML GitHub READMEs use (centred blocks, images with a size, links, `<details>`, `<kbd>`, simple tables) and GitHub's alerts (`> [!NOTE]`), instead of showing the tags as text. Scripts, styles, frames and any other tag still show as text, and web images still load only on a click.
- The permissions you give a plugin stay with the copy you gave them to. Another copy with the same id (from another folder, another source or another file), or a plugin that gained a backend since, does not run until you remove it from the workspace and add it again; its page says why. A plugin is not installed while a local folder already provides it.
- The 25 bundled plugins are rebuilt for Papote 0.2.0: Anthropic API 0.1.6, Browser 0.3.3, Calendar 0.1.4, Claude 0.1.20, Dashboard 0.2.4, Diagrams 0.1.19, Docker 0.0.21, Files 0.15.8, Gemini 0.1.6, Git 0.6.4, Mammouth 0.1.5, Map 0.1.4, Mistral 0.1.5, Mockups 0.1.19, Monitor 0.1.19, Ollama 0.1.7, OpenAI 0.1.3, Runner 0.2.4, Rust 0.1.5, Screenshot 1.0.19, Security 0.1.5, Terminal 0.2.4, TypeScript 0.1.5, Web search 0.1.3 and Wiki 0.3.19.

### Fixed

- The cost shown for Claude Opus 5.6 was four times too high.
- A conversation opens at its last message, and a small scroll up from its end stays where you put it.
- An agent that sends a message to another conversation and waits for the answer now gets it even when the message is read, or its reading fails to save the first time, just as the agent looks: it is no longer told that the conversation is gone or that the message was taken back.
- On macOS and Linux, when the disk cannot confirm a change to the secret store, Papote keeps the change and its key and says that it may not survive a power cut. Before, moving from a master password to the system's keychain could lose every secret, and a changed master password could come back.
- The workspace configurator now says when a timer it builds really runs: only while Papote is open and, after a restart, only once the workspace's plugin has been started again. It used to promise that the timer runs whenever Papote is open.
- With Claude Code, Codex or Gemini, the tools an agent gains during a turn reach it at its next step, as the call's result says, instead of with the person's next message: a plugin added with no card (approval level Never ask), a plugin read again from its folder or restarted whose tools changed, and what an agent it called added. The call's result waits until that plugin has started, the compile of its component included, and Stop ends the wait. A call that changes no tool starts no new model call.
- **Reviewed by Papote** shows on a plugin you have only when that copy came from the Papote catalogue, at a version that was reviewed: no longer on a local folder or a file that uses the same id. The catalogue's own offer beside it keeps the mark.
- Installing or updating a plugin from a source names the publisher the source signed for, not the one the package claims, and says that the publisher is not verified when the source names none. Before you install a file or a folder, the publisher it claims is marked as not verified.
- A plugin's long call that reports its progress is no longer ended as silent when a report came in time but Papote, on a busy computer, read it just after the time limit.
- A conversation with the Gemini CLI whose session the CLI no longer has starts a new one from the saved messages, instead of waiting for ever.
- **Allow once** on a browser tab now ends with the turn even when the turn is stopped, fails or pauses at its cap.
- An agent given one of your browser tabs reads only what the shared site logged there, not what sites visited before did.
- The Browser tab shows, closes and copies only its own workspace's agent pages, and a new tab, when no browser runs yet, starts the one that workspace chose.
- A long video of a page that never stops moving is saved, instead of being lost at the end.
- A browser recording or screenshot saved in the workspace never writes through a link planted at its file's name.
- Pages agents open can no longer use WebRTC, which could reveal the computer's addresses, except briefly in a new window such a page opens, until Papote closes it. In your own tabs, a video call now needs a relay server.

### Security

- Ways a plugin could get out of its sandbox, or an action could get past the approval level, are closed. Updating is recommended.
- Staging, switching a branch and amending a commit in the Git plugin no longer run programs configured by a repository nested in the workspace's.
- The Gemini CLI now runs in a folder of Papote's own, not in the workspace's folder, so a repository's files no longer configure it. An older Gemini conversation starts a new session of the CLI at its next message, from the saved messages.
- Git's status, diffs and history no longer look inside a repository nested in the workspace's with that repository's own configuration. A nested repository's edits that are not committed no longer mark it as changed; one at another commit still shows.

## [0.1.17] - 2026-12-18

### Added

- Five new providers. **Anthropic API** (an API key billed per token, with thinking, prompt caching, the models the API lists and retries on overload), **Mistral** and **Mammouth** (API keys, models listed with their prices) run in Papote itself; the **Gemini CLI** and the **OpenAI Codex CLI** run as Claude Code does, with Papote's tools and approval levels. Gemini and Codex were built from their documentation and not yet tried against the real CLIs.
- Four new bundled plugins, a tab and a Dashboard panel each: **Anthropic API** (where the key is, models, rate limits, API status; its tab is hidden until turned on, and placed after Claude's), **Gemini** (the CLI's version, sign-in and Google Cloud's status), **Mistral** and **Mammouth** (state, key, models, prices), each with its API key setting kept in Papote's secret store.
- **Explain** under every card and every finished tool call: a fast model says in plain words what it is about, what each choice would do and its risk, or what the call did. Its cost counts in the conversation.
- **Investigate** on error messages (toasts, bell notices, failed cards and tool calls, plugin views, settings pages): it starts a conversation that sends the error with where it showed.
- **Ask about these lines** in the Files editor's and the Git diff's right-click menu: it opens the conversation that wrote the selected lines with a prepared, unsent question, or drafts a new one.
- Git: a **Review** pane (a pull request, two branches or a folder against a branch, file by file, with Reviewed marks), a change map beside the diff's scroll bar, and **Compact folders** in the Changes tree.
- A fourth way to end a conversation's worktree: **End, push and open a pull request**, for a remote on github.com.
- Runner: a script that needs your OK can be allowed from a card in the conversation, and an agent may allow one itself when the approval level lets it.
- Terminal: agents can type into a session and read what it prints (`terminal.write`, `terminal.read`); writing asks as a shell does.
- **Copy** at the top of every right-click menu while text is selected.
- Connected accounts, behind Settings › Experimental: sign in to Google, Microsoft or Meta once in Settings › Security › Connected accounts, and grant a plugin an account's scopes; plugins never hold the token.

### Changed

- A conversation's worktree item in its menus now reads **Switch to branch**, and **Back to main** once the tabs show it.
- The provider plugins Anthropic API, Codex, Gemini, Mammouth, Mistral and Ollama are now experimental: the Marketplace lists them only while "Experimental plugins" is on in Settings › Experimental. A workspace that already added one keeps it.
- Terminal is no longer experimental: the Marketplace lists it for everyone.
- When Git's branch chip cannot read the branch, it says **Branch not read**, with the reason and **Refresh** in its dropdown.
- A plugin tab's scroll bar sits at its pane's edge (the Wiki page and tree, Mockups, the Runner's list).
- The 21 bundled plugins are rebuilt for Papote 0.1.17: Anthropic API 0.1.1, Browser 0.1.15, Claude 0.1.15, Dashboard 0.1.18, Diagrams 0.1.15, Docker 0.0.16, Files 0.15.4, Gemini 0.1.1, Git 0.5.1, Mammouth 0.1.1, Mistral 0.1.1, Mockups 0.1.15, Monitor 0.1.14, Ollama 0.1.2, Runner 0.1.14, Rust 0.0.16, Screenshot 1.0.15, Security 0.0.16, Terminal 0.1.14, TypeScript 0.0.16 and Wiki 0.3.15.

### Fixed

- A card left waiting after a refused plugin call or program now puts the conversation to "needs you" and rings the bell once, instead of showing it "working" until the turn ends.
- Git's branch chip no longer says "Branch unknown" while a conversation's worktree is shown in the tabs.

## [0.1.16] - 2026-12-18

### Added

- Any file can be attached to a message, not only images: with the paperclip, Ctrl+V (files copied in Explorer) or a drop, up to 50 MB. The agent gets its path under `.papote/attachments/`; the sent message shows a file chip.
- A new bundled **Ollama** plugin: a tab and a Dashboard panel showing whether the local Ollama server runs, its version, the local models and the ones loaded now. It reads only http://127.0.0.1:11434.
- Right-click in a text field shows spelling suggestions from the Windows spell checker, and **Add to dictionary**.
- A conversation with its own worktree has **Show its worktree in the tabs** in its menus, so Files, Git, Wiki and the other tabs show its work; **Show the main checkout in the tabs** goes back.
- The Git branch chip: Favorites and the 5 most recent branches at the top of its dropdown, and a right-click menu with Fetch, Pull, Push (or Publish branch), New branch… and Refresh.
- A Dashboard panel can be moved to another dashboard from its menu.
- A Runner script can be marked **Runs in the agent's worktree**: an agent working in its own worktree then runs it there, as a run of its own. Those runs are stopped when the worktree ends.
- The Settings agent can change a conversation's approval level, or an agent's default one, on a single card that lists what stops asking.

### Changed

- **Approval levels belong to each workspace.** Each workspace has its own copy, made from a template when it is created, plus an **Always deny** list. Papote's own permissions (the programs and hosts `papote.run_trimmed` may reach) are now judged by the approval level: their card offers Allow once, Always allow and Never. Settings › Security › Permissions is gone; its address leads to Approval levels. Each workspace's existing changes and blocked items carry over.
- New workspaces have no per-turn cap on steps or cost (0 means no cap). Existing workspaces keep theirs.
- Conversation rows show the agent, model, effort, approval level and, in its own worktree, the branch, with real values instead of "default". Claude Code's "default" model is named by the model that actually ran.
- **End and discard** reads **End and clean up**, not in red, when it would lose nothing (every commit is on another branch or remote and no file is uncommitted).
- The end form of Git's finish card opens under the card, in the conversation, instead of in a dialog.
- The Dashboard's switcher in its header is drawn as a segmented control, and a panel's move handle shows a grip.
- The 17 bundled plugins are rebuilt for Papote 0.1.16: Browser 0.1.14, Claude 0.1.14, Dashboard 0.1.17, Diagrams 0.1.14, Docker 0.0.15, Files 0.15.3, Git 0.4.3, Mockups 0.1.14, Monitor 0.1.13, Ollama 0.1.1, Runner 0.1.12, Rust 0.0.15, Screenshot 1.0.14, Security 0.0.15, Terminal 0.1.13, TypeScript 0.0.15 and Wiki 0.3.14.

### Fixed

- A permission card raised while a plugin's tool runs now puts the conversation to "needs you" and rings the bell, instead of leaving it "working" while it waits.
- On Windows, a program Papote starts that fails to start no longer shows a blocking "Application Error" box.
- Ending a worktree no longer stops with "nothing is staged" when the only change Git lists is a file's line endings.

## [0.1.15] - 2026-12-17

### Added

- A conversation's tags can be edited from its menu (the conversation's own menu and its row in the list), in a dialog.
- Settings › General's **Check now** asks whether to check the plugins too (Papote and plugins, Papote only, or Cancel); when plugin updates are found, it offers **Update all**.
- Agents can list the workspace's conversations with `papote.list_conversations` (titles, tags, state, dates and working folder, filtered by tag or title), and `papote.tag` can now tag another conversation of the same workspace by its id. The list updates at once.
- A conversation an agent prepared can be set up in full on its review panel before **Send**: its title, agent, provider, model, effort, approval level, working folder (the workspace's, its own, or shared with the agent that prepared it) and tags. **Reject** deletes it (with Undo) and tells the agent that prepared it, with your reason; that agent's card then shows Rejected.

### Changed

- Plugin updates need only **Updates** (Settings › Experimental), no longer **Remote marketplace** too. Browsing and installing plugins from remote sources still needs Remote marketplace. PRIVACY.md lists the plugin update check on its own.
- Approval levels and Risk sizes moved under Settings › Agents & models.
- The 16 bundled plugins are rebuilt for Papote 0.1.15: Browser 0.1.13, Claude 0.1.13, Dashboard 0.1.16, Diagrams 0.1.13, Docker 0.0.14, Files 0.15.2, Git 0.4.2, Mockups 0.1.13, Monitor 0.1.12, Runner 0.1.11, Rust 0.0.14, Screenshot 1.0.13, Security 0.0.14, Terminal 0.1.12, TypeScript 0.0.14 and Wiki 0.3.13.

### Fixed

- **End and merge** of a conversation's worktree no longer fails with "did not answer within 120 s": the plugin runner cut the call at 15 s while Papote still waited for it.
- Ending a worktree on Windows after `pnpm install` no longer fails with "Directory not empty", and never deletes files outside the worktree through pnpm's junctions (Git plugin 0.4.2).
- A plugin's optional program that is granted but not installed (ripgrep for Files, for example) is reported as missing, with **Detect again**, instead of raising a "refused by the sandbox" card at every run.
- The Dashboard's fixed-height panels fill their whole height, rather than leaving an empty area below a long Todos or Note list.

## [0.1.14] - 2026-12-16

### Added

- A conversation can work in its own Git worktree (`.papote/work/<name>`, on a branch `papote/<name>`), so several agents can work at once without touching each other's files. Turn on **Own working folder** for it. It ends by merging into the current branch, pushing to a branch or discarding, from the End menu or the card the agent leaves with `git.finish`. The Files tab follows the worktree you pick in the Git branch chip.
- Agents can open a GitHub pull request with `git.create_pull_request`. The conversation's approval level asks you first, and the **Git token** needs the **pull requests: write** permission.
- Automated notes on the Dashboard: a Note panel can run a saved prompt with an agent you pick, by hand, every N hours, at Papote's start or daily at a set time. The agent's last message replaces the note's text, which is kept on this computer, outside git. You approve each automation before it runs. It runs unattended: anything that would ask you is refused. They are listed under Settings › Automations.
- An agent can send a message into another conversation of its workspace with `papote.send_message`. You are asked on a card each time, and the message shows as coming from another conversation, never from you.
- `papote.call_agent` in mode `new` can let the prepared conversation share the caller's working folder. A prepared conversation opens on a review panel: who prepared it, the suggested agent, its model, effort and approval level, and the task, with Send.
- Settings are reorganised into categories (Papote, Workspace, Agents & models, Security, Plugins, Experimental), with a search box. A new **Settings agent** changes settings from plain requests ("make this agent use a faster model"), through the new tools `papote.get/set_agent_defaults`, `papote.get/set_global_settings` and `papote.get/set_security_settings`. Security changes always ask you first. Old settings addresses redirect.
- Markdown code blocks have a **Copy code** button.
- Clicking a notification opens its conversation, whether it is a bell toast or, on Windows, the system notification.

### Changed

- **MCP servers are now an experimental feature, off by default.** While off, saved links are kept but not connected, their tools are not lent and `papote.link_mcp` is refused. Turn it on in Settings › Experimental.
- The **Never ask** approval level adds small and medium plugin permissions without a card. A large permission still asks.
- Agents put a closing next-step question on a card rather than in the text, and the Assistant offers only options it has checked can be done.
- The Files plugin's `search` tool says when a query that looks like a regular expression found nothing because it was searched as plain text.
- The Security plugin's scanners image downloads its tools over HTTPS only and skips npm install scripts.
- The 16 bundled plugins are rebuilt for Papote 0.1.14: Browser 0.1.12, Claude 0.1.12, Dashboard 0.1.15, Diagrams 0.1.12, Docker 0.0.13, Files 0.15.1, Git 0.4.1, Mockups 0.1.12, Monitor 0.1.11, Runner 0.1.10, Rust 0.0.13, Screenshot 1.0.12, Security 0.0.13, Terminal 0.1.11, TypeScript 0.0.13 and Wiki 0.3.12.

### Fixed

- papote-server no longer crashes with a stack overflow when conversations run `papote.call_agent` calls nested several deep, which ended every running turn.
- Notification sounds no longer go missing in the desktop app, and the open conversation counts as seen only while Papote is in front.
- `papote.request_tool` no longer answers "already available" for a tool the conversation is not actually offered.

## [0.1.13] - 2026-12-13

### Added

- A conversation's tools can change while it runs. The agent chip's panel has a Tools entry under Approval ("Tools · 2 changed"): the tools the conversation has, grouped by plugin, with Remove, and the workspace's tools it lacks, with Add. **Also in the agent's file** writes the change into the agent's `tools` or `disallowedTools` too, where that file can be written. Each change shows as a line in the conversation.
- An agent can ask for a tool it was not given with the new core tool `papote.request_tool`, giving a reason. The conversation's approval level decides: the tool is added at once, you are asked on a card, or it is refused. It is always refused for a tool you removed from the conversation, and for an agent another one called, a tool its caller lacks.
- A plugin's page view can propose a new conversation on your press, with `ctx.proposeConversation`, as a worker view already could; both reject with the same `CallError`.

### Changed

- Papote now checks for updates on GitHub: the signed release repository and plugin catalogue are at `https://papotelabs.github.io/releases`, and installers download from the project's GitHub Releases. Papote follows only GitHub's own download redirects. Papote 0.1.12 and earlier look at papotelabs.com and are not offered 0.1.13: install it by hand once from https://github.com/papotelabs/papote/releases. PRIVACY.md says what the update check now reaches.
- The update installer is fetched with tauri-plugin-updater 2.14.1, which closes the security alerts on the zip crate it used.
- Papote and its plugins build with Rust 1.90.
- The 16 bundled plugins are rebuilt for Papote 0.1.13: Browser 0.1.11, Claude 0.1.11, Dashboard 0.1.13, Diagrams 0.1.11, Docker 0.0.12, Files 0.14.2, Git 0.2.8, Mockups 0.1.11, Monitor 0.1.10, Runner 0.1.9, Rust 0.0.12, Screenshot 1.0.11, Security 0.0.12, Terminal 0.1.10, TypeScript 0.0.12 and Wiki 0.3.11.

## [0.1.12] - 2026-12-13

### Changed

- After a server restart, the Terminal tabs it ended start again by themselves, once, each in its place with its profile, folder and name. Only a tab whose restart is refused stays shown ended, with Restart and Close, and says why.
- A plugin whose start times out names the step it was waiting on ("it did not answer initialize in time"), whatever the machine's load.
- Papote's Docker image and the Security plugin's scanners image take in Debian's latest security fixes when they are built.
- The 16 bundled plugins are rebuilt for Papote 0.1.12: Browser 0.1.10, Claude 0.1.10, Dashboard 0.1.12, Diagrams 0.1.10, Docker 0.0.11, Files 0.14.1, Git 0.2.7, Mockups 0.1.10, Monitor 0.1.9, Runner 0.1.8, Rust 0.0.11, Screenshot 1.0.10, Security 0.0.11, Terminal 0.1.9, TypeScript 0.0.11 and Wiki 0.3.10.

### Fixed

- On Windows, two Wiki writes at once could fail with "Access is denied" while the first one released the wiki's lock; the second now waits for it.
- Several callers asking for the Claude status at once no longer run Claude Code's `/usage` twice.
- The Browser engine's channel refuses messages as soon as a stop answers, rather than a moment later.

## [0.1.11] - 2026-12-12

### Added

- Papote has its own guide to writing a plugin: agents read it with `papote.guide` and the plugin `papote`, and are told to before they write or change one, including the workspace's own power plugin. It walks through `plugin.json`, views, a native backend, workspace files and slots, with a checklist and a whole worked example, the JSON editor in `plugins/examples/json-editor`.
- Images show in a reply or a Markdown page: a file of the workspace loads at once, an `https:` image waits behind a placeholder that names its host until you click it, and any other address stays a placeholder with its alt text. A text shows at most 64 images. A workspace without the Files plugin shows the placeholder.
- The Files plugin previews images in the Files tab: a PNG, JPEG, GIF or WebP file up to 2.5 MB opens as an image, and an SVG has a Code | Preview switch (its scripts never run).
- Plugin views gain a page header (title, badge, meta line, toolbar) and an image component.
- The Windows installer puts `THIRD-PARTY-NOTICES.txt` beside `papote-app.exe`: the licences of the crates, npm packages and vendored files the app carries. Each built-in plugin's package carries its own.

### Changed

- Adding or reloading a local plugin source checks the slots the plugin lends to, as their owner would judge them: a fault refuses it before any card, saying what to fix, and a slot no known plugin owns is a warning.
- A manifest naming an unknown core slot (`shell.tabs`) is refused with the list of every core slot.
- The steps after a new workspace ask for the workspace's power plugin with a small native backend from the start, since the backend kind is fixed when the plugin is added.
- The Browser plugin's network guard judges the requests of dedicated workers a page starts, as it judges any other.
- The 16 bundled plugins are rebuilt for Papote 0.1.11, and Files gains image previews: Browser 0.1.9, Claude 0.1.9, Dashboard 0.1.11, Diagrams 0.1.9, Docker 0.0.10, Files 0.14.0, Git 0.2.6, Mockups 0.1.9, Monitor 0.1.8, Runner 0.1.7, Rust 0.0.10, Screenshot 1.0.9, Security 0.0.10, Terminal 0.1.8, TypeScript 0.0.10 and Wiki 0.3.9.

## [0.1.10] - 2026-12-10

### Added

- Agents can point you at a place in Papote: a new core tool, `papote.find_place`, answers "where is the button to do x" with a ready `show:` link, drawn as a chip in the message. Pressing it opens the page and rings the element; a notification's button can carry one too. Plugins name the places of their tabs in their manifest.
- A plugin can ask you itself before an action it will not take on an agent's word alone: its confirmation card is shown at every approval level, Never ask included, and may ask you to type a word before Confirm.
- Plugins can label the conversation that called them with tags of their own and find those conversations again, raise a notification in the bell, and propose a new conversation with its task ready in the composer, which you send or not.
- A plugin's secret setting has a Show button that reveals the value in place, hidden again after 30 seconds, on Hide or when you leave the page; each reveal is logged in Activity.
- A plugin setting can name a folder outside the workspace, after you grant the plugin access to it. The value stays in Papote's own store, never in the workspace's settings file.
- Plugin views gain long calls with a progress report, a small store of their own state, turn-end notices, right-click menus and row reordering in lists and tables, and opening a web address or copying text on your press. Dashboard panels can open other pages of the workspace and Settings.
- The Git plugin compares two refs as a pull request shows them: the files changed from the merge base, and each file's diff, read-only.
- The Claude plugin shows the account signed in to Claude Code (its email and organization), in the Claude tab only.

### Changed

- A plugin may request a wildcard network host such as `https://*.example.com`, sized large; a bare `*` and public suffixes are refused.
- The 16 bundled plugins are rebuilt for Papote 0.1.10: Browser 0.1.8, Claude 0.1.8, Dashboard 0.1.10, Diagrams 0.1.8, Docker 0.0.9, Files 0.13.5, Git 0.2.5, Mockups 0.1.8, Monitor 0.1.7, Runner 0.1.6, Rust 0.0.9, Screenshot 1.0.8, Security 0.0.9, Terminal 0.1.7, TypeScript 0.0.9 and Wiki 0.3.8.

### Fixed

- On Windows, programs started with a cleared environment keep SystemDrive, SystemRoot and windir, so PowerShell no longer creates a folder named `%SystemDrive%` in its working folder.
- Release builds use the toolchain `rust-toolchain.toml` pins, even when the shell sets another.

## [0.1.9] - 2026-12-09

### Added

- A conversation is titled as soon as you send its first message (its first line), then a model writes a better title beside the turn. Two new settings, Auto title and the model that writes it, are in Settings.
- Compacting a conversation now writes its title anew, and the conversation shows a veil while it compacts.
- A lesson from the Teacher can be sent back to discuss: nothing is written, the Teacher answers your reply and proposes the lesson again, revised.
- The editor has a strip that shows where the file changed.
- The Runner's script list and the Git plugin's changes list have a right-click menu and a selection, and the Runner's run pane is split in two.

### Changed

- A long tool call from a Claude Code agent is no longer dropped after five minutes of silence: Papote sends a progress beat while it runs, and hands over the result of a call that finished after Claude Code stopped waiting.
- The Git plugin's changes list and other plugin panes use the height left down to the bottom of the pane.
- The workflows mockups moved to the Mockups tab.
- The Assistant keeps each task it hands to an agent to one feature or a short fix list.
- Plugin page types are imported from `@papote/plugin/page`, so the plugin checks no longer need DOM types.
- The 16 bundled plugins are rebuilt for Papote 0.1.9: Browser 0.1.7, Claude 0.1.7, Dashboard 0.1.9, Diagrams 0.1.7, Docker 0.0.8, Files 0.13.4, Git 0.2.4, Mockups 0.1.7, Monitor 0.1.6, Runner 0.1.5, Rust 0.0.8, Screenshot 1.0.7, Security 0.0.8, Terminal 0.1.6, TypeScript 0.0.8 and Wiki 0.3.7.

### Fixed

- A conversation renamed just after its turn ended no longer fails as busy: the rename waits for Papote to finish the turn, then applies.

## [0.1.8] - 2026-12-09

### Added

- A new built-in agent, the agent writer, helps you write an agent's file, and the Teacher's lessons can now target agent files. Papote's rules and its own agents (Assistant, Home, Teacher) are now Markdown files, and the project's agents live in `.papote/agents`.
- Agents have a new core tool, `papote.restart_plugin`, to restart one plugin of their workspace, as the plugin's Reload button does: after a permission that applies only at start, or for a plugin that failed or is stuck. It follows the approval level and asks only at "Ask every".
- Agents of a workspace are now told how permissions work (kinds, approval levels, grants and the tools to ask for them), so they ask for the right thing.
- Messages sent while an agent is working are listed above the composer, so you see what is waiting.

### Changed

- An agent started by another agent now runs at the approval level of the agent that called it, so a call cannot be used to get around the level you chose.
- When a permission request is refused, the answer says what to do next: ask for the grant, raise the level, or stop. A refusal of a later step no longer marks a call that succeeded as failed.
- The Browser plugin starts its engine on a temporary profile that is removed when it closes: a session leaves no cookies or history behind, and two sessions never fight over the same profile.
- Papote watches a plugin's frame for it going away or failing to load, and the page's content security policy is tighter.
- The 16 bundled plugins are rebuilt for Papote 0.1.8: Browser 0.1.6, Claude 0.1.6, Dashboard 0.1.8, Diagrams 0.1.6, Docker 0.0.7, Files 0.13.3, Git 0.2.3, Mockups 0.1.6, Monitor 0.1.5, Runner 0.1.4, Rust 0.0.7, Screenshot 1.0.6, Security 0.0.7, Terminal 0.1.5, TypeScript 0.0.7 and Wiki 0.3.6.

### Fixed

- The Terminal plugin no longer passes the host's internal field to its core, which it refused.
- Tool results no longer show a nested-run frame in the conversation.

## [0.1.7] - 2026-12-08

### Fixed

- Plugin tabs work again: since 0.1.6, a plugin's tab could not load its data (Runner's scripts, Terminal's sessions and others failed with "unknown argument _meta"). The 16 bundled plugins are rebuilt for Papote 0.1.7 with the fix: Browser 0.1.5, Claude 0.1.5, Dashboard 0.1.7, Diagrams 0.1.5, Docker 0.0.6, Files 0.13.2, Git 0.2.2, Mockups 0.1.5, Monitor 0.1.4, Runner 0.1.3, Rust 0.0.6, Screenshot 1.0.5, Security 0.0.6, Terminal 0.1.4, TypeScript 0.0.6 and Wiki 0.3.5.
- Settings › Marketplace › Update all now updates every plugin with an update in one go. Before, it took at most 8 per click, so you had to click it several times.

## [0.1.6] - 2026-12-08

### Changed

- Settings › Marketplace › Update all lists plugin updates that add a permission, with what they add and an Allow checkbox per item (Allow all when there are several). Allowed items install with the others, and each workspace using the plugin is asked to grant the new permission. Before, the dialog said only "Nothing can be updated together" when every offer added a permission.
- Update all includes Papote's own update: it is listed first, installed after the plugins, and restarts Papote. It also appears when it is the only update. Undo all covers the plugins only, and a failure raises a toast.
- The startup "updates available" toast's Update now opens the Update all dialog.

## [0.1.5] - 2026-12-08

### Added

- External MCP servers: Settings › MCP servers links a server run by someone else (a hosted service, a company server) over HTTPS, with no sign-in, a bearer token, a header or an OAuth sign-in. Its tools reach every agent as `<link>.<tool>`, behind the usual approval and Activity log. Each workspace turns a link on; a tool whose description changed stays off until you review it. An agent can propose a link, and nothing is linked until you click Link.
- Approval levels: Settings › Agents lists the four built-in levels and lets you make your own, each an ordered list of Allow, Ask or Deny rules.
- Agents can read the errors and warnings in the desktop window's console, with secrets hidden, to debug the app they are working on.
- Git plugin 0.2.0: the agent can stage, unstage, commit and push, with your approval. The Git tab gains Stage and Unstage, a commit box, Push, an explore view, and History, Blame and Conflict sections. Files shows Git's colours and status letters on the Explorer's rows and change bars in the editor's gutter.
- Files 0.13.0: Copy, Paste, Copy name and Copy path in the Explorer's row menu. The Explorer and the open file now update the moment a file changes on disk.
- Security scanners run from a Docker image, with setup and prepare tools for the agent.
- Monitor has a Processes page: Papote's processes as a tree, each with the conversation or plugin that started it. "All processes" lists the rest of the computer, off by default.
- Plugins can draw charts, forms, data tables, meters, navigation, feedback, Git and copy widgets, which Papote draws for them.
- Plugins you install from a folder can be revealed in your file manager.
- The 16 bundled plugins are rebuilt for Papote 0.1.5, with new versions: Browser 0.1.3, Claude 0.1.3, Dashboard 0.1.5, Diagrams 0.1.3, Docker 0.0.4, Files 0.13.0, Git 0.2.0, Mockups 0.1.3, Monitor 0.1.2, Runner 0.1.1, Rust 0.0.4, Screenshot 1.0.3, Security 0.0.4, Terminal 0.1.2, TypeScript 0.0.4 and Wiki 0.3.3.

### Changed

- A plugin's permissions are a list of items (such as `files.write:${workspace}`) that you grant or block per workspace.
- The Assistant's Dashboard rename and delete are refused if the dashboards changed since it read them.
- The Claude Code provider reads its usage more reliably, and the terminal widget is steadier.

### Fixed

- The agent's file edits and writes no longer go through a symbolic link, so a link to `.git` cannot carry a write into Git's folder.
- A script stays executable after Files saves it, and a search without `rg` on a large folder no longer restarts the plugin.
- Ctrl K opens files whose name holds `#` or `%`.

## [0.1.4] - 2026-12-06

### Added

- A sixteenth bundled plugin, Runner: the workspace's scripts (a dev server, a build, a test) in a Runner tab, each started only once you have allowed exactly what it runs, with a live log, every run's stored log and a History. Agents can write, start and stop scripts and read their runs; a script an agent writes or changes still waits for your OK. The Runner's own agent writes and fixes them.
- Settings › Agents has a "General default" (provider, model, effort, approval mode) that every agent of the workspace takes where neither its own default nor its file sets one.

### Changed

- The other 15 bundled plugins are rebuilt for Papote 0.1.4.

## [0.1.3] - 2026-12-05

### Added

- Two more bundled plugins, 15 in all:
  - Terminal (experimental): several terminals at once in a Terminal tab, each with any shell found on the computer (PowerShell, cmd, Git Bash, a WSL distribution…); rename, reorder, duplicate, and restore after a restart. Agents get their first terminal tools. The Marketplace lists it only while "Experimental plugins" is on in Settings › Experimental.
  - Monitor: what Papote costs the computer: the processes Papote started with their memory and CPU, and the disk its data takes, with alerts and a "Papote's health" Dashboard panel. Read-only; its one network request, the public IP address, can be turned off. A power plugin: it runs without Papote's sandbox.
- The Assistant can delete a workspace, after you confirm; its folder goes to the Recycle Bin.
- The Assistant can search the plugin catalogue and offer to add the plugins that fit what you ask.

### Changed

- Papote's own updates are on by default.
- A new conversation starts in the "important only" approval mode.
- "Ask the Assistant" opens a new conversation with the message box focused.
- The confirmation card is redrawn as a ladder of tones.

## [0.1.2] - 2026-12-04

### Changed

- Plugins rebuilt with plugin SDK 0.1.1.
- More reliable release tooling.

## [0.1.1] - 2026-12-04

### Added

- The Assistant can make a workspace for you: a new empty folder, an existing folder, or a clone of a git repository. Settings › General › New workspaces sets where new workspaces go.
- When Papote finds neither Claude Code nor an Anthropic API key, it says so after starting instead of falling back to the demo, with links to each provider's setup and a Detect again button.

### Changed

- Updates and the plugin catalogue try each release address in turn.

## [0.1.0]

### Added

- A local desktop app for Windows, for one use case: Dev, an AI IDE on a repository.
- Two agent providers: Papote's own agent loop (Anthropic) and Claude Code.
- A plugin host that runs plugins in a sandbox.
- Updates of Papote itself. Plugins come from the built-in source only: plugin updates and remote plugin sources are not in this release.
- Bundled plugins (13): files, git, wiki, claude, diagrams, mockups, screenshot, dashboard, browser, security, rust, typescript, docker.
  - Dev core: Files, Git, Wiki, Claude.
  - Helpers: Diagrams, Mockups, Screenshot, Dashboard, Security.
  - Languages: Rust, TypeScript.
  - Experimental: Browser and Docker. The Marketplace lists them only while "Experimental plugins" is on in Settings › Experimental.
