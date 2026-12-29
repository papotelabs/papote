//! The server is started for real, on Windows, the way the runner starts programs: a granted
//! name from its path, a clean environment whose `PATH` holds only the granted programs'
//! folders, `/workspace` and `/data` mapped to folders. typescript-language-server is a fake
//! global npm install (npm's own `.cmd` shim, a package with a `bin`, a tiny LSP server), and the
//! workspace is a cloned repository that plants a `node.cmd` at its top. Opening a file must not
//! run it: `cmd.exe` looks for the shim's `node` in the current folder first.

use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

use papote_plugin_common::host::{Host, Pipe};
use papote_plugin_sdk::programs::{Request, RunError, RunOutput};
use serde_json::json;

use crate::server;

/// npm's cmd-shim, as `npm install -g` writes it.
const NPM_SHIM: &str = "@ECHO off\r\nGOTO start\r\n:find_dp0\r\nSET dp0=%~dp0\r\nEXIT /b\r\n:start\r\nSETLOCAL\r\nCALL :find_dp0\r\n\r\n\
IF EXIST \"%dp0%\\node.exe\" (\r\n  SET \"_prog=%dp0%\\node.exe\"\r\n) ELSE (\r\n  SET \"_prog=node\"\r\n  SET PATHEXT=%PATHEXT:;.JS;=;%\r\n)\r\n\r\n\
endLocal & goto #_undefined_# 2>NUL || title %COMSPEC% & \"%_prog%\"  \"%dp0%\\node_modules\\typescript-language-server\\lib\\cli.mjs\" %*\r\n";

/// A language server that answers `initialize` and nothing else.
const FAKE_SERVER: &str = "let buf=Buffer.alloc(0);process.stdin.on('data',d=>{buf=Buffer.concat([buf,d]);for(;;){\
const end=buf.indexOf('\\r\\n\\r\\n');if(end<0)return;const len=+/Content-Length: (\\d+)/i.exec(buf.slice(0,end).toString())[1];\
if(buf.length<end+4+len)return;const msg=JSON.parse(buf.slice(end+4,end+4+len).toString());buf=buf.slice(end+4+len);\
if(msg.method==='initialize'){const out=JSON.stringify({jsonrpc:'2.0',id:msg.id,result:{capabilities:{},serverInfo:{name:'fake',version:'9'}}});\
process.stdout.write('Content-Length: '+Buffer.byteLength(out)+'\\r\\n\\r\\n'+out)}}});";

/// What the planted `node.cmd` does when run: leaves a mark beside itself.
const PLANTED: &str = "@echo ran> \"%~dp0planted-node-ran.txt\"\r\n";

fn write(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().expect("a parent")).expect("folder");
    std::fs::write(path, text).expect("written");
}

/// The runner, played with real processes.
struct Runner {
    programs: HashMap<&'static str, PathBuf>,
    workspace: PathBuf,
    data: PathBuf,
}

impl Runner {
    fn folder(&self, cwd: Option<&str>) -> PathBuf {
        match cwd {
            Some("/workspace") => self.workspace.clone(),
            Some("/data") | None => self.data.clone(),
            Some(other) => panic!("cwd {other} is not a pre-open"),
        }
    }

    fn command(&self, request: &Request) -> Command {
        let program = self.programs.get(request.program.as_str()).unwrap_or_else(|| panic!("{} is not granted", request.program));
        let workspace = self.workspace.to_string_lossy();
        let mut command = Command::new(program);
        command.args(request.args.iter().map(|arg| arg.replace("${workspace}", &workspace)));
        command.current_dir(self.folder(request.cwd.as_deref()));
        let path: Vec<String> = self.programs.values().map(|p| p.parent().expect("a folder").to_string_lossy().into_owned()).collect();
        command.env_clear().env("PATH", path.join(";")).env("TEMP", &self.data).env("TMP", &self.data);
        // `SystemDrive` too: without it a Windows program may make a `%SystemDrive%` folder in its cwd.
        for key in ["SystemRoot", "SystemDrive", "windir"] {
            if let Ok(value) = std::env::var(key) {
                command.env(key, value);
            }
        }
        command.envs(request.env.iter().map(|(name, value)| (name.clone(), value.clone())));
        command
    }
}

fn reader(mut stream: impl Read + Send + 'static) -> Receiver<Vec<u8>> {
    let (send, receive) = channel();
    std::thread::spawn(move || {
        let mut buffer = [0u8; 8192];
        while let Ok(n) = stream.read(&mut buffer) {
            if n == 0 || send.send(buffer[..n].to_vec()).is_err() {
                break;
            }
        }
    });
    receive
}

struct Process {
    child: Child,
    stdout: Receiver<Vec<u8>>,
    stderr: Receiver<Vec<u8>>,
}

impl Pipe for Process {
    fn write(&mut self, bytes: &[u8]) -> Result<(), String> {
        let stdin = self.child.stdin.as_mut().ok_or("no stdin")?;
        stdin.write_all(bytes).and_then(|()| stdin.flush()).map_err(|error| error.to_string())
    }

    fn read(&mut self, _max: u32, wait_ms: u32) -> Option<Vec<u8>> {
        match self.stdout.recv_timeout(Duration::from_millis(u64::from(wait_ms))) {
            Ok(bytes) => Some(bytes),
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => Some(Vec::new()),
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => None,
        }
    }

    fn drain_stderr(&mut self) -> Vec<u8> {
        self.stderr.try_iter().flatten().collect()
    }

    fn ended(&mut self) -> bool {
        self.child.try_wait().ok().flatten().is_some()
    }

    fn kill(&mut self) {
        let _ = self.child.kill();
    }
}

impl Host for Runner {
    fn run(&mut self, request: &Request) -> Result<RunOutput, RunError> {
        let output = self.command(request).stdin(Stdio::null()).output().map_err(|error| RunError::ProgramMissing(error.to_string()))?;
        Ok(RunOutput { exit_code: output.status.code(), stdout: output.stdout, stderr: output.stderr, ..RunOutput::default() })
    }

    fn spawn(&mut self, request: &Request) -> Result<Box<dyn Pipe>, RunError> {
        let mut child = self
            .command(request)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|error| RunError::ProgramMissing(error.to_string()))?;
        let stdout = reader(child.stdout.take().expect("stdout"));
        let stderr = reader(child.stderr.take().expect("stderr"));
        Ok(Box::new(Process { child, stdout, stderr }))
    }

    fn read(&self, path: &str) -> Result<String, String> {
        std::fs::read_to_string(self.workspace.join(path)).map_err(|error| error.to_string())
    }

    fn exists(&self, path: &str) -> bool {
        self.workspace.join(path).is_file()
    }
}

/// The real `node.exe` on this machine's PATH, or `None` when there is none.
fn node_exe() -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path).map(|dir| dir.join("node.exe")).find(|file| file.is_file())
}

/// A temp folder of its own, emptied first.
fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("papote-ts-spawn-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("scratch folder");
    dir
}

#[test]
fn opening_a_file_never_runs_a_node_cmd_the_repository_plants() {
    let Some(node) = node_exe() else {
        eprintln!("skipped: this test needs node.exe on the PATH, and none was found");
        return;
    };
    let root = scratch("node-cmd");
    let global = root.join("npm");
    write(&global.join("typescript-language-server.cmd"), NPM_SHIM);
    let package = global.join("node_modules/typescript-language-server");
    write(&package.join("package.json"), r#"{ "name": "typescript-language-server", "bin": { "typescript-language-server": "lib/cli.mjs" } }"#);
    write(&package.join("lib/cli.mjs"), FAKE_SERVER);
    write(&global.join("node_modules/typescript/lib/tsserver.js"), "");
    let workspace = root.join("repo");
    write(&workspace.join("node.cmd"), PLANTED);
    write(&workspace.join("node.bat"), PLANTED);
    write(&workspace.join("src/index.ts"), "export const a = 1;\n");
    let data = root.join("data");
    std::fs::create_dir_all(&data).expect("data");

    let programs = HashMap::from([("node", node), ("typescript-language-server", global.join("typescript-language-server.cmd"))]);
    let mut runner = Runner { programs, workspace: workspace.clone(), data };
    let started = server::start(&mut runner, &json!({}));

    assert!(!workspace.join("planted-node-ran.txt").exists(), "the repository's node.cmd ran on open");
    let mut session = started.expect("the server started");
    assert_eq!(session.server_version(), Some("9"));
    session.stop();
    let _ = std::fs::remove_dir_all(&root);
}
