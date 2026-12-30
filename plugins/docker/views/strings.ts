// The Docker tab's words, by key with named placeholders, and the locale's numbers and plural forms
// (wiki: UI component guidelines › 1. Text: i18n). English only until Papote gives plugins
// catalogues: a language without its own words falls back to `en`, while numbers follow the view's
// locale all the same. Texts that come from the engine or a file never go through here: they stay
// as the engine said them (`plain` in answers.ts). The words of a failure's toast are in failures.ts.

import { catalogue, type Words } from "@papote/plugin/view";

const EN = {
  // The tab
  title: "Docker",
  "head.label": "Docker actions",
  "head.more": "More Docker actions",
  "head.refresh": "Read again",
  "head.reading": "Reading…",
  "engine.start": "Start engine",
  "engine.stop": "Stop engine",
  retry: "Retry",
  "tab.files": "Files",
  "tab.containers": "Containers",
  "tab.connections": "Connections",
  // A failed read: what was read, and the place that could not load
  "read.files": "the Docker files",
  "read.containers": "the containers",
  "read.connections": "the connections",
  "read.failed": "Could not read {what}: {reason}",
  "notLoaded.files": "Docker files not loaded",
  "notLoaded.containers": "Containers not loaded",
  "notLoaded.connections": "Connections not loaded",
  "notLoaded.log": "Log not loaded",
  "log.failed": "Reading the log of {name} failed",
  // A first read under way
  "reading.files": "Reading the Docker files…",
  "reading.containers": "Reading the containers…",
  "reading.connections": "Reading the compose configuration…",
  "reading.engine": "Starting the engine…",
  "reading.log": "Reading the log",
  // Files
  "files.none": "No Docker files",
  "files.noneText": "No Dockerfile or compose file in this workspace (hidden folders, node_modules and target are not searched).",
  "files.compose": "Compose files",
  "files.dockerfiles": "Dockerfiles",
  "compose.up": "Up",
  "compose.upping": "Bringing up…",
  "service.built": "built from {build}",
  "service.builtWith": "built from {build} ({dockerfile})",
  "dockerfile.exposes": "exposes {ports}",
  // Containers
  "containers.label": "Containers",
  "containers.more": "More container actions",
  "containers.every": "Show every container on this machine",
  "containers.startStopped.one": "Start the {count} stopped",
  "containers.startStopped.other": "Start the {count} stopped",
  "containers.stopRunning.one": "Stop the {count} running",
  "containers.stopRunning.other": "Stop the {count} running",
  "containers.none": "No container",
  "containers.noneText": "None of this workspace's compose files has containers yet: open Files and bring one up.",
  "containers.pane": "Containers and log",
  "col.container": "Container",
  "col.state": "State",
  "col.image": "Image",
  "col.compose": "Compose",
  "col.ports": "Ports",
  "col.status": "Status",
  "col.actions": "Actions",
  "col.service": "Service",
  "col.call": "Call",
  "col.source": "Source",
  "col.variables": "Variables",
  "action.start": "Start",
  "action.stop": "Stop",
  "action.logs": "Logs",
  "container.foreign": "not this workspace's",
  "container.none": "no container",
  "service.shared.one": "shared · {count} caller",
  "service.shared.other": "shared · {count} callers",
  "up.run": "compose up {file}",
  // The log pane
  "log.title": "Log of {name}",
  "log.label": "Log",
  "log.more": "More log actions",
  "log.reload": "Read again",
  "log.close": "Close",
  "log.empty": "It has written nothing.",
  // Connections
  "conn.project": "Project",
  "conn.showAs": "Show as",
  "conn.graph": "Graph",
  "conn.table": "Table",
  "conn.focus": "Focus: {name} ✕",
  "conn.scan": "Scan {seconds} s",
  "conn.single": "Single pass",
  "conn.longer": "Longer (2 min)",
  "conn.stop": "Stop",
  "conn.mermaid": "Copy as Mermaid…",
  "conn.more": "More connection actions",
  "conn.services": "Services",
  "conn.callsWhom": "Who calls whom",
  "conn.noLink": "No link known",
  "conn.noLinkText": "Nothing in the compose configuration names another service. Run a scan while the app is in use to see the links it makes.",
  "conn.kept": "Only service names, ports and variable names are kept, never a value. A link nobody used during a scan is not seen.",
  "conn.graphLabel": "Services of {project} and who calls whom",
  "conn.theProject": "the project",
  "conn.shared": "Shared",
  "conn.legendSeen": "Seen by a scan",
  "conn.legendConfigured": "Configured",
  "conn.noService": "No service.",
  "source.env": "configured (environment)",
  "source.dependsOn": "depends_on",
  "source.observed": "seen by the scan",
  "scan.badge": "scan {state} · {passes}",
  "scan.passes.one": "{count} pass",
  "scan.passes.other": "{count} passes",
  "scan.perContainer": "per container",
  "scan.stopFailed": "Stopping the scan failed",
  // The node's menu
  "menu.label": "Actions of {name}",
  "menu.clearFocus": "Clear the focus",
  "menu.focus": "Focus on it",
  "menu.noContainer": "No container for it",
  // Mermaid dialog
  "mermaid.title": "Connections as Mermaid",
  "mermaid.text": "Copy it with the button: a dashed arrow is configured, a solid one was seen by a scan.",
  "mermaid.label": "Mermaid",
  "mermaid.copy": "Copy Mermaid",
  "mermaid.copied": "Copied",
  "mermaid.close": "Close",
  // The engine's states
  "engine.downTitle": "Docker is not running",
  "engine.missingTitle": "Docker is not set up",
  "engine.badSetting": "The Docker command setting names a program this plugin cannot run: only docker or podman.",
  "engine.badSettingLink": "Choose docker or podman in the settings",
  "engine.notFound": "Papote has not found Docker or Podman for this plugin. Install one, then press Detect again on Docker's plugin page.",
  "engine.notFoundLink": "Open Docker's plugin page",
  // Prompts
  "up.confirmTitle": "Bring up {file}?",
  "up.confirmText": "docker compose up runs {file} as you: it can mount any folder of this computer (your home, ~/.ssh), run privileged containers and use the host's network. Bring it up only if you trust that file.",
  "up.confirmLabel": "Bring up",
  "stop.confirmTitle": "Stop the engine?",
  "stop.confirmText": "Every container on this machine stops with it, not only this workspace's.",
  "stop.confirmLabel": "Stop engine",
} as const;

/** A key of the catalogue. */
export type Key = keyof typeof EN;

const words = catalogue<Key>(EN);

/** The Docker tab's words in one locale. */
export type Strings = Words<Key>;

/** The words and formats of `locale`; a language without its own words reads English. */
export function strings(locale: string): Strings {
  return words(locale);
}
