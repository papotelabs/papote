# Workspaces and working folders

A workspace is the plugins a person added, plus their settings, conversations, approval levels and grants, all in one window. A **working folder** is where one conversation does its file work: the workspace's folder, or a folder of its own that a plugin makes for it. Part of [[Features]].

## What the person can do

- A workspace has a name, a folder on this computer, an avatar and settings. The person makes one from the workspace menu, or the Assistant on Home makes one: a new empty folder, an existing folder, or a clone of a git repository. The conversation moves into it ([[Agents]]).
- The person renames a workspace and deletes one. Deleting keeps its conversations, which then belong to no workspace, and leaves the folder on disk unless the person asks for it to go to the system trash. Deleting always asks ([[Approval levels]]). It also deletes for good what the workspace's plugins kept for it (a Terminal's ended tabs, the Runner's history and approvals); creating a workspace clears what a deletion left under the same slug ([[Backend › Storage#Plugin files of a workspace]]).
- A plugin that needs the workspace's folder fails to start until the workspace has one; Settings › Workspace › Folder sets it.
- **Own working folder.** When a plugin offers it (Git does, with a worktree), a new conversation may get a folder of its own before its first turn. The switch is on the start form; the workspace's **Own working folder by default** setting picks its default, off at first because each folder leaves a branch behind.
- If making the folder fails, a card offers **Work in the workspace folder**.

## What to expect

- A conversation's working folder is kept with it, so it stays its folder even if the plugin is later removed.
- Ending a conversation asks the plugin how to end its folder ([[Git plugin › Worktrees]]).
- A conversation an agent prepares may share the caller's folder ([[Agent calls]]).
