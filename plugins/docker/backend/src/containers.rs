//! The workspace's containers, as `docker ps` lists them, and starting and stopping them.
//!
//! A container compose created belongs to the workspace when its compose files and the folder
//! compose ran from (compose's labels, which any `docker run --label` can set) are all inside the
//! workspace, `..` resolved. One started otherwise (`docker run`) belongs to it when it runs an
//! image a workspace compose file names. A compose container is never matched by image.
//!
//! The workspace's host path is learnt from `docker ps` itself: each line's template holds
//! `${workspace}` in a Go raw string, which the runner replaces with the host path.

use serde::{Deserialize, Serialize};

use crate::engine::{self, DockerError};
use crate::host::Host;

/// Cut further to the call's time left (`engine::run`).
const PS_TIMEOUT_MS: u32 = 10_000;

/// One JSON object per container, compose's labels by name (`.Labels` joins them with commas,
/// which values hold), and the workspace's host path.
pub const PS_FORMAT: &str = r#"{"id":{{json .ID}},"name":{{json .Names}},"image":{{json .Image}},"state":{{json .State}},"status":{{json .Status}},"ports":{{json .Ports}},"composeProject":{{json (.Label "com.docker.compose.project")}},"service":{{json (.Label "com.docker.compose.service")}},"workingDir":{{json (.Label "com.docker.compose.project.working_dir")}},"configFiles":{{json (.Label "com.docker.compose.project.config_files")}},"workspace":{{json `${workspace}`}}}"#;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Containers {
    Available {
        containers: Vec<Container>,
    },
    /// The program is not there for the plugin; `message` says why and the cure.
    Missing {
        command: String,
        message: String,
    },
    /// It is there but did not list them, most often the engine is stopped.
    Unavailable {
        message: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Container {
    pub id: String,
    pub name: String,
    pub image: String,
    /// `running`, `exited`, `restarting`, `paused`, `created`, `dead`.
    pub state: String,
    pub status: String,
    pub ports: String,
    pub compose_project: String,
    pub service: String,
    /// `healthy`, `unhealthy` or `starting`; `None` without a healthcheck.
    pub health: Option<String>,
    pub in_project: bool,
    /// Where compose ran from (host path); not sent.
    #[serde(skip)]
    pub working_dir: String,
    /// The compose files it came from (host paths); not sent.
    #[serde(skip)]
    pub config_files: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Listing {
    Project,
    /// Every container on the machine, the workspace's first.
    Machine,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Listed {
    id: String,
    name: String,
    image: String,
    state: String,
    status: String,
    ports: String,
    compose_project: String,
    service: String,
    working_dir: String,
    config_files: String,
    workspace: String,
}

/// The containers, and the workspace's host path when a line gave it.
pub struct ContainerList {
    pub containers: Containers,
    pub workspace: Option<String>,
}

/// Lists the containers. Never fails: what went wrong is the answer.
pub fn list(host: &mut dyn Host, program: &str, images: &[String], listing: Listing) -> ContainerList {
    let stdout = match engine::run(host, program, &["ps", "--all", "--no-trunc", "--format", PS_FORMAT], None, PS_TIMEOUT_MS) {
        Ok(stdout) => stdout,
        Err(DockerError::Missing(message)) => {
            return ContainerList { containers: Containers::Missing { command: program.to_owned(), message }, workspace: None };
        }
        Err(DockerError::Failed(message)) => return ContainerList { containers: Containers::Unavailable { message }, workspace: None },
    };
    match parse(&stdout, images, listing) {
        Ok((containers, workspace)) => ContainerList { containers: Containers::Available { containers }, workspace },
        Err(message) => ContainerList { containers: Containers::Unavailable { message }, workspace: None },
    }
}

/// The workspace's containers, or why they could not be listed.
pub fn project_containers(host: &mut dyn Host, program: &str, images: &[String]) -> Result<(Vec<Container>, Option<String>), String> {
    let listed = list(host, program, images, Listing::Project);
    match listed.containers {
        Containers::Available { containers } => Ok((containers, listed.workspace)),
        Containers::Missing { message, .. } | Containers::Unavailable { message } => Err(message),
    }
}

/// Checks that `ids` are all containers of the workspace, before they are started or stopped
/// (`actions.rs`): the tab can never start or stop anything else on the machine.
pub fn check_ids(host: &mut dyn Host, program: &str, images: &[String], ids: &[String], verb: &str) -> Result<(), String> {
    if ids.is_empty() {
        return Err(format!("name at least one container to {verb}"));
    }
    let (containers, _) = project_containers(host, program, images)?;
    match ids.iter().find(|id| !containers.iter().any(|container| &container.id == *id)) {
        Some(id) => Err(format!("{id} is not one of this workspace's containers")),
        None => Ok(()),
    }
}

/// The containers of `docker ps`'s output, and the workspace's host path.
pub fn parse(stdout: &str, images: &[String], listing: Listing) -> Result<(Vec<Container>, Option<String>), String> {
    let images: Vec<String> = images.iter().filter_map(|image| image_key(image)).collect();
    let mut containers = Vec::new();
    let mut workspace = None;
    for line in stdout.lines().filter(|line| !line.trim().is_empty()) {
        let listed: Listed = serde_json::from_str(line).map_err(|error| format!("failed to read `docker ps`'s answer {line:?}: {error}"))?;
        let project = normalise(&listed.workspace);
        let belongs = if listed.working_dir.is_empty() {
            image_key(&listed.image).is_some_and(|image| images.contains(&image))
        } else {
            // Every label: one path outside would have `compose config` read a host file.
            std::iter::once(listed.working_dir.as_str()).chain(listed.config_files.split(',').filter(|f| !f.is_empty())).all(|path| is_within(&project, path))
        };
        if workspace.is_none() && !listed.workspace.is_empty() {
            workspace = Some(listed.workspace.clone());
        }
        if belongs || listing == Listing::Machine {
            containers.push(Container {
                id: listed.id,
                name: listed.name,
                image: listed.image,
                state: listed.state,
                health: health(&listed.status),
                status: listed.status,
                ports: listed.ports,
                compose_project: listed.compose_project,
                service: listed.service,
                in_project: belongs,
                working_dir: listed.working_dir,
                config_files: listed.config_files.split(',').filter(|file| !file.is_empty()).map(str::to_owned).collect(),
            });
        }
    }
    containers.sort_by(|a, b| b.in_project.cmp(&a.in_project).then_with(|| a.name.cmp(&b.name)));
    Ok((containers, workspace))
}

/// An image reference both `docker ps` and a compose file can be compared in: no registry
/// `docker.io/library/`, no digest, `:latest` when untagged. `None` with a variable in it.
pub fn image_key(reference: &str) -> Option<String> {
    let reference = reference.trim();
    if reference.is_empty() || reference.contains('$') {
        return None;
    }
    let named = reference.split('@').next().unwrap_or(reference);
    let last = named.rsplit('/').next().unwrap_or(named);
    let tagged = if last.contains(':') { named.to_owned() } else { format!("{named}:latest") };
    let unprefixed = tagged.strip_prefix("docker.io/").unwrap_or(&tagged);
    let unprefixed = unprefixed.strip_prefix("library/").unwrap_or(unprefixed);
    Some(unprefixed.to_ascii_lowercase())
}

/// The healthcheck's word, read off the status `docker ps` prints.
pub fn health(status: &str) -> Option<String> {
    [("(unhealthy)", "unhealthy"), ("(healthy)", "healthy"), ("(health: starting)", "starting")]
        .into_iter()
        .find(|(shown, _)| status.contains(shown))
        .map(|(_, health)| health.to_owned())
}

/// Whether `path`, as a compose label gives it, is `project` (normalised) or inside it.
pub fn is_within(project: &str, path: &str) -> bool {
    let path = normalise(path);
    !project.is_empty() && !path.is_empty() && (path == project || path.strip_prefix(project).is_some_and(|rest| rest.starts_with('/')))
}

/// A path compared as text: `/` separators, `.` and `..` resolved, no trailing one; a Windows
/// path (`C:\…`, whose file system ignores case) in lower case. Decided by the path, since the
/// component is not Windows.
pub fn normalise(path: &str) -> String {
    let path = resolved(path);
    if is_drive(path.split('/').next().unwrap_or_default()) { path.to_lowercase() } else { path }
}

/// `path` with `/` separators and its `.`, `..` and repeated separators resolved, its case kept;
/// `..` never goes above the root or the drive.
fn resolved(path: &str) -> String {
    let path = path.trim().replace('\\', "/");
    let mut parts: Vec<&str> = Vec::new();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                if parts.last().is_some_and(|last| !is_drive(last)) {
                    parts.pop();
                }
            }
            part => parts.push(part),
        }
    }
    let joined = parts.join("/");
    if path.starts_with('/') { format!("/{joined}") } else { joined }
}

/// `C:`: a Windows drive.
fn is_drive(part: &str) -> bool {
    let bytes = part.as_bytes();
    bytes.len() == 2 && bytes[1] == b':' && bytes[0].is_ascii_alphabetic()
}

/// `path` (a host path inside the workspace) by its name in the component: `/workspace/…`.
pub fn in_component(workspace: &str, path: &str) -> Option<String> {
    let project = normalise(workspace);
    let normal = normalise(path);
    if !is_within(&project, &normal) {
        return None;
    }
    // Same length after normalising: slice the resolved path to keep its case.
    let resolved = resolved(path);
    let rest = resolved.get(project.len()..).unwrap_or("");
    Some(format!("{}{rest}", crate::host::WORKSPACE))
}
