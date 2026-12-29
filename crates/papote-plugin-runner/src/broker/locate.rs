//! Where a path of the component is on the host, by its text ([`Broker::locate`]).

use std::path::{Component, Path, PathBuf};

use papote_core::plugin::sandbox::{Access, Preopen};

use super::Broker;

impl Broker {
    /// The pre-open `guest`, a path inside the component (`/workspace/src`), lies in, and its
    /// host path, by the text only: a pre-open whose access is at least `access`, the deepest
    /// winning. `..`, `.` and anything but plain names after the pre-open's name are refused.
    pub(crate) fn locate(&self, guest: &str, access: Access) -> Option<(&Preopen, PathBuf)> {
        let guest = guest.replace('\\', "/");
        let mut best: Option<(&Preopen, &str)> = None;
        for p in &self.preopens {
            let Some(rest) = guest.strip_prefix(p.guest.as_str()) else {
                continue;
            };
            if !(rest.is_empty() || rest.starts_with('/')) || p.access < access {
                continue;
            }
            if best.is_none_or(|(b, _)| p.guest.len() > b.guest.len()) {
                best = Some((p, rest));
            }
        }
        let (preopen, rest) = best?;
        let rest = rest.trim_start_matches('/');
        let plain = Path::new(rest)
            .components()
            .all(|c| matches!(c, Component::Normal(_)));
        if !plain {
            return None;
        }
        let path = if rest.is_empty() {
            preopen.host.clone()
        } else {
            preopen.host.join(rest)
        };
        Some((preopen, path))
    }
}
