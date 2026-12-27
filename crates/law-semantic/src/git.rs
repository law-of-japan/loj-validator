//! Minimal read-only access to a `git bundle` through the `git` command.
//! Blobs are read raw (no line-ending conversion), so byte positions hold.
//! A bundle is untrusted input: tree entry names are checked before anything is
//! written, and only regular files are exported.
use crate::checks::RepositoryKind;
use std::collections::BTreeSet;
use std::path::{Component, Path, PathBuf};
use std::process::Command;

/// Why a git operation gave no result. Every variant is a failure of the
/// environment or of the caller, never a statement about the data in the
/// bundle: a check that meets one is incomplete, not failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GitError {
    /// The caller requested cancellation.
    Cancelled,
    /// The bundle file cannot be read, or is over the size limit.
    Bundle(String),
    /// The file system failed (a temporary directory, an exported file).
    Io(String),
    /// `git` could not be started.
    Unavailable(String),
    /// `git` ran longer than the limit and was killed.
    Timeout(std::time::Duration),
    /// `git` printed more than the output limit.
    OutputLimit,
    /// `git` ran to the end and reported a failure. The text is the exit
    /// status and the first line of stderr, bounded and without control
    /// characters.
    Failed(String),
    /// A revision argument that is neither a commit hash nor a branch.
    Revision(String),
    /// `git` printed something that cannot be read.
    Unexpected(&'static str),
    /// A blob listed in the tree could not be read.
    Blob { path: String, source: Box<GitError> },
}

/// A commit and its parents, as `git rev-list --parents` lists them.
pub type CommitParents = (String, Vec<String>);

impl std::fmt::Display for GitError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            GitError::Cancelled => f.write_str("git operation cancelled"),
            GitError::Bundle(e) | GitError::Io(e) | GitError::Failed(e) => f.write_str(e),
            GitError::Unavailable(e) => write!(f, "git is not available: {e}"),
            GitError::Timeout(limit) => {
                write!(f, "git did not finish within {} s", limit.as_secs())
            }
            GitError::OutputLimit => write!(f, "git output is larger than {MAX_OUTPUT} bytes"),
            GitError::Revision(rev) => write!(f, "not a commit hash or branch: {rev:?}"),
            GitError::Unexpected(what) => f.write_str(what),
            GitError::Blob { path, source } => write!(f, "cannot read {path}: {source}"),
        }
    }
}

impl std::error::Error for GitError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            GitError::Blob { source, .. } => Some(source.as_ref()),
            _ => None,
        }
    }
}

/// A bare repository fetched from a bundle into a temporary directory.
pub struct Bundle {
    dir: PathBuf,
    exports: std::cell::RefCell<Vec<PathBuf>>,
}

/// Create a fresh, empty temporary directory, readable only by the owner on Unix.
/// Creation fails if the name is already taken, so a directory planted in the shared
/// temp location is never reused.
fn temp(prefix: &str) -> Result<PathBuf, GitError> {
    use std::sync::atomic::{AtomicU64, Ordering};
    static N: AtomicU64 = AtomicU64::new(0);
    let base = std::env::temp_dir();
    for _ in 0..16 {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let dir = base.join(format!(
            "{prefix}-{}-{nanos}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed)
        ));
        #[cfg(unix)]
        let created = {
            use std::os::unix::fs::DirBuilderExt;
            std::fs::DirBuilder::new().mode(0o700).create(&dir)
        };
        #[cfg(not(unix))]
        let created = std::fs::DirBuilder::new().create(&dir);
        match created {
            Ok(()) => return Ok(dir),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => {
                return Err(GitError::Io(format!(
                    "cannot create a temporary directory: {e}"
                )))
            }
        }
    }
    Err(GitError::Io(
        "cannot create a fresh temporary directory".into(),
    ))
}

/// Reject a tree entry name that could escape the export directory or that is not
/// portable: empty, absolute, `.`/`..`/empty components, a `.git` component (any case),
/// a `:` or `\`, and the Windows/macOS aliases of `.git` (a component ending in `.` or
/// a space, or the short name `GIT~1`), and control characters such as a newline.
fn safe_name(name: &str) -> Result<(), String> {
    let bad = || Err(format!("unsafe path in the bundle tree: {name:?}"));
    if name.is_empty()
        || name.contains(['\\', ':'])
        || name.starts_with('/')
        || name.chars().any(char::is_control)
    {
        return bad();
    }
    if name.split('/').any(|c| {
        c.is_empty()
            || c == "."
            || c == ".."
            || c.ends_with(['.', ' '])
            || c.eq_ignore_ascii_case(".git")
            || c.eq_ignore_ascii_case("git~1")
            || windows_reserved(c)
    }) {
        return bad();
    }
    if !Path::new(name)
        .components()
        .all(|c| matches!(c, Component::Normal(_)))
    {
        return bad();
    }
    Ok(())
}

/// A Windows device name (`CON`, `NUL`, `COM1`, …), with or without an extension.
fn windows_reserved(component: &str) -> bool {
    let stem = component
        .split('.')
        .next()
        .unwrap_or("")
        .to_ascii_uppercase();
    matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || (stem.len() == 4
            && (stem.starts_with("COM") || stem.starts_with("LPT"))
            && stem.as_bytes()[3].is_ascii_digit()
            && stem.as_bytes()[3] != b'0')
}

const MAX_FILE: u64 = 16 * 1024 * 1024;
/// The largest input bundle.
const MAX_BUNDLE: u64 = 1024 * 1024 * 1024;
/// The largest object store a fetch may write, including packed history. It
/// is checked before the fetch starts (`fetch_bound`) and again after it ends.
const MAX_OBJECT_STORE: u64 = 1024 * 1024 * 1024;
const MAX_TOTAL: u64 = 128 * 1024 * 1024;
const MAX_ENTRIES: usize = 100_000;

/// The most output kept from one git command. Batch exports need MAX_TOTAL plus
/// at most MAX_ENTRIES headers (under 100 bytes each), below this cap.
const MAX_OUTPUT: u64 = 2 * MAX_TOTAL;
const _: () = assert!(MAX_TOTAL + MAX_ENTRIES as u64 * 100 <= MAX_OUTPUT);

/// The longest one git command may run before it is killed.
const GIT_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(120);

type Output = (std::process::ExitStatus, Vec<u8>, Vec<u8>);

/// Run `cmd` with closed stdin (use `run_with_input` to supply bytes), reading
/// its output on separate threads so a full pipe never blocks it. On timeout,
/// kill the process group on Unix, or the direct child on other platforms.
/// Successful hook-free git commands are expected to leave no detached children.
fn run_with_timeout(cmd: Command, limit: std::time::Duration) -> Result<Output, GitError> {
    run_with_input(cmd, limit, Vec::new())
}

fn run_with_input(
    mut cmd: Command,
    limit: std::time::Duration,
    input: Vec<u8>,
) -> Result<Output, GitError> {
    use std::io::Read;
    use std::process::Stdio;
    if crate::cancellation::is_cancelled() {
        return Err(GitError::Cancelled);
    }
    let start = std::time::Instant::now();
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }
    let mut child = cmd
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| GitError::Unavailable(e.to_string()))?;
    let mut stdin = child.stdin.take().expect("piped stdin");
    let writer = std::thread::spawn(move || {
        use std::io::Write;
        stdin.write_all(&input)
    });
    let reader = |pipe: Option<Box<dyn Read + Send>>| {
        std::thread::spawn(move || {
            // Keep at most MAX_OUTPUT bytes; drain the rest so git never blocks on
            // a full pipe, and report the overflow.
            let mut buf = Vec::new();
            let mut overflow = false;
            if let Some(mut p) = pipe {
                let _ = (&mut p).take(MAX_OUTPUT + 1).read_to_end(&mut buf);
                if buf.len() as u64 > MAX_OUTPUT {
                    buf.truncate(usize::try_from(MAX_OUTPUT).unwrap_or(usize::MAX));
                    overflow = true;
                    let _ = std::io::copy(&mut p, &mut std::io::sink());
                }
            }
            (buf, overflow)
        })
    };
    let out = reader(child.stdout.take().map(|p| Box::new(p) as _));
    let err = reader(child.stderr.take().map(|p| Box::new(p) as _));
    let mut pause = std::time::Duration::from_millis(1);
    let status = loop {
        if crate::cancellation::is_cancelled() {
            terminate(&mut child)?;
            return Err(GitError::Cancelled);
        }
        if start.elapsed() >= limit {
            terminate(&mut child)?;
            return Err(GitError::Timeout(limit));
        }
        // Keep the group leader unreaped while descendants can hold pipes.
        // Otherwise its PID could be reused before a later group kill.
        if out.is_finished() && err.is_finished() && writer.is_finished() {
            match child.try_wait() {
                Ok(Some(status)) => break status,
                Ok(None) => {}
                Err(error) => {
                    terminate(&mut child)?;
                    return Err(GitError::Io(error.to_string()));
                }
            }
        }
        std::thread::sleep(pause.min(limit.saturating_sub(start.elapsed())));
        pause = (pause * 2).min(std::time::Duration::from_millis(50));
    };
    let (stdout, overflow) = out.join().unwrap_or_default();
    let (stderr, _) = err.join().unwrap_or_default();
    let written = writer
        .join()
        .map_err(|_| GitError::Io("git input thread panicked".into()))?;
    // A failed git may close stdin early; preserve its failure rather than EPIPE.
    if status.success() {
        written.map_err(|e| GitError::Io(e.to_string()))?;
    }
    if overflow {
        return Err(GitError::OutputLimit);
    }
    Ok((status, stdout, stderr))
}

/// Kill descendants before reaping the direct child. ESRCH means the group has
/// already exited; other signal failures must remain environment failures.
fn terminate(child: &mut std::process::Child) -> Result<(), GitError> {
    #[cfg(unix)]
    let group_result = {
        use nix::{
            errno::Errno,
            sys::signal::{killpg, Signal},
            unistd::Pid,
        };
        let pid = i32::try_from(child.id()).map_err(|e| GitError::Io(e.to_string()))?;
        match killpg(Pid::from_raw(pid), Signal::SIGKILL) {
            Ok(()) | Err(Errno::ESRCH) => Ok(()),
            Err(e) => Err(GitError::Io(format!("cannot kill git process group: {e}"))),
        }
    };
    let _ = child.kill();
    child.wait().map_err(|e| GitError::Io(e.to_string()))?;
    #[cfg(unix)]
    group_result?;
    Ok(())
}

/// Check the bytes stored after a fetch. `fetch_bound` has already bounded what
/// the fetch could write; this checks the result independently of git's import.
fn check_object_store(root: &Path, limit: u64) -> Result<(), GitError> {
    let start = std::time::Instant::now();
    let io = |e: std::io::Error| {
        GitError::Io(format!("cannot read object store {}: {e}", root.display()))
    };
    if !std::fs::symlink_metadata(root).map_err(io)?.is_dir() {
        return Err(GitError::Io("object store is not a directory".into()));
    }
    // Keep iterators for directory depth, not a path for every stored object.
    let mut pending = vec![(root.to_owned(), std::fs::read_dir(root).map_err(io)?)];
    let mut total = 0u64;
    while let Some((directory_path, directory)) = pending.last_mut() {
        if start.elapsed() >= GIT_TIMEOUT {
            return Err(GitError::Timeout(GIT_TIMEOUT));
        }
        let Some(entry) = directory.next() else {
            pending.pop();
            continue;
        };
        let path = entry
            .map_err(|e| {
                GitError::Io(format!(
                    "cannot read object store directory {}: {e}",
                    directory_path.display()
                ))
            })?
            .path();
        let metadata = std::fs::symlink_metadata(&path).map_err(|e| {
            GitError::Io(format!(
                "cannot inspect object store entry {}: {e}",
                path.display()
            ))
        })?;
        if metadata.is_file() {
            total = total
                .checked_add(metadata.len())
                .ok_or(GitError::OutputLimit)?;
            if total > limit {
                return Err(GitError::Bundle(format!(
                    "imported object store is larger than {limit} bytes"
                )));
            }
        } else if metadata.is_dir() {
            let directory = std::fs::read_dir(&path).map_err(|e| {
                GitError::Io(format!(
                    "cannot list object store directory {}: {e}",
                    path.display()
                ))
            })?;
            pending.push((path, directory));
        } else {
            return Err(GitError::Io(
                "object store contains a non-regular entry".into(),
            ));
        }
    }
    Ok(())
}

/// Pack index bytes per object at most: the object name (up to SHA-256), the
/// CRC32, the 32-bit and 64-bit offsets, and the reverse-index entry.
const INDEX_PER_OBJECT: u64 = 32 + 4 + 4 + 8 + 4;
/// Pack index bytes independent of the object count (headers, the fan-out
/// table, trailers), with slack.
const INDEX_FIXED: u64 = 8 * 1024;
/// The longest bundle header line read: an object name and a ref name.
const MAX_HEADER_LINE: u64 = 64 * 1024;

/// The most bytes fetching `bundle` (of `size` bytes) can add to an empty object
/// store, read from the bundle header and the pack header before git runs.
///
/// git imports a bundle with `index-pack --fix-thin --stdin`, whatever the
/// object count: it copies the pack as it is (an empty repository has no bases
/// to complete a thin pack with), and writes an index and a reverse index sized
/// by the object count. Objects are inflated and deltas resolved only in memory
/// to name them, so a highly compressible pack never expands on disk; the bound
/// is the pack's bytes plus the index for the declared object count. A pack
/// whose declared count differs from its content is refused by index-pack.
fn fetch_bound(bundle: &Path, size: u64) -> Result<u64, GitError> {
    use std::io::{BufRead, Read};
    let unreadable = |e: std::io::Error| GitError::Bundle(format!("bundle unreadable: {e}"));
    let invalid = |why: &str| GitError::Bundle(format!("not a git bundle: {why}"));
    let mut reader = std::io::BufReader::new(std::fs::File::open(bundle).map_err(unreadable)?);
    let mut header = 0u64;
    let mut line = Vec::new();
    let mut first = true;
    loop {
        line.clear();
        let n = (&mut reader)
            .take(MAX_HEADER_LINE + 1)
            .read_until(b'\n', &mut line)
            .map_err(unreadable)?;
        if line.last() != Some(&b'\n') {
            return Err(invalid(if n as u64 > MAX_HEADER_LINE {
                "header line too long"
            } else {
                "header ends early"
            }));
        }
        header += n as u64;
        if first {
            if line != b"# v2 git bundle\n" && line != b"# v3 git bundle\n" {
                return Err(invalid("unknown signature"));
            }
            first = false;
        } else if line == b"\n" {
            break;
        }
    }
    let mut pack = [0u8; 12];
    reader
        .read_exact(&mut pack)
        .map_err(|_| invalid("no pack header"))?;
    let version = u32::from_be_bytes([pack[4], pack[5], pack[6], pack[7]]);
    if &pack[..4] != b"PACK" || !matches!(version, 2 | 3) {
        return Err(invalid("no pack header"));
    }
    let objects = u64::from(u32::from_be_bytes([pack[8], pack[9], pack[10], pack[11]]));
    Ok(size
        .saturating_sub(header)
        .saturating_add(objects.saturating_mul(INDEX_PER_OBJECT))
        .saturating_add(INDEX_FIXED))
}

/// Why a git command that ran to the end failed.
///
/// Only the first line of stderr, cut to `MAX_REASON` characters and with control
/// characters (terminal escapes, `\r`) and invisible format characters (bidi
/// overrides, zero-width marks) replaced by `?`, goes into the report: stderr can
/// be long, and a bundle chooses part of it.
fn failure(status: &std::process::ExitStatus, stderr: &[u8]) -> String {
    const MAX_REASON: usize = 300;
    let text = String::from_utf8_lossy(stderr);
    let first = text.trim().lines().next().unwrap_or("");
    let mut reason: String = first
        .chars()
        .take(MAX_REASON)
        .map(|c| {
            if c.is_control() || invisible(c) {
                '?'
            } else {
                c
            }
        })
        .collect();
    if first.chars().nth(MAX_REASON).is_some() {
        reason.push('…');
    }
    if reason.is_empty() {
        format!("git failed ({status})")
    } else {
        format!("git failed ({status}): {reason}")
    }
}

/// A format character that changes how text around it is shown without being
/// seen itself: the soft hyphen, the Arabic letter mark, the Mongolian vowel
/// separator, zero-width marks, bidi embeddings, overrides and isolates, and the
/// byte order mark. The list is deliberately short, not every `Cf` character:
/// it covers what can hide or reorder text, without a Unicode-category crate.
fn invisible(c: char) -> bool {
    matches!(
        c,
        '\u{00AD}'
            | '\u{061C}'
            | '\u{180E}'
            | '\u{200B}'..='\u{200F}'
            | '\u{202A}'..='\u{202E}'
            | '\u{2060}'..='\u{2069}'
            | '\u{FEFF}'
    )
}

#[cfg(windows)]
const NULL_DEVICE: &str = "NUL";
#[cfg(not(windows))]
const NULL_DEVICE: &str = "/dev/null";

/// A revision argument from the caller (CLI, reference string, registry). Only a
/// commit hash (4 to 64 lowercase hex digits) or `refs/heads/<branch>` is accepted,
/// so no value can act as an option, a range or a rev expression (`^`, `~`, `:`,
/// `@{`, …).
fn revision(rev: &str) -> Result<(), GitError> {
    let hash = (4..=64).contains(&rev.len())
        && rev.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
    let branch = rev.strip_prefix("refs/heads/").is_some_and(|name| {
        !name.is_empty()
            && !name.starts_with(['-', '/', '.'])
            && !name.ends_with(['/', '.'])
            && !name.contains("..")
            && !name.contains("//")
            && !name.ends_with(".lock")
            && name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'/'))
    });
    if hash || branch {
        Ok(())
    } else {
        Err(GitError::Revision(rev.to_owned()))
    }
}

/// Strip a verbatim `\\?\` prefix, which git would read as a host name.
#[cfg(windows)]
fn git_path(path: PathBuf) -> PathBuf {
    let text = path.to_string_lossy().into_owned();
    match text.strip_prefix(r"\\?\") {
        Some(rest) => PathBuf::from(rest),
        None => path,
    }
}
#[cfg(not(windows))]
fn git_path(path: PathBuf) -> PathBuf {
    path
}

impl Bundle {
    /// Fetch every branch of the bundle. `Err` means the input is not available.
    pub fn open(bundle: &Path) -> Result<Bundle, GitError> {
        Self::open_with_store_limit(bundle, MAX_OBJECT_STORE)
    }

    fn open_with_store_limit(bundle: &Path, store_limit: u64) -> Result<Bundle, GitError> {
        let bundle = git_path(
            bundle
                .canonicalize()
                .map_err(|e| GitError::Bundle(format!("bundle unreadable: {e}")))?,
        );
        let size = std::fs::metadata(&bundle)
            .map_err(|e| GitError::Bundle(format!("bundle unreadable: {e}")))?
            .len();
        if size > MAX_BUNDLE {
            return Err(GitError::Bundle(format!(
                "bundle is larger than {MAX_BUNDLE} bytes"
            )));
        }
        // Refuse before git writes anything, so a fetch never fills the disk.
        let bound = fetch_bound(&bundle, size)?;
        if bound > store_limit {
            return Err(GitError::Bundle(format!(
                "bundle may import up to {bound} bytes, more than {store_limit}"
            )));
        }
        let b = Bundle {
            dir: temp("loj-bundle")?,
            exports: Default::default(),
        };
        b.git(&["init", "--quiet", "--bare", "."])?;
        b.git(&[
            "-c",
            "transfer.fsckObjects=true",
            "-c",
            "fetch.fsckObjects=true",
            "fetch",
            "--quiet",
            &bundle.to_string_lossy(),
            "+refs/heads/*:refs/heads/*",
        ])?;
        check_object_store(&b.dir.join("objects"), store_limit)?;
        Ok(b)
    }
    /// Run a git command that must succeed: its stdout, or `Err` when git failed.
    fn git(&self, args: &[&str]) -> Result<Vec<u8>, GitError> {
        let (status, stdout, stderr) = self.run(args)?;
        if !status.success() {
            return Err(GitError::Failed(failure(&status, &stderr)));
        }
        Ok(stdout)
    }

    /// Run a git command whose exit status 1 means "no" (the object is absent, the
    /// commit is not an ancestor): `Ok(Some(stdout))` on 0, `Ok(None)` on 1, and
    /// `Err` when git failed (timeout, output limit, any other status). Use it only
    /// for such commands (`rev-parse --verify --quiet`, `merge-base --is-ancestor`):
    /// for most git commands, 1 is a failure.
    fn probe(&self, args: &[&str]) -> Result<Option<Vec<u8>>, GitError> {
        let (status, stdout, stderr) = self.run(args)?;
        match status.code() {
            Some(0) => Ok(Some(stdout)),
            Some(1) => Ok(None),
            // Any other status, or none (git was killed by a signal).
            _ => Err(GitError::Failed(failure(&status, &stderr))),
        }
    }

    /// Run git in the bundle's repository, isolated from the caller's git
    /// environment (`GIT_DIR`, `GIT_CONFIG_*`, …) and from the user and system
    /// configuration, so the result depends only on the bundle. `Err` means git
    /// did not run to the end (not started, timed out, output over the limit).
    fn run(&self, args: &[&str]) -> Result<Output, GitError> {
        run_with_timeout(self.command(args), GIT_TIMEOUT)
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut cmd = Command::new("git");
        for (key, _) in std::env::vars_os() {
            if key.to_string_lossy().starts_with("GIT_") {
                cmd.env_remove(key);
            }
        }
        cmd.arg("-C")
            .arg(&self.dir)
            .args(["-c", "core.autocrlf=false", "-c", "core.safecrlf=false"])
            // Fetch must not leave automatic maintenance rewriting the store
            // while the post-fetch budget check walks it (or after Drop).
            .args(["-c", "maintenance.auto=false", "-c", "gc.auto=0"])
            .args(["-c", &format!("core.hooksPath={NULL_DEVICE}")])
            .args(args)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", NULL_DEVICE)
            .env("GIT_TERMINAL_PROMPT", "0");
        cmd
    }
    /// The full hash of a commit. `Ok(None)` means the revision is not a commit
    /// hash or branch, or no such commit is in the bundle; `Err` means git failed.
    pub fn commit(&self, rev: &str) -> Result<Option<String>, GitError> {
        if revision(rev).is_err() {
            return Ok(None);
        }
        let out = self.probe(&[
            "rev-parse",
            "--verify",
            "--quiet",
            &format!("{rev}^{{commit}}"),
        ])?;
        out.map(|b| {
            String::from_utf8(b)
                .map(|s| s.trim().to_owned())
                .map_err(|_| GitError::Unexpected("git printed a non-UTF-8 commit hash"))
        })
        .transpose()
    }
    pub fn branch(&self, name: &str) -> Result<Option<String>, GitError> {
        self.commit(&format!("refs/heads/{name}"))
    }
    /// Whether `a` is an ancestor of `b`. Both must be resolved commits (callers
    /// pass the hashes `commit` returned): an invalid revision is an `Err`, never
    /// "not an ancestor", and so is a git failure or a commit missing from the
    /// bundle.
    pub fn is_ancestor(&self, a: &str, b: &str) -> Result<bool, GitError> {
        revision(a)?;
        revision(b)?;
        Ok(self
            .probe(&["merge-base", "--is-ancestor", a, b])?
            .is_some())
    }
    /// Commits reachable from `head` and from none of `exclude`, parents before
    /// children, each with its parents: with `exclude` empty, every commit
    /// reachable from `head`, from the commits without a parent on. All must be
    /// resolved commits (callers pass the hashes `commit` returned); an invalid
    /// revision is an `Err`, like a git failure.
    /// `Ok(None)` when there are more than `limit` commits: git lists at most
    /// `limit + 1`, so the whole list is never printed or kept, and the partial
    /// list (which `--max-count` takes before `--reverse`) is not returned.
    pub fn range(
        &self,
        exclude: &[&str],
        head: &str,
        limit: usize,
    ) -> Result<Option<Vec<CommitParents>>, GitError> {
        for commit in exclude {
            revision(commit)?;
        }
        revision(head)?;
        let excluded: Vec<String> = exclude.iter().map(|c| format!("^{c}")).collect();
        // `--topo-order` lists every parent before its children whatever the
        // commit dates, so a snapshot dropped after its last child is never
        // needed again.
        // `--max-count` limits the list before `--reverse` reorders it. It
        // bounds the output only: `--topo-order` still walks the whole range
        // first, within the command timeout.
        let max = format!("--max-count={}", limit.saturating_add(1));
        let mut args = vec![
            "rev-list",
            "--topo-order",
            "--reverse",
            "--parents",
            &max,
            head,
        ];
        args.extend(excluded.iter().map(String::as_str));
        let list = self.git(&args)?;
        let list = String::from_utf8(list)
            .map_err(|_| GitError::Unexpected("git printed a non-UTF-8 commit list"))?;
        let commits: Vec<_> = list
            .lines()
            .filter(|l| !l.is_empty())
            .map(|l| {
                let mut w = l.split(' ');
                let c = w.next().unwrap_or("").to_owned();
                (c, w.map(str::to_owned).collect())
            })
            .collect();
        Ok((commits.len() <= limit).then_some(commits))
    }
    /// The raw commit message (UTF-8, CHG-03). The header ends at the first empty
    /// line; continuation lines of multi-line headers (e.g. `gpgsig`) start with a space.
    /// `commit` must exist. `Ok(None)` means the commit object is not UTF-8; `Err`
    /// means git failed.
    pub fn message(&self, commit: &str) -> Result<Option<String>, GitError> {
        revision(commit)?;
        let raw = self.git(&["cat-file", "commit", commit])?;
        let Ok(raw) = String::from_utf8(raw) else {
            return Ok(None);
        };
        // A commit object with no blank line after the header has no message;
        // like an empty message, it declares no trailer (CHG-03).
        Ok(Some(
            raw.split_once("\n\n")
                .map(|(_, m)| m.to_owned())
                .unwrap_or_default(),
        ))
    }
    /// [`Bundle::export_tree`] without the file modes.
    #[cfg(test)]
    pub fn export(&self, commit: &str) -> Result<PathBuf, ExportError> {
        self.export_tree(commit).map(|(dir, _)| dir)
    }

    /// Write the tree of `commit` to a fresh directory, byte for byte. Every entry
    /// name is checked before anything is written; symbolic links, submodules and
    /// non-UTF-8 names are refused with an `Err`, never followed or written.
    /// Returns the directory and the paths whose Git file mode is executable
    /// (`100755`): the written files do not carry the mode on every file system,
    /// so it is taken from the tree listing (CHG-02 compares it for `auxiliary`).
    #[cfg(test)]
    pub fn export_tree(&self, commit: &str) -> Result<(PathBuf, BTreeSet<String>), ExportError> {
        self.export_with_limit(commit, GIT_TIMEOUT, None, Links::Refuse)
            .map(|t| (t.directory, t.executable))
    }

    /// Write the canonical data files of `layout` (CHG-01) in the tree of
    /// `commit` to a fresh directory, byte for byte. Files outside the
    /// canonical data are left out of the result. They are never read or
    /// written, so the size limits, which bound what is read, do not count
    /// them. `links` says what a symbolic link or a submodule does.
    ///
    /// Every other refusal and limit covers the whole tree and is checked
    /// before anything is written: unsafe or non-UTF-8 names, unsupported
    /// entries, case collisions, the entry count.
    pub(crate) fn export_canonical(
        &self,
        commit: &str,
        layout: RepositoryKind,
        links: Links,
    ) -> Result<ExportedTree, ExportError> {
        self.export_with_limit(commit, GIT_TIMEOUT, Some(layout), links)
    }

    fn export_with_limit(
        &self,
        commit: &str,
        limit: std::time::Duration,
        layout: Option<RepositoryKind>,
        link_policy: Links,
    ) -> Result<ExportedTree, ExportError> {
        use ExportError::{Environment, Io, Tree};
        let environment = |error| match error {
            GitError::Cancelled => ExportError::Cancelled,
            GitError::Timeout(_) => Environment(GitError::Timeout(limit)),
            other => Environment(other),
        };
        let start = std::time::Instant::now();
        let remaining = || {
            limit
                .checked_sub(start.elapsed())
                .filter(|d| !d.is_zero())
                .ok_or(Environment(GitError::Timeout(limit)))
        };
        // Callers pass resolved hashes; an invalid one is a caller bug, which must
        // stop the check like an environment failure rather than be noted as a
        // property of the tree.
        revision(commit).map_err(environment)?;
        let (status, listing, stderr) = run_with_timeout(
            self.command(&["ls-tree", "-r", "-z", "-l", "--full-tree", commit]),
            remaining()?,
        )
        .map_err(environment)?;
        if !status.success() {
            return Err(Environment(GitError::Failed(failure(&status, &stderr))));
        }
        // Every name of the tree, including those left out of `entries`.
        let mut names = Vec::new();
        let mut entries = Vec::new();
        let mut executable = BTreeSet::new();
        let mut links = std::collections::BTreeMap::new();
        let mut total: u64 = 0;
        for entry in listing.split(|b| *b == 0).filter(|n| !n.is_empty()) {
            remaining()?;
            let entry = String::from_utf8(entry.to_vec())
                .map_err(|_| {
                    format!(
                        "non-UTF-8 path in the bundle tree: {:?}",
                        String::from_utf8_lossy(entry)
                    )
                })
                .map_err(Tree)?;
            let (meta, name) = entry
                .split_once('\t')
                .ok_or_else(|| format!("unexpected ls-tree entry: {entry:?}"))
                .map_err(Tree)?;
            let mode = meta.split(' ').next().unwrap_or("");
            safe_name(name).map_err(Tree)?;
            if names.len() >= MAX_ENTRIES {
                return Err(Tree(format!(
                    "bundle tree has more than {MAX_ENTRIES} files"
                )));
            }
            names.push(name.to_owned());
            let selected = layout.is_none_or(|l| l.canonical(name));
            if link_policy == Links::List && matches!(mode, "120000" | "160000") {
                // Listed by mode and object ID only; never read or written.
                let oid = meta
                    .split_whitespace()
                    .nth(2)
                    .ok_or(Environment(GitError::Unexpected("missing object ID")))?;
                if !matches!(oid.len(), 40 | 64) || !oid.bytes().all(|b| b.is_ascii_hexdigit()) {
                    return Err(Environment(GitError::Unexpected("invalid object ID")));
                }
                if selected {
                    links.insert(name.to_owned(), (mode.to_owned(), oid.to_owned()));
                }
                continue;
            }
            if !matches!(mode, "100644" | "100755") {
                return Err(Tree(format!(
                    "unsupported tree entry (mode {mode}) in the bundle: {name:?}"
                )));
            }
            if !selected {
                continue;
            }
            // The same budget as a version package (16 MiB per file, 128 MiB in
            // all), checked from the tree before anything is read or written.
            let size: u64 = meta
                .split_whitespace()
                .last()
                .and_then(|s| s.parse().ok())
                .ok_or_else(|| format!("unexpected ls-tree entry: {entry:?}"))
                .map_err(Tree)?;
            total = total.saturating_add(size);
            if size > MAX_FILE || total > MAX_TOTAL {
                return Err(Tree(format!(
                    "bundle tree exceeds the input budget (16 MiB/file, 128 MiB total) at {name:?}"
                )));
            }
            let oid = meta
                .split_whitespace()
                .nth(2)
                .ok_or(Environment(GitError::Unexpected("missing object ID")))?;
            if !matches!(oid.len(), 40 | 64) || !oid.bytes().all(|b| b.is_ascii_hexdigit()) {
                return Err(Environment(GitError::Unexpected("invalid object ID")));
            }
            if mode == "100755" {
                executable.insert(name.to_owned());
            }
            entries.push((name.to_owned(), oid.to_owned(), size));
        }
        // Names (and directory prefixes) that differ only by case would overwrite
        // each other on a case-insensitive file system.
        // Links and files outside the layout count too, so the tree is refused
        // whether or not they are exported.
        let mut folded = std::collections::BTreeMap::new();
        for name in &names {
            remaining()?;
            let mut prefix = String::new();
            for part in name.split('/') {
                if !prefix.is_empty() {
                    prefix.push('/');
                }
                prefix.push_str(part);
                let seen = folded
                    .entry(prefix.to_lowercase())
                    .or_insert_with(|| prefix.clone());
                if *seen != prefix {
                    return Err(Tree(format!(
                        "paths differing only by case in the bundle: {seen:?} and {prefix:?}"
                    )));
                }
            }
        }
        let input = entries
            .iter()
            .map(|(_, oid, _)| format!("{oid}\n"))
            .collect::<String>();
        let (status, bytes, stderr) = run_with_input(
            self.command(&["cat-file", "--batch"]),
            remaining()?,
            input.into_bytes(),
        )
        .map_err(environment)?;
        if !status.success() {
            return Err(Environment(GitError::Failed(failure(&status, &stderr))));
        }
        remaining()?;
        let blobs = batch_blobs(&bytes, &entries).map_err(environment)?;
        remaining()?;
        let out = temp("loj-tree").map_err(|e| Io(e.to_string()))?;
        // Registered before writing, so a failure part-way still removes the tree.
        self.exports.borrow_mut().push(out.clone());
        for ((name, _, _), blob) in entries.iter().zip(blobs) {
            remaining()?;
            let path = out.join(name);
            if let Some(p) = path.parent() {
                std::fs::create_dir_all(p).map_err(|e| Io(e.to_string()))?;
            }
            std::fs::write(&path, blob).map_err(|e| Io(e.to_string()))?;
        }
        remaining()?;
        Ok(ExportedTree {
            directory: out,
            executable,
            links,
        })
    }
}

/// What a symbolic link (`120000`) or a submodule (`160000`) in a tree does to
/// its export. Neither is ever followed, read or written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Links {
    /// The tree is refused, wherever the entry is.
    Refuse,
    /// The entry is listed in [`ExportedTree::links`] if it is in the canonical
    /// data: the change check judges it by its mode alone (CHG-02).
    List,
}

/// An exported tree.
#[derive(Debug)]
pub(crate) struct ExportedTree {
    pub(crate) directory: PathBuf,
    /// Paths whose Git file mode is `100755`.
    pub(crate) executable: BTreeSet<String>,
    /// Symbolic links and submodules, not written: path -> (mode, object ID).
    pub(crate) links: std::collections::BTreeMap<String, (String, String)>,
}

/// Match every response to the ID and size checked by ls-tree before writing.
fn batch_blobs<'a>(
    mut batch: &'a [u8],
    entries: &[(String, String, u64)],
) -> Result<Vec<&'a [u8]>, GitError> {
    let mut blobs = Vec::with_capacity(entries.len());
    for (name, oid, size) in entries {
        let invalid = |reason| GitError::Blob {
            path: name.clone(),
            source: Box::new(GitError::Unexpected(reason)),
        };
        let end = batch
            .iter()
            .position(|b| *b == b'\n')
            .ok_or_else(|| invalid("missing batch header"))?;
        if batch[..end] != *format!("{oid} blob {size}").as_bytes() {
            return Err(invalid("unexpected batch header"));
        }
        batch = &batch[end + 1..];
        let size = usize::try_from(*size).map_err(|_| GitError::OutputLimit)?;
        if batch.get(size) != Some(&b'\n') {
            return Err(invalid("truncated batch blob"));
        }
        let (blob, rest) = batch.split_at(size);
        blobs.push(blob);
        batch = &rest[1..];
    }
    if !batch.is_empty() {
        return Err(GitError::Unexpected("trailing batch output"));
    }
    Ok(blobs)
}

/// Why a tree could not be exported.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExportError {
    /// The tree itself is refused (an unsafe or non-UTF-8 name, an unsupported
    /// entry, the input budget, a case collision): a property of that commit.
    Tree(String),
    /// Git failed: a property of the environment, which other commits would
    /// hit too. Never [`GitError::Cancelled`], which is [`ExportError::Cancelled`].
    Environment(GitError),
    /// The exported tree could not be written or read back (a temporary
    /// directory, an exported file): also a property of the environment.
    Io(String),
    /// The caller requested cancellation, inside git or at a checkpoint over
    /// the exported files. The report is made incomplete by
    /// `cancellation::finish`; this is neither a finding nor a git failure.
    Cancelled,
}

impl std::fmt::Display for ExportError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ExportError::Tree(e) | ExportError::Io(e) => f.write_str(e),
            ExportError::Environment(e) => e.fmt(f),
            ExportError::Cancelled => f.write_str("export cancelled"),
        }
    }
}

impl std::error::Error for ExportError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            ExportError::Tree(_) | ExportError::Io(_) | ExportError::Cancelled => None,
            ExportError::Environment(e) => Some(e),
        }
    }
}

#[cfg(test)]
impl Bundle {
    /// Break the repository so that every later git command fails with status
    /// 128 ("bad config line"). Unlike removing `HEAD`, this does not depend on
    /// git's repository discovery or on where the temp directory lies.
    pub(crate) fn break_for_test(&self) {
        std::fs::write(
            self.dir.join("config"),
            "[[[bad
",
        )
        .unwrap();
    }
}

impl Drop for Bundle {
    fn drop(&mut self) {
        for d in self.exports.borrow().iter() {
            let _ = std::fs::remove_dir_all(d);
        }
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    #[test]
    fn safe_names() {
        for ok in [
            "history.yaml",
            "versions/98mj5vgx/law.yaml",
            "a.b/c..d",
            ".gitattributes",
            "console.md",
            "com0.md",
            "COM10",
        ] {
            assert!(safe_name(ok).is_ok(), "{ok}");
        }
        for bad in [
            "",
            "/etc/passwd",
            "..",
            "../x",
            "a/../../x",
            "./x",
            "a//b",
            "a/",
            ".git/config",
            "a/.GIT/hooks/x",
            ".git./config",
            ".git /config",
            "GIT~1/config",
            "a/law.yaml.",
            "C:/x",
            "a:b",
            r"a\b",
            r"..\x",
            "a\nb",
            "a\tb",
            "a\u{7f}b",
            "CON",
            "a/nul.txt",
            "com1.md",
            "LPT9",
        ] {
            assert!(safe_name(bad).is_err(), "{bad}");
        }
    }

    /// A scratch repository with git commands, for building hostile bundles.
    pub(crate) struct Scratch(PathBuf);
    impl Scratch {
        pub(crate) fn new() -> Scratch {
            let s = Scratch(temp("loj-test").unwrap());
            s.run(&["init", "--quiet", "-b", "main"], None);
            s
        }
        pub(crate) fn run(&self, args: &[&str], stdin: Option<&[u8]>) -> String {
            use std::io::Write;
            use std::process::Stdio;
            let mut cmd = Command::new("git");
            for (key, _) in std::env::vars_os() {
                if key.to_string_lossy().starts_with("GIT_") {
                    cmd.env_remove(key);
                }
            }
            let mut child = cmd
                .arg("-C")
                .arg(&self.0)
                .args(args)
                .env("GIT_CONFIG_NOSYSTEM", "1")
                .env("GIT_CONFIG_GLOBAL", NULL_DEVICE)
                .env("GIT_AUTHOR_NAME", "t")
                .env("GIT_AUTHOR_EMAIL", "t@example.invalid")
                .env("GIT_COMMITTER_NAME", "t")
                .env("GIT_COMMITTER_EMAIL", "t@example.invalid")
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .unwrap();
            child
                .stdin
                .take()
                .unwrap()
                .write_all(stdin.unwrap_or(b""))
                .unwrap();
            let out = child.wait_with_output().unwrap();
            assert!(
                out.status.success(),
                "git {args:?}: {}",
                String::from_utf8_lossy(&out.stderr)
            );
            String::from_utf8(out.stdout).unwrap().trim().to_owned()
        }
        /// Commit a tree made of `(mode, type, name)` entries holding `x\n`, and
        /// bundle `main`.
        pub(crate) fn bundle(&self, entries: &[(&str, &str, &str)]) -> PathBuf {
            self.bundle_with(b"x\n", entries)
        }
        fn bundle_with(&self, content: &[u8], entries: &[(&str, &str, &str)]) -> PathBuf {
            let blob = self.run(&["hash-object", "-w", "--stdin"], Some(content));
            let mut spec = String::new();
            for (mode, kind, name) in entries {
                spec.push_str(&format!("{mode} {kind} {blob}\t{name}\n"));
            }
            let tree = self.run(&["mktree"], Some(spec.as_bytes()));
            self.bundle_tree(&tree)
        }
        /// Commit `tree` (a tree hash) on `main`, and bundle `main`.
        pub(crate) fn bundle_tree(&self, tree: &str) -> PathBuf {
            let commit = self.run(&["commit-tree", tree, "-m", "t"], None);
            self.bundle_head(&commit)
        }
        /// Point `main` at `commit`, and bundle `main`.
        /// Bundle `main` at `head` and `other` at `other`.
        pub(crate) fn bundle_two(&self, head: &str, other: &str) -> PathBuf {
            self.run(&["update-ref", "refs/heads/main", head], None);
            self.run(&["update-ref", "refs/heads/other", other], None);
            let path = self.0.join("two.bundle");
            let bundle = path.to_string_lossy();
            self.run(&["bundle", "create", &bundle, "main", "other"], None);
            path
        }
        pub(crate) fn bundle_head(&self, commit: &str) -> PathBuf {
            self.run(&["update-ref", "refs/heads/main", commit], None);
            let path = self.0.join("t.bundle");
            self.run(&["bundle", "create", &path.to_string_lossy(), "main"], None);
            path
        }
        /// A chain of commits on `main`, one per message, all with the same tree
        /// holding an empty `history.yaml`; bundle `main` and return the bundle and
        /// the commits, oldest first. The commit objects are written byte for byte,
        /// so a message need not be UTF-8 (`commit-tree` would re-encode it).
        pub(crate) fn chain(&self, messages: &[&[u8]]) -> (PathBuf, Vec<String>) {
            let blob = self.run(&["hash-object", "-w", "--stdin"], Some(b""));
            let spec = format!("100644 blob {blob}\thistory.yaml\n");
            let tree = self.run(&["mktree"], Some(spec.as_bytes()));
            let mut commits: Vec<String> = Vec::new();
            for message in messages {
                let mut raw = format!("tree {tree}\n").into_bytes();
                if let Some(parent) = commits.last() {
                    raw.extend(format!("parent {parent}\n").bytes());
                }
                raw.extend(b"author t <t@example.invalid> 0 +0000\n");
                raw.extend(b"committer t <t@example.invalid> 0 +0000\n\n");
                raw.extend(*message);
                let c = self.run(
                    &["hash-object", "-t", "commit", "-w", "--stdin"],
                    Some(&raw),
                );
                commits.push(c);
            }
            let head = commits.last().expect("at least one message");
            self.run(&["update-ref", "refs/heads/main", head], None);
            let path = self.0.join("t.bundle");
            self.run(&["bundle", "create", &path.to_string_lossy(), "main"], None);
            (path, commits)
        }
    }
    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// The bundle is either refused when fetched (fsck) or its export fails; it never
    /// writes outside the export directory.
    fn refused(entries: &[(&str, &str, &str)]) {
        let s = Scratch::new();
        let path = s.bundle(entries);
        let Ok(b) = Bundle::open(&path) else { return };
        let head = b.branch("main").unwrap().unwrap();
        assert!(b.export(&head).is_err(), "{entries:?}");
        assert!(b.exports.borrow().is_empty(), "nothing was written");
    }

    #[test]
    fn fetch_does_not_start_automatic_object_repacking() {
        let s = Scratch::new();
        let bundle = s.bundle(&[("100644", "blob", "a")]);
        let b = Bundle::open(&bundle).unwrap();
        let pack_count = || {
            std::fs::read_dir(b.dir.join("objects/pack"))
                .unwrap()
                .filter(|entry| {
                    entry
                        .as_ref()
                        .unwrap()
                        .path()
                        .extension()
                        .is_some_and(|ext| ext == "pack")
                })
                .count()
        };
        let before = pack_count();
        // Force the automatic loose-object task to run synchronously after fetch
        // unless the command wrapper disables automatic maintenance entirely.
        for (key, value) in [
            ("maintenance.autoDetach", "false"),
            ("maintenance.gc.enabled", "false"),
            ("maintenance.loose-objects.enabled", "true"),
            ("maintenance.loose-objects.auto", "1"),
            ("fetch.unpackLimit", "100"),
        ] {
            b.git(&["config", key, value]).unwrap();
        }
        for content in [b"loose-a".as_slice(), b"loose-b", b"loose-c"] {
            let (status, _, _) = run_with_input(
                b.command(&["hash-object", "-w", "--stdin"]),
                GIT_TIMEOUT,
                content.to_vec(),
            )
            .unwrap();
            assert!(status.success());
        }
        b.git(&[
            "fetch",
            "--quiet",
            &bundle.to_string_lossy(),
            "+refs/heads/*:refs/heads/*",
        ])
        .unwrap();
        assert_eq!(
            pack_count(),
            before,
            "automatic maintenance repacked the loose objects"
        );
        // Positive control: an explicit task still packs the seeded objects, so
        // the test cannot silently pass if Git changes its pack naming scheme.
        b.git(&["maintenance", "run", "--task=loose-objects"])
            .unwrap();
        assert!(
            pack_count() > before,
            "the maintenance task must exercise repacking"
        );
        assert!(b.branch("main").unwrap().is_some());
    }

    #[test]
    fn object_store_budget_counts_nested_files_and_io_failures() {
        let s = Scratch::new();
        let bundle = s.bundle(&[("100644", "blob", "a")]);
        assert!(matches!(
            Bundle::open_with_store_limit(&bundle, 0),
            Err(GitError::Bundle(_))
        ));
        let root = s.0.join("store");
        std::fs::create_dir_all(root.join("pack")).unwrap();
        std::fs::write(root.join("loose"), b"abc").unwrap();
        std::fs::write(root.join("pack/data.pack"), b"defg").unwrap();
        assert_eq!(check_object_store(&root, 7), Ok(()));
        assert!(matches!(
            check_object_store(&root, 6),
            Err(GitError::Bundle(_))
        ));
        assert!(matches!(
            check_object_store(&root.join("absent"), 7),
            Err(GitError::Io(_))
        ));
        #[cfg(unix)]
        {
            // Unix symlinks need no special privileges; Windows creation may.
            std::os::unix::fs::symlink(root.join("loose"), root.join("link")).unwrap();
            assert!(matches!(
                check_object_store(&root, 100),
                Err(GitError::Io(_))
            ));
        }
    }

    /// Bytes stored under the object store, as `check_object_store` counts them.
    fn stored(b: &Bundle) -> u64 {
        let mut total = 0;
        let mut pending = vec![b.dir.join("objects")];
        while let Some(dir) = pending.pop() {
            for entry in std::fs::read_dir(dir).unwrap() {
                let entry = entry.unwrap();
                let metadata = entry.metadata().unwrap();
                if metadata.is_dir() {
                    pending.push(entry.path());
                } else {
                    total += metadata.len();
                }
            }
        }
        total
    }

    /// Deterministic bytes that zlib cannot compress.
    fn noise(len: usize, mut seed: u64) -> Vec<u8> {
        (0..len)
            .map(|_| {
                seed = seed
                    .wrapping_mul(6_364_136_223_846_793_005)
                    .wrapping_add(1_442_695_040_888_963_407);
                (seed >> 56) as u8
            })
            .collect()
    }

    #[test]
    fn compressible_and_delta_packs_never_expand_on_disk() {
        // 64 MiB of zeros compresses to a small pack; twenty versions of an
        // incompressible 1 MiB file are stored as one base and small deltas.
        // Inflated, either would be tens of MiB; the store stays within the bound.
        let s = Scratch::new();
        let zeros = s.bundle_with(&vec![0u8; 64 << 20], &[("100644", "blob", "z")]);
        let size = std::fs::metadata(&zeros).unwrap().len();
        let bound = fetch_bound(&zeros, size).unwrap();
        assert!(bound < 1 << 20, "{bound}");
        let b = Bundle::open_with_store_limit(&zeros, bound).unwrap();
        assert!(stored(&b) <= bound, "{} > {bound}", stored(&b));

        let s = Scratch::new();
        let mut content = noise(1 << 20, 7);
        let mut parent: Option<String> = None;
        for i in 0..20u8 {
            content[usize::from(i) * 4096] = i;
            let blob = s.run(&["hash-object", "-w", "--stdin"], Some(&content));
            let spec = format!("100644 blob {blob}\tf\n");
            let tree = s.run(&["mktree"], Some(spec.as_bytes()));
            let mut args = vec!["commit-tree", tree.as_str(), "-m", "t"];
            if let Some(p) = &parent {
                args.extend(["-p", p.as_str()]);
            }
            parent = Some(s.run(&args, None));
        }
        let deltas = s.bundle_head(parent.as_deref().unwrap());
        let size = std::fs::metadata(&deltas).unwrap().len();
        let bound = fetch_bound(&deltas, size).unwrap();
        assert!(bound < 2 << 20, "{bound}");
        let b = Bundle::open_with_store_limit(&deltas, bound).unwrap();
        assert!(stored(&b) <= bound, "{} > {bound}", stored(&b));
    }

    #[test]
    fn bundles_over_the_store_bound_are_refused_before_fetch() {
        let s = Scratch::new();
        let bundle = s.bundle_with(&vec![b'a'; 8 << 20], &[("100644", "blob", "a")]);
        let size = std::fs::metadata(&bundle).unwrap().len();
        let bound = fetch_bound(&bundle, size).unwrap();
        // Three objects: blob, tree, commit.
        assert!(bound >= size + 3 * INDEX_PER_OBJECT, "{bound}");
        match Bundle::open_with_store_limit(&bundle, bound - 1) {
            Err(GitError::Bundle(e)) => assert!(e.starts_with("bundle may import up to "), "{e}"),
            other => panic!("{:?}", other.err()),
        }
        assert!(Bundle::open_with_store_limit(&bundle, bound).is_ok());

        // A pack header declaring more objects than the store can index is
        // refused whatever the bundle's size.
        let dir = s.0.join("forged");
        std::fs::create_dir_all(&dir).unwrap();
        let forged = dir.join("many.bundle");
        let mut bytes = b"# v2 git bundle\n".to_vec();
        bytes.extend(format!("{} refs/heads/main\n\n", "1".repeat(40)).bytes());
        bytes.extend(b"PACK\0\0\0\x02\xff\xff\xff\xff");
        std::fs::write(&forged, &bytes).unwrap();
        match Bundle::open(&forged) {
            Err(GitError::Bundle(e)) => assert!(e.starts_with("bundle may import up to "), "{e}"),
            other => panic!("{:?}", other.err()),
        }
    }

    #[test]
    fn bundle_headers_are_read_like_git() {
        let s = Scratch::new();
        let dir = s.0.join("headers");
        std::fs::create_dir_all(&dir).unwrap();
        let bound = |name: &str, bytes: &[u8]| {
            let path = dir.join(name);
            std::fs::write(&path, bytes).unwrap();
            fetch_bound(&path, bytes.len() as u64)
        };
        let pack = b"PACK\0\0\0\x02\0\0\0\x05trailing";
        let oid = "1".repeat(40);
        for (name, head) in [
            ("v2", format!("# v2 git bundle\n{oid} refs/heads/main\n\n")),
            (
                "v3",
                format!(
                    "# v3 git bundle\n@object-format=sha1\n-{oid} c\n{oid} refs/heads/main\n\n"
                ),
            ),
        ] {
            let mut bytes = head.clone().into_bytes();
            bytes.extend(pack);
            assert_eq!(
                bound(name, &bytes),
                Ok(pack.len() as u64 + 5 * INDEX_PER_OBJECT + INDEX_FIXED),
                "{name}"
            );
        }
        let refused = |name: &str, bytes: Vec<u8>, why: &str| match bound(name, &bytes) {
            Err(GitError::Bundle(e)) => assert_eq!(e, format!("not a git bundle: {why}")),
            other => panic!("{name}: {other:?}"),
        };
        let mut long = format!("# v2 git bundle\n{oid} refs/heads/").into_bytes();
        long.extend(vec![b'a'; usize::try_from(MAX_HEADER_LINE).unwrap()]);
        long.extend(b"\n\n");
        long.extend(pack);
        refused("long", long, "header line too long");
        refused(
            "sig",
            b"# v4 git bundle\n\nPACK".to_vec(),
            "unknown signature",
        );
        refused(
            "crlf",
            b"# v2 git bundle\r\n\r\nPACK".to_vec(),
            "unknown signature",
        );
        refused(
            "open",
            format!("# v2 git bundle\n{oid} m\n").into_bytes(),
            "header ends early",
        );
        refused(
            "nopack",
            b"# v2 git bundle\n\nPACX\0\0\0\x02\0\0\0\x01".to_vec(),
            "no pack header",
        );
        refused(
            "short",
            b"# v2 git bundle\n\nPACK\0\0".to_vec(),
            "no pack header",
        );
        refused(
            "v4",
            b"# v2 git bundle\n\nPACK\0\0\0\x04\0\0\0\x01".to_vec(),
            "no pack header",
        );
        assert!(matches!(
            fetch_bound(&dir.join("absent"), 0),
            Err(GitError::Bundle(e)) if e.starts_with("bundle unreadable: ")
        ));
    }

    #[test]
    fn unwinding_removes_bundle_and_export() {
        let s = Scratch::new();
        let b = Bundle::open(&s.bundle(&[("100644", "blob", "a")])).unwrap();
        let dir = b.dir.clone();
        let out = b.export(&b.branch("main").unwrap().unwrap()).unwrap();
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || {
            let _owned = b;
            panic!("test unwind");
        }));
        assert!(result.is_err());
        assert!(!dir.exists());
        assert!(!out.exists());
    }

    #[cfg(unix)]
    #[test]
    fn timeout_kills_grandchildren_even_after_parent_exit() {
        let s = Scratch::new();
        for (index, ending) in ["wait", "exit 0"].iter().enumerate() {
            let ready = s.0.join(format!("ready-{index}"));
            let survived = s.0.join(format!("survived-{index}"));
            let mut cmd = Command::new("sh");
            cmd.args([
                "-c",
                &format!("(printf ready > \"$1\"; sleep 2; printf survived > \"$2\") & {ending}"),
                "sh",
            ])
            .arg(&ready)
            .arg(&survived);
            let limit = std::time::Duration::from_secs(1);
            assert_eq!(run_with_timeout(cmd, limit), Err(GitError::Timeout(limit)));
            assert!(ready.exists(), "the grandchild started before the deadline");
            std::thread::sleep(std::time::Duration::from_millis(2200));
            assert!(!survived.exists(), "a grandchild survived the timeout");
        }
    }

    #[test]
    fn cancelled_scope_does_not_spawn_git() {
        use std::sync::{atomic::AtomicBool, Arc};
        crate::cancellation::with_flag(Arc::new(AtomicBool::new(true)), || {
            assert_eq!(
                run_with_timeout(Command::new("loj-no-such-program"), GIT_TIMEOUT),
                Err(GitError::Cancelled)
            );
        });
    }

    /// Cancellation reaching git during an export is its own kind, not an
    /// environment failure, and leaves nothing written.
    #[test]
    fn cancelled_export_is_not_a_git_failure() {
        use std::sync::{atomic::AtomicBool, Arc};
        let s = Scratch::new();
        let b = Bundle::open(&s.bundle(&[("100644", "blob", "history.yaml")])).unwrap();
        let head = b.branch("main").unwrap().unwrap();
        let result =
            crate::cancellation::with_flag(Arc::new(AtomicBool::new(true)), || b.export(&head));
        assert_eq!(result, Err(ExportError::Cancelled));
        assert!(b.exports.borrow().is_empty(), "nothing was written");
    }

    #[test]
    fn regular_tree_exports() {
        let s = Scratch::new();
        let path = s.bundle(&[("100644", "blob", "history.yaml")]);
        let b = Bundle::open(&path).unwrap();
        let out = b.export(&b.branch("main").unwrap().unwrap()).unwrap();
        assert_eq!(std::fs::read(out.join("history.yaml")).unwrap(), b"x\n");
        drop(b);
        assert!(!out.exists(), "the export is removed with the bundle");
    }

    #[test]
    fn export_reports_executable_modes_from_the_tree() {
        let s = Scratch::new();
        let path = s.bundle(&[
            ("100644", "blob", "history.yaml"),
            ("100755", "blob", "gen.sh"),
            ("100755", "blob", "rebuild.yaml"),
        ]);
        let b = Bundle::open(&path).unwrap();
        let (out, executable) = b.export_tree(&b.branch("main").unwrap().unwrap()).unwrap();
        assert_eq!(std::fs::read(out.join("gen.sh")).unwrap(), b"x\n");
        assert_eq!(
            executable.into_iter().collect::<Vec<_>>(),
            ["gen.sh", "rebuild.yaml"]
        );
    }

    #[test]
    fn batch_responses_must_match_the_checked_tree() {
        let entries = vec![("a".into(), "abcd".into(), 2)];
        assert_eq!(
            batch_blobs(b"abcd blob 2\nx\n\n", &entries).unwrap(),
            vec![b"x\n"]
        );
        for bad in [
            b"abcd blob 2".as_slice(),
            b"eeee blob 2\nx\n\n",
            b"abcd tree 2\nx\n\n",
            b"abcd blob 3\nx\n\n",
            b"abcd missing\n",
            b"abcd blob 2\nx\n",
            b"abcd blob 2\nx\nx",
            b"abcd blob 2\nx\n\ntrailing",
        ] {
            assert!(batch_blobs(bad, &entries).is_err(), "{bad:?}");
        }
        assert!(batch_blobs(b"", &[]).unwrap().is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn deadline_also_bounds_pipes_after_child_exit() {
        let mut cmd = Command::new("sh");
        cmd.args(["-c", "sleep 2 & exit 0"]);
        let limit = std::time::Duration::from_millis(100);
        let start = std::time::Instant::now();
        assert_eq!(
            run_with_input(cmd, limit, Vec::new()),
            Err(GitError::Timeout(limit))
        );
        assert!(start.elapsed() < std::time::Duration::from_secs(1));
    }

    #[test]
    fn batch_export_preserves_binary_empty_and_duplicate_blobs() {
        let s = Scratch::new();
        let binary = b"\0\xff\r\nheader blob 12\n";
        let blob = s.run(&["hash-object", "-w", "--stdin"], Some(binary));
        let empty = s.run(&["hash-object", "-w", "--stdin"], Some(b""));
        let tree = s.run(
            &["mktree"],
            Some(
                format!(
            "100644 blob {blob}\ta.bin\n100755 blob {blob}\tb.bin\n100644 blob {empty}\tempty\n"
        )
                .as_bytes(),
            ),
        );
        let b = Bundle::open(&s.bundle_tree(&tree)).unwrap();
        let head = b.branch("main").unwrap().unwrap();
        let out = b.export(&head).unwrap();
        for name in ["a.bin", "b.bin"] {
            assert_eq!(std::fs::read(out.join(name)).unwrap(), binary);
        }
        assert_eq!(std::fs::read(out.join("empty")).unwrap(), b"");
        assert_eq!(
            b.export_with_limit(&head, std::time::Duration::ZERO, None, Links::Refuse)
                .map(|t| t.directory),
            Err(ExportError::Environment(GitError::Timeout(
                std::time::Duration::ZERO
            )))
        );
    }

    #[test]
    fn traversal_names_are_refused() {
        refused(&[("100644", "blob", "..")]);
        refused(&[("100644", "blob", ".git")]);
        refused(&[("100644", "blob", "a:b")]);
        refused(&[("100644", "blob", r"..\x")]);
    }

    #[test]
    fn symlinks_are_refused() {
        refused(&[("120000", "blob", "link")]);
    }

    /// The change check's export lists links by mode and object ID, writes
    /// neither them nor anything through them, and keeps every other refusal.
    #[test]
    fn links_are_listed_without_being_written() {
        let s = Scratch::new();
        let path = s.bundle(&[
            ("100755", "blob", "history.yaml"),
            ("120000", "blob", "rebuild.yaml"),
            ("120000", "blob", "link"),
            ("100755", "blob", "gen.sh"),
        ]);
        let b = Bundle::open(&path).unwrap();
        let head = b.branch("main").unwrap().unwrap();
        let tree = b
            .export_canonical(&head, RepositoryKind::Law, Links::List)
            .unwrap();
        assert_eq!(
            tree.links.keys().map(String::as_str).collect::<Vec<_>>(),
            ["rebuild.yaml"]
        );
        assert_eq!(tree.links["rebuild.yaml"].0, "120000");
        assert!(tree.directory.join("history.yaml").is_file());
        for name in ["rebuild.yaml", "link", "gen.sh"] {
            assert!(
                std::fs::symlink_metadata(tree.directory.join(name)).is_err(),
                "{name}"
            );
        }
        assert_eq!(
            tree.executable
                .iter()
                .map(String::as_str)
                .collect::<Vec<_>>(),
            ["history.yaml"]
        );
        // Without listing them, the tree is refused.
        assert!(b
            .export_canonical(&head, RepositoryKind::Law, Links::Refuse)
            .is_err());
        for entries in [
            &[("120000", "blob", "..")][..],
            &[("120000", "blob", "a:b")][..],
            &[("120000", "blob", "A.yaml"), ("100644", "blob", "a.yaml")][..],
            // Regular files outside the canonical data.
            &[("100644", "blob", "a:b")][..],
            &[("100644", "blob", "A.jpg"), ("100644", "blob", "a.jpg")][..],
            &[
                ("100644", "blob", "History.yaml"),
                ("100644", "blob", "history.yaml"),
            ][..],
        ] {
            let s = Scratch::new();
            let Ok(b) = Bundle::open(&s.bundle(entries)) else {
                continue;
            };
            let head = b.branch("main").unwrap().unwrap();
            assert!(
                b.export_canonical(&head, RepositoryKind::Law, Links::List)
                    .is_err(),
                "{entries:?}"
            );
            assert!(b.exports.borrow().is_empty(), "nothing was written");
        }
    }

    #[test]
    fn case_collisions_are_refused() {
        refused(&[("100644", "blob", "A.yaml"), ("100644", "blob", "a.yaml")]);
    }

    #[test]
    fn oversized_files_are_refused() {
        let s = Scratch::new();
        let big = vec![b'x'; usize::try_from(MAX_FILE).unwrap() + 1];
        let b = Bundle::open(&s.bundle_with(&big, &[("100644", "blob", "law.yaml")])).unwrap();
        let err = b
            .export(&b.branch("main").unwrap().unwrap())
            .unwrap_err()
            .to_string();
        assert!(err.contains("input budget"), "{err}");
        assert!(b.exports.borrow().is_empty(), "nothing was written");
        // Nine 16 MiB files exceed the 128 MiB total.
        let s = Scratch::new();
        let full = vec![b'x'; usize::try_from(MAX_FILE).unwrap()];
        let names: Vec<String> = (0..9).map(|i| format!("f{i}.md")).collect();
        let entries: Vec<_> = names
            .iter()
            .map(|n| ("100644", "blob", n.as_str()))
            .collect();
        let b = Bundle::open(&s.bundle_with(&full, &entries)).unwrap();
        assert!(b.export(&b.branch("main").unwrap().unwrap()).is_err());
    }

    /// The texts go into reports, so they stay as they were before the errors
    /// had a type.
    #[test]
    fn error_texts_are_stable() {
        use std::error::Error;
        let failed = GitError::Failed("git failed (exit code: 128): fatal: bad object".into());
        let blob = GitError::Blob {
            path: "law.yaml".into(),
            source: Box::new(failed.clone()),
        };
        for (error, text) in [
            (
                GitError::Bundle("bundle unreadable: gone".into()),
                "bundle unreadable: gone",
            ),
            (GitError::Io("disk full".into()), "disk full"),
            (
                GitError::Unavailable("program not found".into()),
                "git is not available: program not found",
            ),
            (
                GitError::Timeout(GIT_TIMEOUT),
                "git did not finish within 120 s",
            ),
            (
                GitError::OutputLimit,
                "git output is larger than 268435456 bytes",
            ),
            (
                GitError::Revision("--all".into()),
                "not a commit hash or branch: \"--all\"",
            ),
            (
                GitError::Unexpected("git printed a non-UTF-8 commit hash"),
                "git printed a non-UTF-8 commit hash",
            ),
            (
                blob.clone(),
                "cannot read law.yaml: git failed (exit code: 128): fatal: bad object",
            ),
        ] {
            assert_eq!(error.to_string(), text);
        }
        assert_eq!(
            blob.source().map(ToString::to_string),
            Some(failed.to_string())
        );
        assert!(failed.source().is_none());
        // An export error reads as its cause, whichever kind it is.
        let environment = ExportError::Environment(blob.clone());
        assert_eq!(environment.to_string(), blob.to_string());
        assert!(environment.source().is_some());
        let tree = ExportError::Tree("unsafe path in the bundle tree: \"a:b\"".into());
        assert_eq!(tree.to_string(), "unsafe path in the bundle tree: \"a:b\"");
        assert!(tree.source().is_none());
        // Neither a file-system failure nor a cancellation is a git error.
        let io = ExportError::Io("disk full".into());
        assert_eq!(io.to_string(), "disk full");
        assert!(io.source().is_none());
        assert_eq!(ExportError::Cancelled.to_string(), "export cancelled");
        assert!(ExportError::Cancelled.source().is_none());
    }

    #[test]
    fn failures_have_a_kind() {
        let missing = std::env::temp_dir().join(format!("loj-no-bundle-{}", std::process::id()));
        assert!(matches!(
            Bundle::open(&missing).err(),
            Some(GitError::Bundle(e)) if e.starts_with("bundle unreadable: ")
        ));
        let s = Scratch::new();
        let b = Bundle::open(&s.bundle(&[("100644", "blob", "history.yaml")])).unwrap();
        let head = b.branch("main").unwrap().unwrap();
        for result in [
            b.is_ancestor("--all", &head).err(),
            b.range(&["--all"], &head, 10).err(),
            b.message("--all").err(),
        ] {
            assert_eq!(result, Some(GitError::Revision("--all".into())));
        }
        // A caller's invalid revision stops an export as an environment failure.
        assert_eq!(
            b.export("--all"),
            Err(ExportError::Environment(GitError::Revision("--all".into())))
        );
        let mut cmd = Command::new("loj-no-such-program");
        cmd.arg("x");
        assert!(matches!(
            run_with_timeout(cmd, GIT_TIMEOUT),
            Err(GitError::Unavailable(_))
        ));
    }

    #[test]
    fn slow_commands_are_killed() {
        #[cfg(windows)]
        let cmd = {
            let mut c = Command::new("ping");
            c.args(["-n", "30", "127.0.0.1"]);
            c
        };
        #[cfg(not(windows))]
        let cmd = {
            let mut c = Command::new("sleep");
            c.arg("30");
            c
        };
        let start = std::time::Instant::now();
        let err = run_with_timeout(cmd, std::time::Duration::from_millis(300)).unwrap_err();
        assert_eq!(
            err,
            GitError::Timeout(std::time::Duration::from_millis(300))
        );
        assert!(start.elapsed() < std::time::Duration::from_secs(10));
    }

    #[test]
    fn option_like_revisions_are_refused() {
        for bad in [
            "",
            "-h",
            "--all",
            "--output=x",
            "a b",
            "a\nb",
            "a..b",
            "a...b",
            "HEAD",
            "abc",
            "ABCDEF12",
            "abcd^",
            "abcd~1",
            "abcd:history.yaml",
            "main@{1}",
            "refs/heads/",
            "refs/heads/-x",
            "refs/heads/a..b",
            "refs/heads/a^",
            "refs/heads/x.lock",
            "refs/tags/v1",
        ] {
            assert!(revision(bad).is_err(), "{bad:?}");
        }
        for ok in [
            "abcd",
            "0123456789abcdef0123456789abcdef01234567",
            "refs/heads/main",
            "refs/heads/feat/x-1",
        ] {
            assert!(revision(ok).is_ok(), "{ok:?}");
        }
        let s = Scratch::new();
        let b = Bundle::open(&s.bundle(&[("100644", "blob", "history.yaml")])).unwrap();
        let head = b.branch("main").unwrap().unwrap();
        assert!(revision(&head).is_ok());
        assert_eq!(b.commit("--all"), Ok(None));
        assert!(b.is_ancestor("--all", &head).is_err());
        assert!(b.range(&["--all"], &head, 10).is_err());
        assert!(b.message("--all").is_err());
        assert!(b.export("--all").is_err());
    }

    /// A commit object that ends after its header (no blank line) has an empty
    /// message, which the change check reports as declaring no `LoJ-Change`.
    #[test]
    fn commit_without_blank_line_has_empty_message() {
        let s = Scratch::new();
        let tree = s.run(&["mktree"], Some(b""));
        let raw = format!(
            "tree {tree}\nauthor t <t@example.invalid> 0 +0000\ncommitter t <t@example.invalid> 0 +0000\n"
        );
        let c = s.run(
            &["hash-object", "-t", "commit", "-w", "--stdin"],
            Some(raw.as_bytes()),
        );
        s.run(&["update-ref", "refs/heads/main", &c], None);
        let path = s.0.join("t.bundle");
        s.run(&["bundle", "create", &path.to_string_lossy(), "main"], None);
        let b = Bundle::open(&path).unwrap();
        assert_eq!(b.message(&c), Ok(Some(String::new())));
    }

    /// A refused tree is a `Tree` error; a git failure while exporting is an
    /// `Environment` error, so the change check can stop on it.
    #[test]
    fn export_errors_say_whether_git_failed() {
        let s = Scratch::new();
        let b = Bundle::open(&s.bundle(&[("100644", "blob", "a:b")])).unwrap();
        let head = b.branch("main").unwrap().unwrap();
        assert!(matches!(b.export(&head), Err(ExportError::Tree(_))));
        let s = Scratch::new();
        let b = Bundle::open(&s.bundle(&[("100644", "blob", "history.yaml")])).unwrap();
        let head = b.branch("main").unwrap().unwrap();
        b.break_for_test();
        assert!(matches!(
            b.export(&head),
            Err(ExportError::Environment(GitError::Failed(_)))
        ));
    }

    /// The reason is one line, bounded, and free of control characters.
    #[test]
    fn failure_reasons_are_bounded_and_clean() {
        #[cfg(windows)]
        let status = {
            use std::os::windows::process::ExitStatusExt;
            std::process::ExitStatus::from_raw(128)
        };
        #[cfg(unix)]
        let status = {
            use std::os::unix::process::ExitStatusExt;
            std::process::ExitStatus::from_raw(128 << 8)
        };
        let reason = failure(&status, b"fatal: \x1b[31mred\x1b[0m\rx\nsecond line");
        assert!(reason.ends_with("fatal: ?[31mred?[0m?x"), "{reason}");
        let reason = failure(&status, "a\u{202E}b\u{200B}c".as_bytes());
        assert!(reason.ends_with("a?b?c"), "{reason}");
        // The edges of each range are inside; the characters just outside are not.
        for c in [
            '\u{00AD}', '\u{061C}', '\u{180E}', '\u{200B}', '\u{200F}', '\u{202A}', '\u{202E}',
            '\u{2060}', '\u{2069}', '\u{FEFF}',
        ] {
            assert!(invisible(c), "{:04X}", c as u32);
        }
        for c in [
            '\u{200A}', '\u{2010}', '\u{2029}', '\u{202F}', '\u{205F}', '\u{206A}',
        ] {
            assert!(!invisible(c), "{:04X}", c as u32);
        }
        let long = "x".repeat(1000);
        let reason = failure(&status, long.as_bytes());
        assert!(
            reason.ends_with('…') && reason.chars().count() < 400,
            "{reason}"
        );
    }

    /// `probe` maps exit status 0 and 1 of `merge-base --is-ancestor` to yes and no.
    #[test]
    fn ancestry_is_yes_or_no() {
        let s = Scratch::new();
        let (path, c) = s.chain(&[b"a\n", b"b\n"]);
        let b = Bundle::open(&path).unwrap();
        assert_eq!(b.is_ancestor(&c[0], &c[1]), Ok(true));
        assert_eq!(b.is_ancestor(&c[1], &c[0]), Ok(false));
    }

    /// An absent object is `Ok(None)`; a git failure is `Err`, never "absent".
    #[test]
    fn git_failures_are_not_absence() {
        let s = Scratch::new();
        let b = Bundle::open(&s.bundle(&[("100644", "blob", "history.yaml")])).unwrap();
        let head = b.branch("main").unwrap().unwrap();
        let absent = "0123456789abcdef0123456789abcdef01234567";
        assert_eq!(b.commit(absent), Ok(None));
        assert_eq!(b.branch("nope"), Ok(None));
        assert_eq!(b.is_ancestor(&head, &head), Ok(true));
        // A missing commit makes merge-base and cat-file fail (status 128).
        assert!(b.is_ancestor(absent, &head).is_err());
        assert!(b.message(absent).is_err());
        let msg = b.message(&head).unwrap().unwrap();
        assert_eq!(msg.trim(), "t");
        // With the object store gone, reading the message fails instead of
        // yielding an empty message.
        std::fs::remove_dir_all(b.dir.join("objects")).unwrap();
        let err = b.message(&head).unwrap_err();
        assert!(matches!(err, GitError::Failed(_)), "{err}");
        assert!(err.to_string().starts_with("git failed"), "{err}");
        assert!(b.range(&[&head], &head, 10).is_err());
    }
}
