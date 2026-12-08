# Plugin anatomy

What a plugin looks like to the person. It never draws its own window: it declares what it lends in `plugin.json` and Papote places each thing in a slot. The keys are in [[Plugin manifest]]; how its code runs, in [[Plugin runtime]]; writing one, in [[Plugin SDK]].

## The slots
1. **Main tab** (`shell.tab`): a page in the work area, with a header tab.
2. **Panes** (`shell.pane`): in the side toolbar (of its own tab, or lent to another's) or the right toolbar.
3. **Status items** (`shell.status`): a small live item. `area` places it in the status bar (default), in the top bar (`header`: the Screenshot plugin's camera) or right after the workspace switcher (`workspace`: Git's branch switcher).
4. **Cards in conversations** (`conversation.card`): a tool use shows as the plugin's card.
5. **Embeddable views** (`shell.widget`): small views other views place, such as the Dashboard's panels ([[Dashboard plugin]]).
6. **Commands** (`shell.command`): in the Ctrl K palette, prefixed by the plugin.
7. **Links** (`shell.link`): `[[file:…]]`, `[[mockup:…]]`, `[[wiki:…]]`, `[[conversation:…]]`, `[[show:…]]`; the scheme's owner opens the target and Papote rings it ([[URL format#How links resolve]]).

Agent tools and agents are lent too, without UI. The core has one more slot with no UI, `conversation.workingFolder` ([[Core slot handlers]]). Plugins may also offer slots of their own to others ([[Plugin runtime#Slots that plugins offer]]).

**The settings page is not a slot.** Papote draws it from the manifest's `settings` ([[Plugin manifest]]), with the plugin's version, source, the workspaces using it and what it may read, write and run.

## The Marketplace
**Settings › Marketplace** (`/settings/marketplace`) is the instance-wide place to browse and search plugins from every turned-on source and add them to a workspace; sources are set in its Advanced section. The workspace's Plugins page is the same list filtered to the plugins added to it ([[URL format#Shape]]). Mockup: [papote/generic#settings-marketplace](../../../.papote/design/papote/generic/settings-marketplace.html).

### Store page
Clicking a plugin card opens `/settings/marketplace/<plugin id>`: [papote/generic#marketplace-plugin](../../../.papote/design/papote/generic/marketplace-plugin.html). **Everything on it comes from the plugin's `plugin.json`** ([[Plugin manifest#Store page]]), except what the catalogue owns and a plugin cannot claim: the origin badge, source, signature, rating and install counts.

| Part | Shows | From |
|---|---|---|
| **Header** | logo, name, publisher, **origin badge**, category, version, licence; the action (**Add to a workspace…** / **Open** / **Update**) and install state | `logo`, `name`, `publisher`, `category`, `version`, `license`; badge, action and state from the catalogue |
| **About** | the `about` text, screenshots, keywords | `about` (`description` when absent), `screenshots`, `keywords` |
| **Dependencies** | each required plugin with its version range, **installed** or **would be added too**; plugins that require this one (computed by the catalogue); `conflicts`, `before` / `after`; the **programs it needs** | `requires` ([[Plugin manifest#6. Dependencies]]); `conflicts`, `before`, `after` of the contributions; programs from `permissions.programs` |
| **What it adds** | tabs, panes, status items, cards, commands, link schemes, tools, agents, number of settings, slots offered to others | counted from `contribute`, `tools`, `agents`, `settings`, `offer` |
| **Permissions** | what it may read, run and reach | `permissions` ([[Plugin manifest#7. Permissions]]) |
| **Details** | version and `api`, release notes, homepage, repository and support links, source, signature key | `version`, `api`, `releaseNotes`, `homepage`, `repository`, `support`; source and signature from the catalogue |

- **Where it came from:** the Details column says which. The note that local folders are not signed ("…local folders are not signed, so it grants only the local origin.") and the "unsigned" mark on the Source row show only for a plugin read from a local folder; one installed from a file or a source says what it came from in its Source row instead (`ui/settings/StoreDetails.tsx`).
- **The back link** at the top ("Back to Marketplace" or to the page the person came from) begins with a left chevron icon, which is mirrored in right-to-left languages, as the breadcrumb separator is (`StoreCrumbs.tsx`, shared with the install-from-source page).
- A part whose keys are absent is left out; an invalid new key is dropped and warned about on the plugin's settings page.
- After a **Reload**, an open store page reads `plugin.details` and its images again when `plugin.reloaded` names its plugin, keeping what it shows until the answer arrives.
- **Keywords** are chips linking to the Marketplace search (`/settings/marketplace?ws=<ws>&q=<keyword>`). **External links** (homepage, repository, support, publisher, Markdown links) are `https:` only and open in the default browser, through `openExternal` and the Tauri opener plugin in the desktop app.

Mockups: [papote/generic#plugin-slots](../../../.papote/design/papote/generic/plugin-slots.html), [papote/generic#plugin-catalogue](../../../.papote/design/papote/generic/plugin-catalogue.html), [papote/generic#plugin-settings](../../../.papote/design/papote/generic/plugin-settings.html), [papote/generic#plugin-links](../../../.papote/design/papote/generic/plugin-links.html).
