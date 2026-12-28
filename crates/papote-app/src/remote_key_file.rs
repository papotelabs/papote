//! The access key read from a file, for `PAPOTE_REMOTE_KEY_FILE`.

use crate::remote_address::AccessKey;
use std::io::Read;
use std::path::Path;
use zeroize::Zeroizing;

/// A key file is a few dozen bytes; a bigger one is not one.
pub const MAX_KEY_FILE: u64 = 4096;

/// Reads an access key from the file named by the environment, through one open handle and at most
/// [`MAX_KEY_FILE`] + 1 bytes. On Unix a file that group or others can read is refused. The error
/// names the file, never its content.
pub fn read_key_file(path: &Path) -> Result<AccessKey, String> {
    let shown = path.display();
    let not_a_key = || format!("{shown} is not a key file.");
    let file = match std::fs::File::open(path) {
        Ok(file) => file,
        // Windows cannot open a folder as a file: say what it is rather than "access denied".
        Err(_) if std::fs::metadata(path).is_ok_and(|m| !m.is_file()) => return Err(not_a_key()),
        Err(e) => return Err(format!("{shown} could not be read: {e}")),
    };
    let meta = file
        .metadata()
        .map_err(|e| format!("{shown} could not be read: {e}"))?;
    if !meta.is_file() {
        return Err(not_a_key());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if meta.permissions().mode() & 0o077 != 0 {
            return Err(format!(
                "{shown} can be read by other users: run chmod 600 on it, then start Papote again."
            ));
        }
    }
    let mut bytes = Zeroizing::new(Vec::new());
    file.take(MAX_KEY_FILE + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| format!("{shown} could not be read: {e}"))?;
    if bytes.len() as u64 > MAX_KEY_FILE {
        return Err(not_a_key());
    }
    let text = std::str::from_utf8(&bytes).map_err(|_| not_a_key())?;
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    AccessKey::parse(text).map_err(|why| format!("{shown}: {why}"))
}

/// Writes `bytes` to `path` as a key file should be kept: readable by its owner only on Unix.
#[cfg(test)]
pub fn write_private(path: &Path, bytes: impl AsRef<[u8]>) {
    std::fs::write(path, bytes).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))
            .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    }
}
