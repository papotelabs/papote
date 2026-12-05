//! The person's custom profiles (wiki: Terminal plugin, Profiles; build step 19b): a name, a
//! program, its arguments, a folder, environment additions and an icon, kept in the plugin's data
//! folder, which is per workspace, and **never** in the workspace's settings file, which may arrive
//! with a `git clone`. The core keeps none: at each start the plugin hands the profile over as
//! `terminal.create`'s `custom` param, which the core accepts from the person's view only.
//!
//! **The person's only.** The Terminal tab lists, edits and starts them; agents never see or start
//! one. The core refuses `custom` to an agent; the plugin keeps its side of it: the tab's
//! `list_profiles` handler merges them, while the agents' tools ([`crate::tools`], step 20a) list
//! the core's profiles alone and refuse a `custom:` id ([`crate::tools::is_custom`]) rather than
//! resolve it here ([`Store::create_params`]).
//!
//! The file is `profiles.json` in the data folder, `{ "version": 1, "profiles": [ { id, name,
//! program, args, cwd, env, icon } ] }`, written through a temporary file and a rename. Every field
//! is checked with the core's limits when it is saved and when it is read: an entry that fails is
//! skipped on reading, so a hand-edited file never reaches the core.

use serde_json::{Map, Value, json};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

/// The file's name in the data folder.
pub const FILE: &str = "profiles.json";
/// The version of the file's shape.
const VERSION: u64 = 1;
/// What every custom profile's id starts with, so it never meets a detected one's (the core's rule).
pub const ID_PREFIX: &str = "custom:";
/// The longest id, in characters (the core's).
const ID_MAX: usize = 80;
/// The longest name, in characters (the core's).
pub const NAME_MAX: usize = 60;
/// The most arguments, and the longest one in bytes (the core's).
const ARGS_MAX: usize = 64;
const ARG_MAX_BYTES: usize = 4 * 1024;
/// The most environment entries, and the longest value in bytes (the core's).
const ENV_MAX: usize = 64;
const ENV_VALUE_MAX_BYTES: usize = 32 * 1024;
/// The longest icon name (the core's), and the one given when none is.
const ICON_MAX: usize = 40;
const DEFAULT_ICON: &str = "terminal";
/// The longest program and folder, in bytes: the layout's longest field.
const PATH_MAX_BYTES: usize = 4096;
/// The most profiles a workspace keeps: more than a + menu can show well.
pub const MAX_PROFILES: usize = 32;
/// A larger file is not read.
const MAX_FILE: u64 = 4 * 1024 * 1024;

/// One custom profile.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Custom {
    /// `custom:` then letters, digits, `_ . : -`: the id a session started from it reports.
    pub id: String,
    pub name: String,
    /// An absolute path, or a name the core looks up on `PATH`.
    pub program: String,
    pub args: Vec<String>,
    /// The folder a new session starts in; `None`: the workspace's.
    pub cwd: Option<String>,
    /// Added to the session's environment last.
    pub env: BTreeMap<String, String>,
    /// A Lucide name.
    pub icon: String,
}

impl Custom {
    /// The profile in `value` (`id` may be absent: a new one), every field checked; the error
    /// names the field (`program: …`), for the editor's line.
    pub fn parse(value: &Value) -> Result<Custom, String> {
        let Value::Object(map) = value else { return Err("profile: must be an object".into()) };
        if let Some(k) = map.keys().find(|k| !["id", "name", "program", "args", "cwd", "env", "icon"].contains(&k.as_str())) {
            return Err(format!("profile: unknown field {k:?}"));
        }
        let text = |key: &str| match map.get(key) {
            None | Some(Value::Null) => Ok(None),
            Some(Value::String(s)) => Ok(Some(s.clone())),
            Some(_) => Err(format!("{key}: must be a string")),
        };
        let args = match map.get("args") {
            None | Some(Value::Null) => Vec::new(),
            Some(Value::Array(list)) => {
                list.iter().map(|a| a.as_str().map(str::to_owned).ok_or("args: must be a list of strings")).collect::<Result<_, _>>()?
            }
            Some(_) => return Err("args: must be a list of strings".into()),
        };
        let env = match map.get("env") {
            None | Some(Value::Null) => BTreeMap::new(),
            Some(Value::Object(env)) => {
                env.iter().map(|(k, v)| v.as_str().map(|v| (k.clone(), v.to_owned())).ok_or(format!("env.{k}: must be a string"))).collect::<Result<_, _>>()?
            }
            Some(_) => return Err("env: must be an object of NAME: value".into()),
        };
        let custom = Custom {
            id: text("id")?.unwrap_or_default(),
            name: text("name")?.unwrap_or_default().trim().to_owned(),
            program: text("program")?.unwrap_or_default().trim().to_owned(),
            args,
            cwd: text("cwd")?.map(|c| c.trim().to_owned()).filter(|c| !c.is_empty()),
            env,
            icon: text("icon")?.filter(|i| !i.is_empty()).unwrap_or_else(|| DEFAULT_ICON.to_owned()),
        };
        custom.check()?;
        Ok(custom)
    }

    /// The core's rules for `terminal.create`'s `custom`, and the folder's; an empty `id` passes
    /// (the store gives one).
    fn check(&self) -> Result<(), String> {
        if !self.id.is_empty() && !valid_id(&self.id) {
            return Err(format!("id: must be \"{ID_PREFIX}\" then letters, digits, _ . : or -, at most {ID_MAX} characters"));
        }
        if self.name.is_empty() || self.name.chars().count() > NAME_MAX || self.name.contains('\0') {
            return Err(format!("name: must not be blank and at most {NAME_MAX} characters"));
        }
        if self.program.is_empty() || self.program.len() > PATH_MAX_BYTES || self.program.contains('\0') {
            return Err("program: must not be empty nor hold a NUL".into());
        }
        if self.args.len() > ARGS_MAX {
            return Err(format!("args: at most {ARGS_MAX} arguments"));
        }
        if let Some(i) = self.args.iter().position(|a| a.len() > ARG_MAX_BYTES || a.contains('\0')) {
            return Err(format!("args[{i}]: at most {} KiB and no NUL", ARG_MAX_BYTES / 1024));
        }
        if self.cwd.as_ref().is_some_and(|c| c.len() > PATH_MAX_BYTES || c.contains('\0')) {
            return Err(format!("cwd: at most {PATH_MAX_BYTES} bytes and no NUL"));
        }
        if self.env.len() > ENV_MAX {
            return Err(format!("env: at most {ENV_MAX} entries"));
        }
        for (name, value) in &self.env {
            check_env(name, value)?;
        }
        let lucide = |ch: char| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '-';
        if self.icon.len() > ICON_MAX || !self.icon.chars().all(lucide) {
            return Err(format!("icon: must be a Lucide name (a-z, 0-9, -), at most {ICON_MAX} characters"));
        }
        Ok(())
    }

    /// The whole profile, as the editor reads it and the file keeps it.
    pub fn to_json(&self) -> Value {
        json!({ "id": self.id, "name": self.name, "program": self.program, "args": self.args, "cwd": self.cwd, "env": self.env, "icon": self.icon })
    }

    /// The profile as the + menu lists it, beside the core's: no program, arguments or environment.
    pub fn to_listed(&self) -> Value {
        json!({ "id": self.id, "name": self.name, "icon": self.icon, "source": "custom", "default": false })
    }

    /// `terminal.create`'s `custom` param: the folder is not in it (it is `cwd`, beside it), and
    /// empty arguments and environment are left out.
    pub fn to_core(&self) -> Value {
        let mut out = Map::new();
        out.insert("id".into(), json!(self.id));
        out.insert("name".into(), json!(self.name));
        out.insert("program".into(), json!(self.program));
        if !self.args.is_empty() {
            out.insert("args".into(), json!(self.args));
        }
        if !self.env.is_empty() {
            out.insert("env".into(), json!(self.env));
        }
        out.insert("icon".into(), json!(self.icon));
        Value::Object(out)
    }
}

/// `id` is the core's custom profile id: the prefix, then at least one allowed character.
fn valid_id(id: &str) -> bool {
    let allowed = |ch: char| ch.is_ascii_alphanumeric() || "_.:-".contains(ch);
    id.starts_with(ID_PREFIX) && id.len() > ID_PREFIX.len() && id.chars().count() <= ID_MAX && id.chars().all(allowed)
}

/// One environment entry, as the core checks it: a portable name not starting with `PAPOTE_` in
/// any case, a value of at most 32 KiB without NUL.
fn check_env(name: &str, value: &str) -> Result<(), String> {
    let mut chars = name.chars();
    let portable = chars.next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_') && chars.all(|c| c.is_ascii_alphanumeric() || c == '_');
    if !portable {
        return Err(format!("env: {name:?} is not a variable name ([A-Za-z_][A-Za-z0-9_]*)"));
    }
    if name.get(..7).is_some_and(|p| p.eq_ignore_ascii_case("PAPOTE_")) {
        return Err(format!("env: {name:?}: names starting with PAPOTE_ are Papote's"));
    }
    if value.len() > ENV_VALUE_MAX_BYTES || value.contains('\0') {
        return Err(format!("env.{name}: at most {} KiB and no NUL", ENV_VALUE_MAX_BYTES / 1024));
    }
    Ok(())
}

/// The custom profiles and where they are kept.
#[derive(Debug)]
pub struct Store {
    folder: PathBuf,
    profiles: Vec<Custom>,
}

impl Store {
    /// The profiles kept in `folder`, read now.
    pub fn open(folder: impl Into<PathBuf>) -> Store {
        let folder = folder.into();
        let profiles = read(&folder.join(FILE));
        Store { folder, profiles }
    }

    pub fn profiles(&self) -> &[Custom] {
        &self.profiles
    }

    /// The profile of `id`, if kept.
    pub fn find(&self, id: &str) -> Option<&Custom> {
        self.profiles.iter().find(|p| p.id == id)
    }

    /// Turns `terminal.create` params naming a custom profile (`profile: "custom:…"`) into the
    /// core's form: `custom` in place of `profile`, and the profile's folder as `cwd` when the
    /// params give none (a Duplicate or a Restart gives the session's). Params naming a detected
    /// profile are left as they are. The profile is read from the store now, so a Restart starts
    /// it as it is now; a removed one is refused with a message saying so.
    ///
    /// For the person's view only. The agents' tools ([`crate::tools`]) never call this: an
    /// agent never starts a custom profile; `create_session` refuses a `custom:` id before
    /// asking, and the core refuses `custom` to an agent as well.
    pub fn create_params(&self, params: &mut Value) -> Result<(), String> {
        let Some(id) = params["profile"].as_str().filter(|p| p.starts_with(ID_PREFIX)) else { return Ok(()) };
        let profile = self.find(id).ok_or_else(|| format!("its custom profile ({id}) was removed: add it again from Custom profiles…"))?;
        let Value::Object(map) = params else { return Ok(()) };
        map.remove("profile");
        map.insert("custom".into(), profile.to_core());
        if map.get("cwd").is_none_or(Value::is_null)
            && let Some(cwd) = &profile.cwd
        {
            map.insert("cwd".into(), json!(cwd));
        }
        Ok(())
    }

    /// `{ profiles: [ … ] }`, whole, for the editor.
    pub fn to_json(&self) -> Value {
        json!({ "profiles": self.profiles.iter().map(Custom::to_json).collect::<Vec<_>>() })
    }

    /// Saves `profile`: in place when its id is kept, else added at the end with a new id made from
    /// its name (a given id that is not kept is refused: the profile was removed meanwhile).
    /// Written to the file before it is kept in memory, so a failed write changes nothing.
    pub fn save(&mut self, mut profile: Custom) -> Result<Custom, String> {
        let mut next = self.profiles.clone();
        if profile.id.is_empty() {
            if next.len() >= MAX_PROFILES {
                return Err(format!("at most {MAX_PROFILES} custom profiles: remove one first"));
            }
            profile.id = self.new_id(&profile.name);
            next.push(profile.clone());
        } else {
            let Some(at) = next.iter().position(|p| p.id == profile.id) else {
                return Err(format!("the custom profile {} is no longer kept: it was removed", profile.name));
            };
            next[at] = profile.clone();
        }
        self.write(&next)?;
        self.profiles = next;
        Ok(profile)
    }

    /// Removes the profile of `id`; `false` when it was not kept.
    pub fn remove(&mut self, id: &str) -> Result<bool, String> {
        let next: Vec<Custom> = self.profiles.iter().filter(|p| p.id != id).cloned().collect();
        if next.len() == self.profiles.len() {
            return Ok(false);
        }
        self.write(&next)?;
        self.profiles = next;
        Ok(true)
    }

    /// A new id: `custom:` and the name's letters and digits, lowercase, `-` between words, then
    /// `-2`, `-3`… when taken; `custom:profile` for a name without any.
    fn new_id(&self, name: &str) -> String {
        let mut slug = String::new();
        for ch in name.chars().flat_map(char::to_lowercase) {
            if ch.is_ascii_alphanumeric() {
                slug.push(ch);
            } else if !slug.is_empty() && !slug.ends_with('-') {
                slug.push('-');
            }
        }
        let slug: String = slug.trim_end_matches('-').chars().take(40).collect();
        let base = format!("{ID_PREFIX}{}", if slug.is_empty() { "profile" } else { slug.trim_end_matches('-') });
        let taken = |id: &str| self.profiles.iter().any(|p| p.id == id);
        if !taken(&base) {
            return base;
        }
        (2..).map(|n| format!("{base}-{n}")).find(|id| !taken(id)).unwrap_or(base)
    }

    /// Writes `profiles` through a temporary file and a rename.
    fn write(&self, profiles: &[Custom]) -> Result<(), String> {
        let text = json!({ "version": VERSION, "profiles": profiles.iter().map(Custom::to_json).collect::<Vec<_>>() }).to_string();
        let path = self.folder.join(FILE);
        let temporary = self.folder.join(format!(".{FILE}.tmp"));
        fs::write(&temporary, text).and_then(|()| fs::rename(&temporary, &path)).map_err(|e| {
            eprintln!("terminal: could not save the custom profiles in {}: {e}", path.display());
            format!("the custom profiles could not be saved: {e}")
        })
    }
}

/// The profiles in the file at `path`; none when it is missing, too large or not a profile file.
/// An entry that fails the checks, or repeats an id, is skipped.
fn read(path: &Path) -> Vec<Custom> {
    match fs::metadata(path) {
        Ok(meta) if meta.len() > MAX_FILE => {
            eprintln!("terminal: {} is over {MAX_FILE} bytes; no custom profile is read", path.display());
            return Vec::new();
        }
        Ok(_) => {}
        Err(_) => return Vec::new(),
    }
    let parsed = fs::read_to_string(path).map_err(|e| e.to_string()).and_then(|t| serde_json::from_str::<Value>(&t).map_err(|e| e.to_string()));
    let value = match parsed {
        Ok(value) if value["version"].as_u64() == Some(VERSION) => value,
        Ok(_) => {
            eprintln!("terminal: the custom profiles in {} are of another version; none is read", path.display());
            return Vec::new();
        }
        Err(why) => {
            eprintln!("terminal: could not read the custom profiles in {}: {why}", path.display());
            return Vec::new();
        }
    };
    let mut out: Vec<Custom> = Vec::new();
    for entry in value["profiles"].as_array().into_iter().flatten() {
        match Custom::parse(entry) {
            Ok(p) if !p.id.is_empty() && !out.iter().any(|o| o.id == p.id) && out.len() < MAX_PROFILES => out.push(p),
            Ok(p) => eprintln!("terminal: a custom profile without an id, repeated or past {MAX_PROFILES} is skipped: {}", p.name),
            Err(why) => eprintln!("terminal: a custom profile in {} is skipped: {why}", path.display()),
        }
    }
    out
}
