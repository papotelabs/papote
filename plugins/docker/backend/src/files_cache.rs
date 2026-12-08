//! The workspace's Docker files, kept between calls. The tab reads the containers every 2 to
//! 10 s, and each read needs the compose files' images (to match containers started without
//! compose): walking the whole workspace each time would cost seconds of file I/O on the
//! plugin's single lane in a large repository. The `files` call walks it again (the person opened
//! Files or pressed Read again); any other takes the kept walk, checked at most every
//! [`CHECK_MS`] against the folders' and files' modification times, one stat each, walked again
//! only when one changed.

use std::path::Path;

use crate::files::{self, DockerFiles, Stamps};

/// How long a walk is taken as it is before its stamps are checked.
pub const CHECK_MS: u64 = 30_000;

#[derive(Default)]
pub struct FilesCache {
    kept: Option<(DockerFiles, Stamps)>,
    /// When the stamps were last checked or the walk made, on the host's clock.
    checked_at: u64,
    /// How many walks were made, for the tests.
    pub walks: u32,
}

impl FilesCache {
    /// Walks the workspace again.
    pub fn fresh(&mut self, root: &Path, now_ms: u64) -> &DockerFiles {
        self.walks += 1;
        self.kept = Some(files::read_stamped(root));
        self.checked_at = now_ms;
        &self.kept.as_ref().expect("just walked").0
    }

    /// The kept walk; walked again when there is none, or when its stamps, checked at most every
    /// [`CHECK_MS`], say something changed.
    pub fn get(&mut self, root: &Path, now_ms: u64) -> &DockerFiles {
        let stale = match &self.kept {
            None => true,
            Some((_, stamps)) if now_ms.saturating_sub(self.checked_at) >= CHECK_MS => {
                self.checked_at = now_ms;
                stamps.changed()
            }
            Some(_) => false,
        };
        if stale {
            return self.fresh(root, now_ms);
        }
        &self.kept.as_ref().expect("kept").0
    }
}
