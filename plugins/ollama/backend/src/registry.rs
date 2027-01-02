//! A tag's manifest on registry.ollama.ai (`/v2/<namespace>/<name>/manifests/<tag>`, Docker's
//! manifest v2): its layers and config, each with its digest and size. The download's exact size
//! is their sum; the layers' digests let the pull's progress, which `ollama pull` prints per
//! layer, be read against their sizes.

use serde_json::Value;

/// The manifest's media type, as the registry serves it.
pub const ACCEPT: &str = "application/vnd.docker.distribution.manifest.v2+json";
/// The most of a manifest read: a few hundred bytes a layer.
pub const MAX_MANIFEST: usize = 256 * 1024;
/// The most layers read.
const MAX_LAYERS: usize = 64;

/// One blob of the tag: its digest (`sha256:` and 64 hex digits) and size in bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Layer {
    pub digest: String,
    pub size: u64,
}

impl Layer {
    /// The 12 hex digits `ollama pull` names the layer by.
    pub fn short(&self) -> &str {
        &self.digest[7..19]
    }
}

/// The manifest: the blobs to download, the config among them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Manifest {
    pub layers: Vec<Layer>,
}

impl Manifest {
    /// Bytes to download: the sum of the blobs.
    pub fn total(&self) -> u64 {
        self.layers
            .iter()
            .map(|l| l.size)
            .fold(0, u64::saturating_add)
    }
}

fn layer(v: &Value) -> Option<Layer> {
    let digest = v["digest"].as_str()?;
    let hex = digest.strip_prefix("sha256:")?;
    if hex.len() != 64
        || !hex
            .chars()
            .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
    {
        return None;
    }
    Some(Layer {
        digest: digest.to_owned(),
        size: v["size"].as_u64()?,
    })
}

/// The manifest in `body`, or why it is not one.
pub fn parse(body: &[u8]) -> Result<Manifest, String> {
    let bad = || "registry.ollama.ai answered a manifest this plugin could not read".to_owned();
    let doc: Value = serde_json::from_slice(body).map_err(|_| bad())?;
    let list = doc["layers"].as_array().ok_or_else(bad)?;
    if list.is_empty() || list.len() > MAX_LAYERS {
        return Err(bad());
    }
    let mut layers = list
        .iter()
        .map(layer)
        .collect::<Option<Vec<_>>>()
        .ok_or_else(bad)?;
    if !doc["config"].is_null() {
        layers.push(layer(&doc["config"]).ok_or_else(bad)?);
    }
    Ok(Manifest { layers })
}
