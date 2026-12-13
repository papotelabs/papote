//! What `papote-publish` says and reads beside its arguments: the long help texts, the
//! reports it prints after a command, and an image's input read from an inspect file. Kept out
//! of `main.rs` so the command list stays under the file cap as subcommands are added.

use anyhow::Context;
use papote_artifacts::image::{self, Digest, ImagePlatform};
use papote_artifacts::ops_image::VerifiedImage;
use papote_artifacts::ops_refresh::Refreshed;
use papote_artifacts::ops_rotate::Rotated;
use papote_artifacts::record::Channel;
use std::path::PathBuf;
use tough::schema::RoleType;

pub(crate) const REFRESH_HELP: &str = "\
A scheduled job on the release server, holding only the timestamp key:
    papote-publish refresh --only timestamp --key <timestamp key>
It must run more often than every 7 days, and fails once snapshot.json has expired: run \
`refresh --only snapshot --key <snapshot key> --key <timestamp key>` (30 days) or the full \
`refresh` (targets 365 days) from where those keys are kept.";

pub(crate) const IMAGE_HELP: &str = "\
Example, after `docker buildx build --platform linux/amd64,linux/arm64 --push`, either the \
digests buildx printed:
    papote-publish add-image 0.4.0 --channel beta --key <k> --digest sha256:<index> \\
        --platform linux/amd64=sha256:<manifest> --platform linux/arm64=sha256:<manifest>
or the registry's own answer:
    docker buildx imagetools inspect ghcr.io/papotelabs/papote-server:0.4.0 \\
        --format '{{json .Manifest}}' > inspect.json
    papote-publish add-image 0.4.0 --channel beta --key <k> --from-inspect inspect.json

The same record again changes nothing; the same version with another digest is refused: a tag \
can move, a recorded digest never does. promote and yank take papote-server/<version>. An \
operator reads the pin with `papote-publish verify-image <version> --root <trusted root.json>`.";

pub(crate) const ROTATE_HELP: &str = "\
Example, a new root key and the other roles keeping theirs:
    papote-publish rotate-root --old-root-key <old root key> --root-key <new root key> \\
        --targets-key <k> --snapshot-key <k> --timestamp-key <k>
Make the new keys first, outside the repository. With the same root key it renews the root \
(3 years) or replaces another role's key. Then run `feed --base-url <url>` (or `feed \
--installer-base <url>`) and publish the whole folder: clients trusting 1.root.json follow the chain on their next read. A new \
timestamp key must also reach the release server's scheduled `refresh --only timestamp`.";

pub(crate) const KEYS_HELP: &str = "\
Keys: papote-publish never makes a key. Make each one outside the repository folder, e.g. an \
Ed25519 key in PKCS#8 DER with
    openssl genpkey -algorithm ed25519 -outform DER -out <path>.der
(tuftool's `tuftool root gen-rsa-key <path>.pem` makes an RSA key that works too). Keep the \
root key offline; the repository folder is published, so a key inside it is refused.";

/// What `verify-image` says of a verified image; a yanked one fails, never to be deployed.
pub(crate) fn print_verified(version: &str, image: &VerifiedImage) -> anyhow::Result<()> {
    if image.record.yanked {
        anyhow::bail!("papote-server {version} is yanked: do not deploy it.");
    }
    println!("{}", image.file.pinned());
    println!("channel: {}", image.record.channel);
    if let Some(api) = image.record.api {
        println!("api: {api}");
    }
    for p in &image.file.platforms {
        match &p.digest {
            Some(d) => println!("platform: {} {d}", p.platform),
            None => println!("platform: {}", p.platform),
        }
    }
    Ok(())
}

/// What a partial refresh signed, and a warning when a role it left expires first, so a
/// scheduled job's log says which refresh is due.
pub(crate) fn print_refreshed(done: &Refreshed) {
    println!(
        "Re-signed timestamp.json (version {}, naming snapshot version {}), valid until {}.",
        done.timestamp_version, done.snapshot_version, done.timestamp_expires
    );
    if let Some((role, expires)) = &done.lapses_first {
        let needed = match role {
            RoleType::Snapshot => "`refresh --only snapshot` or a full `refresh`",
            _ => "a full `refresh` (with the targets key)",
        };
        eprintln!(
            "warning: {role}.json expires on {expires}, before this timestamp: \
             clients refuse the repository from then on. Run {needed} before then."
        );
    }
}

/// What `rotate-root` wrote.
pub(crate) fn print_rotated(done: &Rotated) {
    println!(
        "Wrote metadata/{}.root.json, valid until {}, and re-signed targets (version {}), \
         snapshot and timestamp under it. Publish the folder; clients follow the new root.",
        done.root_version, done.root_expires, done.targets_version
    );
}

/// What `feed` wrote: each channel's offer, or that it offers nothing.
pub(crate) fn print_feeds(written: &[(Channel, Option<String>)]) {
    for (channel, version) in written {
        match version {
            Some(v) => println!("updater/{channel}/latest.json offers Papote {v}."),
            None => println!("updater/{channel}/latest.json removed: {channel} offers no release."),
        }
    }
}

/// The index digest and platforms, from the arguments or from an inspect output file.
pub(crate) async fn image_input(
    digest: Option<String>,
    platforms: &[String],
    from_inspect: Option<PathBuf>,
) -> anyhow::Result<(Digest, Vec<ImagePlatform>)> {
    if let Some(path) = from_inspect {
        let size = tokio::fs::metadata(&path)
            .await
            .with_context(|| format!("reading {}", path.display()))?
            .len();
        anyhow::ensure!(
            size <= image::MAX_INSPECT_BYTES,
            "{} is too large to be an inspect output.",
            path.display()
        );
        let text = tokio::fs::read_to_string(&path)
            .await
            .with_context(|| format!("reading {}", path.display()))?;
        return Ok(image::from_inspect(&text)?);
    }
    let digest = digest.context("give --digest or --from-inspect")?;
    let platforms = platforms
        .iter()
        .map(|p| image::parse_platform_arg(p))
        .collect::<Result<_, _>>()?;
    Ok((Digest::parse(&digest)?, platforms))
}

pub(crate) fn print_list(title: &str, names: &[String]) {
    println!("{title}:");
    for name in names {
        println!("  {name}");
    }
}
