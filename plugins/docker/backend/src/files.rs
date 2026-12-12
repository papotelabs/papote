//! The workspace's Docker files: every Dockerfile and compose file under it, each read for what the
//! Docker tab shows: a Dockerfile's stages and exposed ports, a compose file's services. Read off
//! the disk, so it works without the engine.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use serde::Serialize;

/// The deepest folder the walk enters: a hostile tree cannot exhaust the component.
const MAX_DEPTH: usize = 24;
/// The largest file it reads.
const MAX_FILE_BYTES: u64 = 4 << 20;
/// Folders never searched besides hidden ones: dependencies and build output.
const SKIPPED_DIRS: [&str; 2] = ["node_modules", "target"];

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Dockerfile {
    /// Relative to the workspace, `/`-separated.
    pub path: String,
    pub stages: Vec<Stage>,
    /// As written: `8080`, `53/udp`.
    pub exposes: Vec<String>,
    pub instructions: Vec<Instruction>,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Instruction {
    /// The 1-based line it starts on.
    pub line: usize,
    /// Upper-cased: `FROM`, `RUN`.
    pub keyword: String,
    pub arguments: String,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Stage {
    pub image: String,
    pub name: Option<String>,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct ComposeFile {
    pub path: String,
    pub services: Vec<Service>,
}

#[derive(Debug, Default, PartialEq, Eq, Serialize)]
pub struct Service {
    pub name: String,
    /// The 1-based line of its key under `services`.
    pub line: usize,
    pub image: Option<String>,
    /// The build context, relative to the compose file; `None` when it is not built.
    pub build: Option<String>,
    pub dockerfile: Option<String>,
}

#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DockerFiles {
    pub dockerfiles: Vec<Dockerfile>,
    pub compose_files: Vec<ComposeFile>,
    pub problems: Vec<String>,
}

impl DockerFiles {
    /// Every image a compose file names, for matching containers started without compose.
    pub fn images(&self) -> Vec<String> {
        self.compose_files.iter().flat_map(|file| file.services.iter().filter_map(|service| service.image.clone())).collect()
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Kind {
    Dockerfile,
    Compose,
}

/// What a file's name makes it: `Dockerfile`, `Dockerfile.dev`, `server.Dockerfile`;
/// `compose.yaml`, `docker-compose.override.yml`.
pub fn kind(name: &str) -> Option<Kind> {
    let name = name.to_ascii_lowercase();
    if name.ends_with(".dockerignore") {
        return None;
    }
    if name == "dockerfile" || name.starts_with("dockerfile.") || name.ends_with(".dockerfile") {
        return Some(Kind::Dockerfile);
    }
    let yaml = name.ends_with(".yml") || name.ends_with(".yaml");
    (yaml && (name.starts_with("compose.") || name.starts_with("docker-compose."))).then_some(Kind::Compose)
}

/// The modification time of every folder the walk listed and every Docker file it read: a file
/// added, removed or renamed changes its folder's, an edit the file's.
#[derive(Debug, Default)]
pub struct Stamps(Vec<(PathBuf, Option<SystemTime>)>);

impl Stamps {
    fn add(&mut self, path: &Path) {
        self.0.push((path.to_owned(), modified(path)));
    }

    /// Whether any folder or file is not as the walk found it (one stat each, no listing).
    pub fn changed(&self) -> bool {
        self.0.iter().any(|(path, at)| modified(path) != *at)
    }
}

fn modified(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).and_then(|meta| meta.modified()).ok()
}

/// Finds and reads the Docker files under `root`, sorted by path.
pub fn read(root: &Path) -> DockerFiles {
    read_stamped(root).0
}

/// As [`read`], with the stamps that tell later whether a walk would find anything new.
pub fn read_stamped(root: &Path) -> (DockerFiles, Stamps) {
    let mut found = DockerFiles::default();
    let mut stamps = Stamps::default();
    visit(root, root, 0, &mut found, &mut stamps);
    found.dockerfiles.sort_by(|a, b| a.path.cmp(&b.path));
    found.compose_files.sort_by(|a, b| a.path.cmp(&b.path));
    (found, stamps)
}

fn visit(root: &Path, dir: &Path, depth: usize, found: &mut DockerFiles, stamps: &mut Stamps) {
    if depth > MAX_DEPTH {
        found.problems.push(format!("{} is nested too deep to search", relative(root, dir)));
        return;
    }
    stamps.add(dir);
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(error) => {
            found.problems.push(format!("failed to list {}: {error}", relative(root, dir)));
            return;
        }
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        // `file_type` does not follow links: the walk cannot loop or leave the workspace.
        let Ok(file_type) = entry.file_type() else { continue };
        let path = entry.path();
        if file_type.is_dir() {
            if !name.starts_with('.') && !SKIPPED_DIRS.contains(&name.as_str()) {
                visit(root, &path, depth + 1, found, stamps);
            }
            continue;
        }
        let Some(kind) = file_type.is_file().then(|| kind(&name)).flatten() else { continue };
        let shown = relative(root, &path);
        stamps.add(&path);
        if entry.metadata().is_ok_and(|meta| meta.len() > MAX_FILE_BYTES) {
            found.problems.push(format!("{shown} is too large to read"));
            continue;
        }
        match read_text(&path, &shown) {
            Ok(text) => add_file(found, kind, shown, &text),
            Err(problem) => found.problems.push(problem),
        }
    }
}

/// The text of a file, or the problem to report when it cannot be read as UTF-8.
fn read_text(path: &Path, shown: &str) -> Result<String, String> {
    match std::fs::read(path).map(String::from_utf8) {
        Ok(Ok(text)) => Ok(text),
        Ok(Err(_)) => Err(format!("failed to read {shown}: not UTF-8")),
        Err(error) => Err(format!("failed to read {shown}: {error}")),
    }
}

/// Reads `text` as the kind of file it is and adds it to `found`.
fn add_file(found: &mut DockerFiles, kind: Kind, shown: String, text: &str) {
    match kind {
        Kind::Dockerfile => found.dockerfiles.push(read_dockerfile(shown, text)),
        Kind::Compose => {
            let services = read_services(text);
            if services.is_none() {
                found.problems.push(format!("{shown} has no services"));
            }
            found.compose_files.push(ComposeFile { path: shown, services: services.unwrap_or_default() });
        }
    }
}

fn relative(root: &Path, path: &Path) -> String {
    let relative = path.strip_prefix(root).unwrap_or(path);
    let parts: Vec<_> = relative.components().map(|part| part.as_os_str().to_string_lossy()).collect();
    if parts.is_empty() { ".".to_owned() } else { parts.join("/") }
}

/// Every instruction of a Dockerfile, and from them its stages and exposed ports.
pub fn read_dockerfile(path: String, text: &str) -> Dockerfile {
    let mut dockerfile = Dockerfile { path, stages: Vec::new(), exposes: Vec::new(), instructions: instructions(text) };
    for instruction in &dockerfile.instructions {
        let words = instruction.arguments.split_whitespace();
        match instruction.keyword.as_str() {
            "FROM" => {
                let mut words = words.skip_while(|word| word.starts_with("--"));
                let Some(image) = words.next() else { continue };
                let name = match (words.next(), words.next()) {
                    (Some(as_), Some(name)) if as_.eq_ignore_ascii_case("AS") => Some(name.to_owned()),
                    _ => None,
                };
                dockerfile.stages.push(Stage { image: image.to_owned(), name });
            }
            "EXPOSE" => dockerfile.exposes.extend(words.map(str::to_owned)),
            _ => {}
        }
    }
    dockerfile
}

/// Continuation lines joined as Docker does; comment lines dropped, even inside one.
fn instructions(text: &str) -> Vec<Instruction> {
    let mut instructions = Vec::new();
    let mut current: Option<(usize, String)> = None;
    for (index, line) in text.lines().enumerate() {
        let trimmed = line.trim();
        if trimmed.starts_with('#') {
            continue;
        }
        let (continued, part) = match trimmed.strip_suffix('\\') {
            Some(part) => (true, part.trim_end()),
            None => (false, trimmed),
        };
        if !part.is_empty() {
            let (_, joined) = current.get_or_insert_with(|| (index + 1, String::new()));
            if !joined.is_empty() {
                joined.push(' ');
            }
            joined.push_str(part);
        }
        if !continued {
            instructions.extend(current.take().map(|(line, text)| instruction(line, &text)));
        }
    }
    instructions.extend(current.map(|(line, text)| instruction(line, &text)));
    instructions
}

fn instruction(line: usize, text: &str) -> Instruction {
    let (keyword, arguments) = text.split_once(char::is_whitespace).unwrap_or((text, ""));
    Instruction { line, keyword: keyword.to_ascii_uppercase(), arguments: arguments.trim().to_owned() }
}

/// The services of a compose file; `None` without a `services` block. Read by indentation, not
/// with a YAML parser: only the keys under `services` and their `image` and `build` matter. Flow
/// style and anchors are not followed.
pub fn read_services(text: &str) -> Option<Vec<Service>> {
    let mut lines = text
        .lines()
        .enumerate()
        .filter_map(|(index, line)| {
            let content = strip_comment(line).trim_end();
            let key_part = content.trim_start();
            (!key_part.is_empty() && key_part != "---").then(|| (index + 1, content.len() - key_part.len(), key_part))
        })
        .skip_while(|&(_, indent, line)| !(indent == 0 && key_of(line).0 == "services"));
    lines.next()?;

    let mut reader = ServiceReader::default();
    for (number, indent, line) in lines {
        if indent == 0 {
            break;
        }
        reader.feed(number, indent, line);
    }
    Some(reader.services)
}

/// The indentation levels of a compose file's services block, learnt from its first lines.
#[derive(Default)]
struct ServiceReader {
    services: Vec<Service>,
    service_indent: Option<usize>,
    property_indent: Option<usize>,
    build_indent: Option<usize>,
}

impl ServiceReader {
    /// One line of the block: a new service, one of its properties, or a key under its `build`.
    fn feed(&mut self, number: usize, indent: usize, line: &str) {
        let service_indent = *self.service_indent.get_or_insert(indent);
        let (key, value) = key_of(line);
        if indent <= service_indent {
            self.services.push(Service { name: key.to_owned(), line: number, ..Service::default() });
            self.property_indent = None;
            self.build_indent = None;
            return;
        }
        let Some(service) = self.services.last_mut() else { return };
        let property_indent = *self.property_indent.get_or_insert(indent);
        if indent <= property_indent {
            match key {
                "image" => service.image = value,
                "build" => service.build = Some(value.unwrap_or_else(|| ".".to_owned())),
                _ => {}
            }
            self.build_indent = (key == "build").then_some(property_indent);
        } else if self.build_indent.is_some_and(|build| indent > build) {
            match key {
                "context" => service.build = value,
                "dockerfile" => service.dockerfile = value,
                _ => {}
            }
        }
    }
}

/// A YAML line's key and its scalar value, unquoted.
fn key_of(line: &str) -> (&str, Option<String>) {
    let (key, value) = line.split_once(':').unwrap_or((line, ""));
    let value = unquote(value.trim());
    (unquote(key.trim()), (!value.is_empty()).then(|| value.to_owned()))
}

fn unquote(text: &str) -> &str {
    for quote in ['"', '\''] {
        if let Some(inner) = text.strip_prefix(quote).and_then(|rest| rest.strip_suffix(quote)) {
            return inner;
        }
    }
    text
}

/// The line up to a `#` comment that starts it or follows a space, outside quotes.
fn strip_comment(line: &str) -> &str {
    let mut quote = None;
    let mut previous = ' ';
    for (index, character) in line.char_indices() {
        match (quote, character) {
            (None, '"' | '\'') => quote = Some(character),
            (Some(open), _) if character == open => quote = None,
            (None, '#') if previous.is_whitespace() => return &line[..index],
            _ => {}
        }
        previous = character;
    }
    line
}
