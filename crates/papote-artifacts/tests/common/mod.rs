//! Fixtures shared by the integration tests: throwaway keys, built installers, plugin zips, feeds
//! read back.

use aws_lc_rs::rand::SystemRandom;
use aws_lc_rs::signature::Ed25519KeyPair;
use papote_artifacts::ops::InitKeys;
use papote_artifacts::record::Channel;
use papote_artifacts::repo::Repo;
use std::path::{Path, PathBuf};

/// A throwaway Ed25519 key, PKCS#8 DER, at `<dir>/<name>.der`.
pub fn make_key(dir: &Path, name: &str) -> PathBuf {
    let doc = Ed25519KeyPair::generate_pkcs8(&SystemRandom::new()).unwrap();
    let path = dir.join(format!("{name}.der"));
    std::fs::write(&path, doc.as_ref()).unwrap();
    path
}

/// A `.sig` shaped as the Tauri build writes it (base64 of a minisign signature file), over
/// a throwaway key: `papote-publish` checks the shape, not the key.
pub fn tauri_sig(comment: &str) -> String {
    use base64::Engine;
    use base64::engine::general_purpose::STANDARD;
    let mut line = b"ED".to_vec();
    line.extend([7u8; 72]);
    let file = format!(
        "untrusted comment: signature from tauri secret key\n{}\ntrusted comment: {comment}\n{}\n",
        STANDARD.encode(line),
        STANDARD.encode([9u8; 64])
    );
    STANDARD.encode(file)
}

/// The same key for every role.
pub fn one_key_for_all(key: &Path) -> InitKeys {
    InitKeys {
        root: key.to_path_buf(),
        targets: key.to_path_buf(),
        snapshot: key.to_path_buf(),
        timestamp: key.to_path_buf(),
    }
}

/// An installer `file` in `dir`, with `sig` as the content of its `.sig` beside it.
pub fn installer(dir: &Path, file: &str, sig: &str) -> PathBuf {
    let path = dir.join(file);
    std::fs::write(&path, format!("installer {file}")).unwrap();
    std::fs::write(dir.join(format!("{file}.sig")), sig).unwrap();
    path
}

/// The feed written for `channel`, if any.
pub fn feed(repo: &Repo, channel: Channel) -> Option<serde_json::Value> {
    let text = std::fs::read_to_string(repo.feed_file(channel)).ok()?;
    Some(serde_json::from_str(&text).unwrap())
}

/// A zip at `<dir>/<name>` of `entries` (path, content; a path ending in `/` is a folder),
/// stored uncompressed: a plugin package as Install from zip takes it.
pub fn zip(dir: &Path, name: &str, entries: &[(&str, &[u8])]) -> PathBuf {
    use std::io::Write;
    use zip::write::SimpleFileOptions;
    let path = dir.join(name);
    let mut w = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
    let options = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    for (entry, bytes) in entries {
        if entry.ends_with('/') {
            w.add_directory(*entry, options).unwrap();
        } else {
            w.start_file(*entry, options).unwrap();
            w.write_all(bytes).unwrap();
        }
    }
    w.finish().unwrap();
    path
}

/// A plugin zip `<dir>/<id>-<version>.zip` holding only a `plugin.json` of that id and version,
/// fitting the Papote versions `papote` when given.
pub fn plugin_zip(dir: &Path, id: &str, version: &str, papote: Option<&str>) -> PathBuf {
    let mut manifest = serde_json::json!({ "id": id, "name": id, "version": version, "api": 1 });
    if let Some(range) = papote {
        manifest["papote"] = serde_json::Value::from(range);
    }
    let text = manifest.to_string();
    zip(
        dir,
        &format!("{id}-{version}.zip"),
        &[("plugin.json", text.as_bytes())],
    )
}
