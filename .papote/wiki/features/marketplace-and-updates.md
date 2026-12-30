# Marketplace and updates

The Marketplace is where the person finds plugins and adds them to a workspace; sources say where plugins come from; updates keep installed plugins and Papote itself current. Part of [[Features]].

## What the person can do

- **Marketplace** (Settings › Plugins › Marketplace): plugins as cards with search, category, source and sort. A card says whether the plugin is added to this workspace. Adding or updating shows a plan first (what is installed, the permissions it asks for). An **Undo** puts the previous version back while it is still the one kept.
- **Sources** are kept for the whole computer, in priority order: Papote's own catalogue (built in), a company's copy over https, a community registry over https, an offline export in a folder, and a local folder of plugins being written (run in place, not signed). Each can be turned on or off, moved, removed or checked now, and followed on a channel.
- **Plugin updates:** the policy decides what happens. **Ask** and **Never** apply nothing. **Patch and security only** and **All compatible** apply offers by themselves, but only when the update adds no permission and no turn is running in a workspace where the plugin is added. Anything else stays an offer for the person's **Update** or **Review update**. An applied update raises a bell entry with Undo ([[Notifications and the bell]]).
- **Papote's own updates** (Settings › Papote › Updates): the desktop app checks a channel (stable or beta) at start and daily, or only on **Check now**, downloads a signed installer and installs it when the person says so or as Papote quits.

## What to expect

- Settings › Experimental has switches that gate this: remote marketplace (remote sources and installing from them), updates (the only one on by default) and experimental plugins. With remote marketplace off, only folder-backed sources work.
- Papote only accepts an update that is newer and from its release repository, and checks the installer's signature before keeping it.
- What a plugin may do once added is set by its permissions ([[Plugin permissions]]). They are given to one copy of the plugin: another copy that takes its id (another local folder, an install from another source or file) is listed as failed until the person removes the plugin from the workspace and adds it again, and an install or update is refused while a local folder holds the plugin's id ([[Plugin grants#When a change applies]]).
- The curated remote catalogue, with reviewed outside plugins, is designed on [[Remote marketplace]] (not built).
