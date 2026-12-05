//! `papote-publish`: edits Papote's release repository, a TUF repository of static files
//! (see the `papote_artifacts` library for the layout). It signs with keys the person gives
//! by path and never makes or writes a key.

use anyhow::Context;
use clap::{Parser, Subcommand};
use papote_artifacts::image::{self, DEFAULT_REFERENCE, Digest, ImagePlatform};
use papote_artifacts::ops::{self, InitKeys};
use papote_artifacts::ops_image::{self, NewImage, VerifiedImage};
use papote_artifacts::ops_plugin::{self, PluginChecks};
use papote_artifacts::ops_refresh::{self, Level, Refreshed};
use papote_artifacts::record::{ApiRange, Channel};
use papote_artifacts::repo::{Keys, ROOT_FILE, Repo};
use papote_artifacts::trust;
use std::path::PathBuf;
use tough::schema::RoleType;

const REFRESH_HELP: &str = "\
A scheduled job on the release server, holding only the timestamp key:
    papote-publish refresh --only timestamp --key <timestamp key>
It must run more often than every 7 days, and fails once snapshot.json has expired: run \
`refresh --only snapshot --key <snapshot key> --key <timestamp key>` (30 days) or the full \
`refresh` (targets 365 days) from where those keys are kept.";

const IMAGE_HELP: &str = "\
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

const KEYS_HELP: &str = "\
Keys: papote-publish never makes a key. Make each one outside the repository folder, e.g. an \
Ed25519 key in PKCS#8 DER with
    openssl genpkey -algorithm ed25519 -outform DER -out <path>.der
(tuftool's `tuftool root gen-rsa-key <path>.pem` makes an RSA key that works too). Keep the \
root key offline; the repository folder is published, so a key inside it is refused.";

/// Edits Papote's release repository: Papote installers, plugin packages and server image
/// records, signed TUF metadata, and Tauri's update feed per channel.
#[derive(Parser)]
#[command(name = "papote-publish", version, after_help = KEYS_HELP)]
struct Cli {
    /// The repository folder.
    #[arg(long, global = true, default_value = ".")]
    repo: PathBuf,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Makes a new, empty repository signed with existing keys (one key may serve several roles).
    #[command(after_help = KEYS_HELP)]
    Init {
        /// The key of every role not given its own.
        #[arg(long)]
        key: Option<PathBuf>,
        /// The root role's key (signs root.json; keep it offline).
        #[arg(long)]
        root_key: Option<PathBuf>,
        /// The targets role's key.
        #[arg(long)]
        targets_key: Option<PathBuf>,
        /// The snapshot role's key.
        #[arg(long)]
        snapshot_key: Option<PathBuf>,
        /// The timestamp role's key.
        #[arg(long)]
        timestamp_key: Option<PathBuf>,
    },
    /// Adds a Papote installer and its .sig (beside it, written by a signed Tauri build) under
    /// targets/papote/<version>/.
    AddRelease {
        /// The installer, e.g. target/release/bundle/nsis/Papote_0.3.0_x64-setup.exe.
        installer: PathBuf,
        /// The channel it is published on.
        #[arg(long)]
        channel: Channel,
        /// Release notes, shown by the updater.
        #[arg(long, conflicts_with = "notes_file")]
        notes: Option<String>,
        /// A file holding the release notes.
        #[arg(long)]
        notes_file: Option<PathBuf>,
        #[command(flatten)]
        keys: KeyArgs,
    },
    /// Adds a plugin zip (the one Install from zip takes) under
    /// targets/plugins/<id>/<version>/, with its logo beside it. Id, version, Papote range and
    /// the card come from the zip's plugin.json.
    AddPlugin {
        /// The plugin's zip: plugin.json at its root or in its one top folder.
        package: PathBuf,
        /// The channel it is published on.
        #[arg(long)]
        channel: Channel,
        /// A check: refused unless plugin.json's id is this.
        #[arg(long)]
        id: Option<String>,
        /// A check: refused unless plugin.json's version is this.
        #[arg(long)]
        version: Option<String>,
        /// A check: refused unless plugin.json's papote range is this, e.g. ">=0.3.0 <0.5.0".
        #[arg(long)]
        papote: Option<String>,
        /// Marks a patch or security fix, which the "patch and security only" update policy
        /// applies.
        #[arg(long)]
        security: bool,
        #[command(flatten)]
        keys: KeyArgs,
    },
    /// Records a pushed server image's digest under targets/papote-server/<version>/image.json,
    /// the signed pin an operator deploys by. Touches no registry: give the digest buildx
    /// printed, or its inspect output.
    #[command(after_help = IMAGE_HELP)]
    AddImage {
        /// The server's version (semver), e.g. 0.4.0.
        version: String,
        /// The channel it is published on.
        #[arg(long)]
        channel: Channel,
        /// The image's repository, without tag or digest.
        #[arg(long, default_value = DEFAULT_REFERENCE)]
        reference: String,
        /// The digest of the multi-platform index (sha256:<64 hex>).
        #[arg(long, required_unless_present = "from_inspect", requires = "platforms")]
        digest: Option<String>,
        /// A platform of the index, os/arch[/variant][=sha256:<manifest digest>] (repeat).
        #[arg(long = "platform", conflicts_with = "from_inspect")]
        platforms: Vec<String>,
        /// A file holding `docker buildx imagetools inspect <ref> --format '{{json .Manifest}}'`:
        /// the index digest and platforms are read from it.
        #[arg(long, conflicts_with = "digest")]
        from_inspect: Option<PathBuf>,
        /// The client API the server speaks (hello's `api`); defaults to this build's.
        #[arg(long, default_value_t = papote_core::API_VERSION)]
        api: u32,
        #[command(flatten)]
        keys: KeyArgs,
    },
    /// Reads a server image's record as a client does (from a root you trust, expiry enforced,
    /// never older than a copy read before) and prints the reference pinned to its digest.
    /// Refuses a yanked image.
    VerifyImage {
        /// The server's version.
        version: String,
        /// The root.json you trust (kept apart from the copy being read: one inside the
        /// repository folder is refused).
        #[arg(long)]
        root: PathBuf,
        /// Where the last metadata trusted is kept, so an older copy is refused as a rollback
        /// (outside the repository folder). Defaults to a per-user folder:
        /// %LOCALAPPDATA%\papote-publish\tuf-state on Windows,
        /// $XDG_STATE_HOME/papote-publish/tuf-state (or ~/.local/state/...) elsewhere.
        #[arg(long)]
        state: Option<PathBuf>,
    },
    /// Moves a target (e.g. papote/0.3.0, plugins/wiki/1.2.0, papote-server/0.4.0) to another
    /// channel.
    Promote {
        /// The version folder or file.
        target: String,
        /// The channel to move it to.
        #[arg(long)]
        to: Channel,
        #[command(flatten)]
        keys: KeyArgs,
    },
    /// Marks a target yanked: offered to no one; the file stays.
    Yank {
        /// The version folder or file.
        target: String,
        #[command(flatten)]
        keys: KeyArgs,
    },
    /// Re-signs the metadata (targets, snapshot and timestamp: give their keys) with fresh
    /// expiry dates, before they lapse. With --only, re-signs less with fewer keys, e.g. a
    /// scheduled job on the release server without the targets key.
    #[command(after_help = REFRESH_HELP)]
    Refresh {
        /// Re-sign only timestamp.json (`timestamp`: the timestamp key alone, 7 days), or
        /// snapshot.json and timestamp.json (`snapshot`: their keys, 30 days). Any other key is
        /// refused.
        #[arg(long, value_enum)]
        only: Option<RefreshOnly>,
        #[command(flatten)]
        keys: KeyArgs,
    },
    /// Copies an offline export: all metadata and the files a channel offers.
    Export {
        /// A new or empty folder outside the repository.
        dest: PathBuf,
        /// The channel whose files are copied (beta includes stable).
        #[arg(long, default_value = "stable")]
        channel: Channel,
        /// Plugins only, no Papote installers (e.g. the installer's starter set).
        #[arg(long)]
        plugins_only: bool,
    },
    /// Writes updater/<channel>/latest.json, Tauri's feed, for each channel.
    Feed {
        /// The address the repository folder is served at (https), e.g. what the app was
        /// built with as PAPOTE_RELEASE_URL.
        #[arg(long)]
        base_url: String,
    },
}

/// What `refresh --only` re-signs.
#[derive(Clone, Copy, clap::ValueEnum)]
enum RefreshOnly {
    /// timestamp.json alone.
    Timestamp,
    /// snapshot.json and timestamp.json.
    Snapshot,
}

impl From<RefreshOnly> for Level {
    fn from(only: RefreshOnly) -> Level {
        match only {
            RefreshOnly::Timestamp => Level::Timestamp,
            RefreshOnly::Snapshot => Level::Snapshot,
        }
    }
}

#[derive(clap::Args)]
struct KeyArgs {
    /// A signing key (repeat for each role's key: targets, snapshot, timestamp).
    #[arg(long = "key", required = true)]
    paths: Vec<PathBuf>,
}

impl KeyArgs {
    /// Reads the keys given, refusing any inside the repository folder.
    async fn read(&self, repo: &Repo) -> anyhow::Result<Keys> {
        Ok(Keys::read(repo, &self.paths).await?)
    }
}

/// The key of `role` for `init`: its own `--<role>-key`, else the shared `--key`.
fn role_key(own: Option<PathBuf>, shared: Option<&PathBuf>, role: &str) -> anyhow::Result<PathBuf> {
    own.or_else(|| shared.cloned())
        .with_context(|| format!("give the {role} key with --{role}-key or --key"))
}

/// A release's notes: the file's text when `--notes-file` is given, else `--notes`.
async fn release_notes(
    notes: Option<String>,
    notes_file: Option<PathBuf>,
) -> anyhow::Result<Option<String>> {
    let Some(path) = notes_file else {
        return Ok(notes);
    };
    let text = tokio::fs::read_to_string(&path)
        .await
        .with_context(|| format!("reading {}", path.display()))?;
    Ok(Some(text))
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    let repo = Repo::at(&cli.repo)?;
    match cli.command {
        Command::Init {
            key,
            root_key,
            targets_key,
            snapshot_key,
            timestamp_key,
        } => {
            let keys = InitKeys {
                root: role_key(root_key, key.as_ref(), "root")?,
                targets: role_key(targets_key, key.as_ref(), "targets")?,
                snapshot: role_key(snapshot_key, key.as_ref(), "snapshot")?,
                timestamp: role_key(timestamp_key, key.as_ref(), "timestamp")?,
            };
            ops::init(&repo, &keys).await?;
            println!(
                "A new release repository is in {}. Ship metadata/{} with Papote as its trust anchor.",
                repo.dir().display(),
                ROOT_FILE
            );
        }
        Command::AddRelease {
            installer,
            channel,
            notes,
            notes_file,
            keys,
        } => {
            let notes = release_notes(notes, notes_file).await?;
            let keys = keys.read(&repo).await?;
            let added = ops::add_release(&repo, &keys, &installer, channel, notes).await?;
            print_list("Added on the release repository", &added);
            println!("Run `papote-publish feed --base-url <url>` to offer it to the updater.");
        }
        Command::AddPlugin {
            package,
            channel,
            id,
            version,
            papote,
            security,
            keys,
        } => {
            let keys = keys.read(&repo).await?;
            let checks = PluginChecks {
                id,
                version,
                papote,
            };
            let added =
                ops_plugin::add_plugin(&repo, &keys, &package, channel, &checks, security).await?;
            print_list("Added on the release repository", &added);
        }
        Command::AddImage {
            version,
            channel,
            reference,
            digest,
            platforms,
            from_inspect,
            api,
            keys,
        } => {
            let (digest, platforms) = image_input(digest, &platforms, from_inspect).await?;
            let keys = keys.read(&repo).await?;
            let image = NewImage {
                reference,
                digest,
                platforms,
                version,
                channel,
                api: ApiRange::exactly(api),
            };
            let added = ops_image::add_image(&repo, &keys, image).await?;
            let verb = if added.already {
                "Already recorded, unchanged"
            } else {
                "Recorded on the release repository"
            };
            println!("{verb}: {}", added.target);
            println!("  {}", added.file.pinned());
            println!("  channel {channel}, api {api}");
        }
        Command::VerifyImage {
            version,
            root,
            state,
        } => {
            let state = state.or_else(trust::default_state_dir).context(
                "no per-user folder is known for the TUF state (no LOCALAPPDATA or HOME): \
                 give one with --state",
            )?;
            trust::check_outside(&repo, &root, &state).await?;
            let root = tokio::fs::read(&root)
                .await
                .with_context(|| format!("reading {}", root.display()))?;
            let image = ops_image::verify_image(&repo, &root, &state, &version).await?;
            print_verified(&version, &image)?;
        }
        Command::Promote { target, to, keys } => {
            let keys = keys.read(&repo).await?;
            let moved = ops::promote(&repo, &keys, &target, to).await?;
            print_list(&format!("Moved to {to}"), &moved);
        }
        Command::Yank { target, keys } => {
            let keys = keys.read(&repo).await?;
            let yanked = ops::yank(&repo, &keys, &target).await?;
            print_list("Yanked (the files stay)", &yanked);
        }
        Command::Refresh {
            only: Some(only),
            keys,
        } => {
            let done = ops_refresh::refresh_partial(&repo, only.into(), &keys.paths).await?;
            print_refreshed(&done);
        }
        Command::Refresh { only: None, keys } => {
            let keys = keys.read(&repo).await?;
            let version = ops::refresh(&repo, &keys).await?;
            println!("Re-signed (targets version {version}).");
        }
        Command::Export {
            dest,
            channel,
            plugins_only,
        } => {
            let copied = ops::export(&repo, &dest, channel, plugins_only).await?;
            print_list(&format!("Exported to {}", dest.display()), &copied);
        }
        Command::Feed { base_url } => {
            print_feeds(&ops::write_feeds(&repo, &base_url).await?);
        }
    }
    Ok(())
}

/// What `verify-image` says of a verified image; a yanked one fails, never to be deployed.
fn print_verified(version: &str, image: &VerifiedImage) -> anyhow::Result<()> {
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
fn print_refreshed(done: &Refreshed) {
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

/// What `feed` wrote: each channel's offer, or that it offers nothing.
fn print_feeds(written: &[(Channel, Option<String>)]) {
    for (channel, version) in written {
        match version {
            Some(v) => println!("updater/{channel}/latest.json offers Papote {v}."),
            None => println!("updater/{channel}/latest.json removed: {channel} offers no release."),
        }
    }
}

/// The index digest and platforms, from the arguments or from an inspect output file.
async fn image_input(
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

fn print_list(title: &str, names: &[String]) {
    println!("{title}:");
    for name in names {
        println!("  {name}");
    }
}
