//! The command line: argument parsing and dispatch.
pub mod issues;
pub mod indexes;
pub mod publish;
pub mod remote_helper;
pub mod get;
pub mod host;
use indexes::*;
use remote_helper::*;
use crate::prelude::*;
use crate::net;
use clap::{Parser, Subcommand};
use net::Net;

#[derive(Parser)]
#[command(name = "gitseed", version, about = "Peer-to-peer git hosting that survives takedowns.\n\nPublish:  gitseed init && gitseed publish\nGet:      gitseed clone gitseed://<key>/<name>\nVerify:   gitseed verify gitseed://<key>/<name> --ref v1.0\nHost:     gitseed seed add gitseed://<key>/<name> && gitseed seed")]
pub(crate) struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
pub(crate) enum Cmd {
    /// Create your publishing key and a separate recovery (next) key.
    Keygen {
        #[arg(long, default_value = "default")]
        name: String,
        /// Write the recovery key here (e.g. a USB stick) instead of keeping it on this machine.
        #[arg(long)]
        recovery_out: Option<PathBuf>,
    },
    /// Show your keys and where things are stored.
    Whoami {
        #[arg(long, default_value = "default")]
        name: String,
    },
    /// Write a .gitseed file for this repository.
    Init {
        #[arg(long)]
        name: Option<String>,
        /// Join an existing project as a co-maintainer (its gitseed:// address).
        #[arg(long)]
        address: Option<String>,
        /// Refs to publish (default: all branches and tags). e.g. --include main --include 'v*'
        #[arg(long)]
        include: Vec<String>,
        /// URL that will contain your key (e.g. https://example.org/.well-known/gitseed).
        #[arg(long)]
        proof: Vec<String>,
        /// none | tags | all
        #[arg(long, default_value = "none")]
        require_signed: String,
        /// ssh public key file of a git signer, as principal=path (e.g. alice@x.org=~/.ssh/id_ed25519.pub)
        #[arg(long)]
        git_signer: Vec<String>,
        #[arg(long, default_value = "")]
        description: String,
        #[arg(long, default_value = "")]
        license: String,
    },
    /// Publish (or update) this repository. Safe to run repeatedly: only new history is uploaded.
    Publish {
        #[arg(long)]
        dry_run: bool,
        /// Confirm the first publish non-interactively (it is permanent).
        #[arg(long)]
        yes_forever: bool,
        #[arg(long)]
        allow_secrets: bool,
        /// Allow publishing rewritten branch history.
        #[arg(long)]
        force: bool,
        /// Keep seeding until N other peers fetched the new data.
        #[arg(long, default_value_t = 0)]
        wait_seeders: usize,
        /// This repo is a clone of another project: publish it as a NEW project under your own key.
        #[arg(long)]
        fork: bool,
    },
    /// Publish a release: a (signed) tag plus release files, all pinned by hash in the signed snapshot.
    Release {
        tag: String,
        files: Vec<PathBuf>,
        #[arg(long)]
        yes_forever: bool,
    },
    /// Ask mirrors to stop listing an earlier snapshot (advisory; the data may already be copied).
    Retract { snapshot: String },
    /// Add or remove a maintainer key (requires the root key).
    Maintainer {
        #[command(subcommand)]
        op: MaintOp,
    },
    /// Rotate your root key to the pre-committed recovery key (e.g. after losing your laptop).
    Rotate {
        #[arg(long, default_value = "default")]
        key: String,
        /// Your offline recovery key file.
        #[arg(long)]
        recovery_key: Option<PathBuf>,
        /// The project's address (default: from .gitseed / this clone).
        #[arg(long)]
        address: Option<String>,
    },
    /// Download and verify a project.
    Clone {
        address: String,
        dir: Option<PathBuf>,
        /// Only these refs (branch, tag, or glob). Repeatable.
        #[arg(long = "ref")]
        refs: Vec<String>,
        #[arg(long)]
        trust_new_key: bool,
    },
    /// Update a clone, showing what changed and who signed it first.
    Pull {
        #[arg(long)]
        yes: bool,
        /// Ignore the waiting period (git config gitseed.delay, hours).
        #[arg(long)]
        now: bool,
    },
    /// Show every branch, tag and release with who signed it, and check authorship.
    #[command(alias = "refs")]
    Verify {
        address: Option<String>,
        #[arg(long = "ref")]
        refs: Vec<String>,
        #[arg(long)]
        json: bool,
    },
    /// Check that a downloaded file (e.g. a release binary) is a signed release file of the project.
    VerifyFile { address: String, file: PathBuf },
    /// Search projects this machine knows (from clones, seeds and imported indexes).
    Search { query: Vec<String> },
    /// Host projects. `gitseed seed` runs the daemon; subcommands manage what it seeds.
    Seed {
        #[command(subcommand)]
        op: Option<SeedOp>,
    },
    /// Copies in the swarm of each project's critical data, least-seeded first.
    Health {
        #[arg(long)]
        needs_me: bool,
    },
    /// Delete stored data no rule needs any more.
    Gc {
        #[arg(long)]
        dry_run: bool,
        /// Over the quota? Also evict automatic (rule/adopt) follows that are not pinned.
        #[arg(long)]
        to_quota: bool,
    },
    /// Stop hosting a project and delete its data (e.g. after a takedown request).
    Block { address: String },
    /// Undo `block`.
    Unblock { address: String },
    /// Write a self-contained mirror (static website + index.sqlite + data) to DIR. Copy it anywhere.
    Export {
        dir: PathBuf,
        addresses: Vec<String>,
        #[arg(long, default_value_t = true, action = clap::ArgAction::Set)]
        site: bool,
        /// Also list projects only known from imported indexes (not just the ones on this machine).
        #[arg(long)]
        all: bool,
        /// Archive: embed the latest default-branch data of each project up to this size (e.g. 50MiB).
        #[arg(long)]
        archive: Option<String>,
    },
    /// Follow, update and mirror other people's indexes.
    Index {
        #[command(subcommand)]
        op: IndexOp,
    },
    /// Run an indexer: collect projects (announces, other indexes, your seeds, a DHT crawl), verify
    /// them, and publish a signed dump (website + index.sqlite) as a torrent under the indexer's key.
    Indexer {
        /// One pass, then exit (no server).
        #[arg(long)]
        once: bool,
    },
    /// Sign that FILES of release TAG are what you built (reproducible builds; see scripts/build-release.sh).
    /// Publish the .attest files it writes with `gitseed release TAG <files>`.
    Attest {
        tag: String,
        files: Vec<PathBuf>,
        #[arg(long)]
        address: Option<String>,
        #[arg(long, default_value = "default")]
        key: String,
    },
    /// Update this gitseed binary from its signed, threshold-attested release. Shows who vouches; asks first.
    SelfUpdate {
        /// The gitseed project's address (remembered in config.toml as `self_update`).
        #[arg(long)]
        from: Option<String>,
        #[arg(long)]
        yes: bool,
    },
    /// Issues on the project's `gitseed/issues` branch and on every known fork's.
    Issue {
        #[command(subcommand)]
        op: IssueOp,
    },
    /// Patches as contributions: record commits on your branch (publish your fork), list and apply others'.
    Patch {
        #[command(subcommand)]
        op: PatchOp,
    },
    /// Other publishers of this project's history (forks), ranked by key continuity.
    Forks { address: Option<String> },
    /// Fetch a branch of another publisher (a fork) into refs/remotes/<key>/<branch> for review.
    PullFrom { address: String, branch: String },
    /// Copy a GitHub repository's issues and pull requests (with comments) onto the `gitseed/issues` branch.
    ImportGithub { repo: String },
    /// Tell indexers about a project (default: this repository's), e.g. --to https://index.example.org
    Announce {
        address: Option<String>,
        #[arg(long)]
        to: Vec<String>,
    },
    /// Learn every project a mirror lists (DIR, USB stick, or URL). Nothing becomes trusted.
    Import { source: String },
    /// Local web UI + HTTP mirror without seeding.
    Serve {
        #[arg(long, default_value = "127.0.0.1:7878")]
        listen: String,
    },
}

#[derive(Subcommand)]
pub(crate) enum IssueOp {
    New {
        title: String,
        #[arg(short = 'm', long, default_value = "")]
        message: String,
    },
    /// Open issues (--all: closed too) of this project and its forks.
    List {
        address: Option<String>,
        #[arg(long)]
        all: bool,
    },
    Show { id: String, address: Option<String> },
    Comment {
        id: String,
        #[arg(short = 'm', long)]
        message: String,
    },
    Close {
        id: String,
        #[arg(short = 'm', long, default_value = "")]
        message: String,
    },
    Reopen {
        id: String,
        #[arg(short = 'm', long, default_value = "")]
        message: String,
    },
}

#[derive(Subcommand)]
pub(crate) enum PatchOp {
    /// Record RANGE (e.g. main..my-fix) as a patch on your `gitseed/issues` branch.
    Send {
        range: String,
        #[arg(long)]
        title: Option<String>,
        #[arg(short = 'm', long, default_value = "")]
        message: String,
    },
    List {
        address: Option<String>,
        #[arg(long)]
        all: bool,
    },
    /// Apply a patch to the current branch with `git am`.
    Apply { id: String, address: Option<String> },
}

#[derive(Subcommand)]
pub(crate) enum IndexOp {
    /// Keep a local copy of an index (KEY, or a URL/folder that serves one): offline search, and an
    /// offline source for every signed document it carries.
    Follow {
        key: String,
        /// URL or folder serving the dump (optional when the DHT record and swarm are reachable).
        #[arg(long = "from")]
        from: Vec<String>,
        /// Also seed every project whose latest data the dump carries.
        #[arg(long)]
        archive: bool,
    },
    Unfollow { key: String },
    List,
    /// Update every followed index now.
    Update,
    /// Search the followed indexes' databases.
    Search { query: Vec<String> },
    /// Follow an index and serve it as a public mirror (static site + torrent), kept current.
    Mirror {
        key: String,
        #[arg(long = "from")]
        from: Vec<String>,
        #[arg(long, default_value = "0.0.0.0:7881")]
        listen: String,
        #[arg(long)]
        archive: bool,
    },
}

#[derive(Subcommand)]
pub(crate) enum MaintOp {
    Add {
        key: String,
        #[arg(long, default_value = "")]
        label: String,
        /// Only allow this key to change matching refs, e.g. 'refs/tags/v*' for CI.
        #[arg(long)]
        scope: Option<String>,
        #[arg(long)]
        expires_days: Option<i64>,
    },
    Remove { key: String },
}

#[derive(Subcommand)]
pub(crate) enum SeedOp {
    /// Seed a project (optionally only some branches/tags).
    Add {
        address: String,
        /// Branch patterns, e.g. --refs main --refs 'release/*'. Default: all.
        #[arg(long)]
        refs: Vec<String>,
        /// all | none | latest:N | glob (e.g. 'v2.*')
        #[arg(long)]
        tags: Option<String>,
        #[arg(long)]
        no_assets: bool,
    },
    Rm { address: String },
    /// Follow another gitseed host (its public web address): seed every project it lists, and keep
    /// each other's signed records current. Quarantine still applies to publishers you have not approved.
    FollowHost { url: String },
    /// Stop following a host (`gitseed gc` then frees what only it brought in).
    UnfollowHost { url: String },
    /// Allow a quarantined publisher (key prefix or address) to be hosted by rules and adopt.
    Approve { key: String },
    /// Show what is followed and the rules.
    List,
    /// Show what a sync would fetch.
    DryRun,
    /// Fetch everything once (no daemon).
    Once,
    /// Follow the least-seeded known projects within a disk budget.
    Adopt { budget: String },
    /// RSS feed of magnet links for plain BitTorrent clients.
    Rss,
    /// Print a systemd unit for running the seeder unattended.
    Systemd,
    /// Adopt files downloaded by a plain BitTorrent client (named by their sha256) into the store.
    ImportBlobs { dir: PathBuf },
}

pub(crate) fn net() -> Result<Net> {
    Net::new(net::NetConfig::load()?)
}

/// Route a command to the module that handles its group.
pub(crate) async fn run(cli: Cli) -> Result<()> {
    match cli.cmd {
        c @ (Cmd::Keygen { .. } | Cmd::Whoami { .. } | Cmd::Init { .. } | Cmd::Publish { .. } | Cmd::Release { .. } | Cmd::Retract { .. } | Cmd::Maintainer { .. } | Cmd::Rotate { .. } | Cmd::Attest { .. } | Cmd::SelfUpdate { .. } | Cmd::Announce { .. }) => publish::run_publish(c).await,
        c @ (Cmd::Clone { .. } | Cmd::Pull { .. } | Cmd::Verify { .. } | Cmd::VerifyFile { .. } | Cmd::Search { .. } | Cmd::Forks { .. } | Cmd::PullFrom { .. }) => get::run_get(c).await,
        c @ (Cmd::Seed { .. } | Cmd::Health { .. } | Cmd::Gc { .. } | Cmd::Block { .. } | Cmd::Unblock { .. } | Cmd::Export { .. } | Cmd::Import { .. } | Cmd::Index { .. } | Cmd::Indexer { .. } | Cmd::Serve { .. }) => host::run_host(c).await,
        c @ (Cmd::Issue { .. } | Cmd::Patch { .. } | Cmd::ImportGithub { .. }) => issues::run_collab(c).await,
    }
}

/// Entry point: the git remote helper when invoked as `git-remote-gitseed`, else the CLI.
pub fn main() -> Result<()> {
    // behave like a normal CLI when piped into `head` etc. (no broken-pipe panics)
    #[cfg(unix)]
    // SAFETY: setting a signal disposition before any threads exist.
    unsafe {
        libc::signal(libc::SIGPIPE, libc::SIG_DFL);
    }
    let argv0 = std::env::args().next().unwrap_or_default();
    let helper = Path::new(&argv0).file_name().is_some_and(|n| n.to_string_lossy().starts_with("git-remote-gitseed"));
    let git_dir = std::env::var_os("GIT_DIR");
    if helper {
        // git sets these for helpers; they would redirect every git call we make to the user's repo
        for v in ["GIT_DIR", "GIT_WORK_TREE", "GIT_INDEX_FILE", "GIT_OBJECT_DIRECTORY", "GIT_ALTERNATE_OBJECT_DIRECTORIES", "GIT_PREFIX"] {
            // SAFETY: single-threaded here; no runtime or threads exist yet.
            unsafe { std::env::remove_var(v) };
        }
    }
    let rt = tokio::runtime::Builder::new_multi_thread().enable_all().build()?;
    if helper {
        return rt.block_on(remote_helper(git_dir.map(PathBuf::from)));
    }
    let cli = Cli::parse();
    let r = rt.block_on(run(cli));
    if let Err(e) = &r {
        eprintln!("error: {e:#}");
        std::process::exit(1);
    }
    Ok(())
}
