//! Acquisition and caching of commit snapshots for change and reference checks.
use super::{Change, RepositoryKind, CH};
use crate::common::findings::Findings;
use crate::common::{load_yaml, Check, Class, Loaded, ResultValue};
use crate::git::{Bundle, ExportError, ExportedTree, Links};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::marker::PhantomData;
use std::path::{Path, PathBuf};

/// The AST of one revision at one commit, or why there is none.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Ast {
    /// The package passes L1.
    Built(Value),
    /// The revision cannot build an AST (CHG-04): its package fails L0 or L1,
    /// or its text is partial under the earlier rules (see `Snapshot::ast`).
    Unbuildable(String),
    /// The package check did not complete (a file could not be read, a limit
    /// was reached, a version is not supported): whether the revision can
    /// build an AST is not known, so it is neither compared nor treated as a
    /// revision that cannot build one.
    Undetermined(String),
    /// The `schemaVersion` of the package's `law.yaml` is one this checker
    /// does not process (VAL-04): no AST, and the judgments that compare it
    /// are unprocessable, never undetermined under CHG-04 (CHG-04).
    Unprocessable(String),
}

/// The state of a record version at one commit. It reads its files from an
/// export that `Bundle` removes when dropped, so it borrows that bundle: a
/// snapshot, and the ASTs it builds on demand, cannot outlive the export.
#[derive(Default)]
pub(crate) struct Snapshot<'b> {
    pub history: Option<Value>,
    pub history_bytes: Option<Vec<u8>>,
    /// revision_id -> AST of the package, or why there is none, whatever the
    /// status of the text. The change check reads it with `ast`: whether a
    /// partial text is compared depends on the commit, and commits share a
    /// snapshot. A fixed reference reads it as it is (FIXREF-07).
    pub(crate) asts: BTreeMap<String, Ast>,
    /// revision_id -> package path.
    pub packages: BTreeMap<String, String>,
    pub files: BTreeMap<String, [u8; 32]>,
    /// Paths whose Git file mode is executable (`100755`); every other file in
    /// `files` is `100644`.
    pub executable: BTreeSet<String>,
    /// Symbolic links (`120000`) and submodules (`160000`) of the canonical
    /// data: path -> (mode, object ID). They are not in `files`: the export
    /// never follows, reads or writes them (CHG-02 judges them by mode).
    /// Entries outside the canonical data are not kept. Only the change check
    /// lists them; for a fixed reference they refuse the tree.
    pub links: BTreeMap<String, (String, String)>,
    pub documents: BTreeMap<String, Value>,
    /// The YAML files that violate CORE-03, with the version read from their
    /// `schemaVersion` line, if it is a known one of their kind (VAL-04).
    pub(super) invalid: BTreeMap<String, Option<&'static str>>,
    /// Why the history manifest could not be used (unreadable, an unsupported
    /// `schemaVersion`, an invalid Revision ID), if so. `history` and
    /// `packages` are then empty, while the file lists are complete, which
    /// is all `auxiliary` compares (CHG-02).
    pub manifest_error: Option<String>,
    /// Whether the files of the commit are read by the rules of
    /// common/v1alpha3 (CORE-05), once known (see `policy::common_of`).
    pub(super) v3: std::cell::OnceCell<bool>,
    /// The export of the commit, kept by the bundle until it is dropped.
    pub(super) directory: PathBuf,
    pub(super) bundle: PhantomData<&'b Bundle>,
}

/// The snapshot of a law repository for resolving a fixed reference. Its
/// history manifest is usable; an unusable one is a refused tree
/// (`ExportError::Tree`), and so is a tree with a link anywhere.
pub(crate) fn snapshot<'b>(b: &'b Bundle, commit: &str) -> Result<Snapshot<'b>, ExportError> {
    let mut snapshot = read_snapshot(b, commit, RepositoryKind::Law, Links::Refuse)?;
    if let Some(e) = snapshot.manifest_error.take() {
        return Err(ExportError::Tree(e));
    }
    snapshot.build_asts(|_| true);
    Ok(snapshot)
}

pub(super) fn read_snapshot<'b>(
    b: &'b Bundle,
    commit: &str,
    repository: RepositoryKind,
    links: Links,
) -> Result<Snapshot<'b>, ExportError> {
    let ExportedTree {
        directory: dir,
        executable,
        links,
    } = b.export_canonical(commit, repository, links)?;
    let mut files = BTreeMap::new();
    let mut documents = BTreeMap::new();
    let mut invalid = BTreeMap::new();
    let mut pending = vec![dir.clone()];
    while let Some(directory) = pending.pop() {
        if crate::cancellation::checkpoint() {
            return Err(ExportError::Cancelled);
        }
        for entry in std::fs::read_dir(directory).map_err(|e| ExportError::Io(e.to_string()))? {
            if crate::cancellation::checkpoint() {
                return Err(ExportError::Cancelled);
            }
            let entry = entry.map_err(|e| ExportError::Io(e.to_string()))?;
            let path = entry.path();
            if path.is_dir() {
                pending.push(path);
            } else {
                let bytes = std::fs::read(&path).map_err(|e| ExportError::Io(e.to_string()))?;
                let relative = path
                    .strip_prefix(&dir)
                    .map_err(|e| {
                        ExportError::Io(format!("cannot locate exported file in its tree: {e}"))
                    })?
                    .to_string_lossy()
                    .replace('\\', "/");
                if relative.ends_with(".yaml") {
                    let kind = crate::common::kind_prefix(&path);
                    let violation = match crate::common::parse_yaml_bytes(bytes.clone(), kind) {
                        Loaded::Ok(value, _) => {
                            documents.insert(relative.clone(), value);
                            None
                        }
                        Loaded::Invalid(_, version) => Some(Some(version)),
                        Loaded::Unreadable(_) => Some(None),
                    };
                    if let Some(version) = violation {
                        invalid.insert(relative.clone(), version);
                        // The values are still compared when only the bytes
                        // violate CORE-03.
                        if let Some(value) = std::str::from_utf8(&bytes)
                            .ok()
                            .and_then(|text| crate::common::yaml::parse(text).ok())
                        {
                            documents.insert(relative.clone(), value);
                        }
                    }
                }
                files.insert(relative, Sha256::digest(&bytes).into());
            }
        }
    }
    // The export holds every blob byte for byte, so the raw manifest is read from
    // it rather than from git again. No file of that name (absent, or a directory
    // in the tree) is no manifest, a finding about the data; failing to look at or
    // read the file leaves the check undetermined.
    let manifest = dir.join("history.yaml");
    let unreadable =
        |e: std::io::Error| ExportError::Io(format!("cannot read history.yaml at {commit}: {e}"));
    let history_bytes = if repository == RepositoryKind::Registry {
        None
    } else {
        match std::fs::metadata(&manifest) {
            Ok(m) if m.is_file() => Some(std::fs::read(&manifest).map_err(unreadable)?),
            Ok(_) => None,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(unreadable(e)),
        }
    };
    let mut snapshot = Snapshot {
        history: None,
        history_bytes,
        asts: BTreeMap::new(),
        packages: BTreeMap::new(),
        files,
        executable,
        links,
        documents,
        invalid,
        manifest_error: None,
        v3: std::cell::OnceCell::new(),
        directory: dir,
        bundle: PhantomData,
    };
    if repository == RepositoryKind::Registry {
        return Ok(snapshot);
    }
    match read_manifest(&snapshot.directory, snapshot.history_bytes.is_some()) {
        Ok((history, packages)) => (snapshot.history, snapshot.packages) = (history, packages),
        Err(e) => snapshot.manifest_error = Some(e),
    }
    Ok(snapshot)
}

type Packages = BTreeMap<String, String>;

/// The history manifest of an exported tree and the package of each revision
/// with text, or why the manifest cannot be used.
fn read_manifest(dir: &Path, present: bool) -> Result<(Option<Value>, Packages), String> {
    let history = match load_yaml(&dir.join("history.yaml")) {
        Loaded::Ok(v, _)
            if v["schemaVersion"] == crate::repository::HISTORY
                || v["schemaVersion"] == crate::repository::HISTORY_V2 =>
        {
            Some(v)
        }
        _ if present => {
            return Err("history manifest is unreadable or has an unsupported schemaVersion".into())
        }
        _ => None,
    };
    let mut packages = BTreeMap::new();
    for r in history
        .as_ref()
        .and_then(|h| h["revisions"].as_array())
        .into_iter()
        .flatten()
    {
        let Some(id) = r["id"].as_str() else { continue };
        if !matches!(r["text"]["status"].as_str(), Some("complete" | "partial")) {
            continue;
        }
        if !crate::repository::history::valid_revision_id(id) {
            return Err("invalid Revision ID cannot select a package".into());
        }
        let path = crate::repository::history::package_path(r);
        packages.insert(id.to_owned(), path);
    }
    Ok((history, packages))
}

impl Snapshot<'_> {
    /// CHG-04: the AST of revision `id` for a comparison under the common
    /// version `common`. common/v1alpha3 compares the AST of a partial text
    /// like any other; the earlier versions take a partial text as one that
    /// cannot build an AST.
    pub(super) fn ast(&self, id: &str, common: &str) -> Option<&Ast> {
        static PARTIAL: std::sync::LazyLock<Ast> =
            std::sync::LazyLock::new(|| Ast::Unbuildable("partial text".into()));
        let ast = self.asts.get(id)?;
        let partial = || {
            self.history
                .as_ref()
                .and_then(|h| h["revisions"].as_array())
                .into_iter()
                .flatten()
                .any(|r| r["id"] == id && r["text"]["status"] == "partial")
        };
        Some(if common != super::migration::COMMON && partial() {
            &PARTIAL
        } else {
            ast
        })
    }

    /// CHG-02: declared corrections/restorations do not build an AST. A cached
    /// commit may need that AST later, as the parent of a different change.
    pub(super) fn build_asts(&mut self, needed: impl Fn(&str) -> bool) {
        for revision in self
            .history
            .as_ref()
            .and_then(|h| h["revisions"].as_array())
            .into_iter()
            .flatten()
        {
            let Some(id) = revision["id"].as_str() else {
                continue;
            };
            // Leaving early is safe: the report is cancelled by
            // `checks::run_with_space` before it is returned.
            if crate::cancellation::checkpoint() {
                break;
            }
            let Some(path) = self.packages.get(id) else {
                continue;
            };
            if !needed(id) || self.asts.contains_key(id) {
                continue;
            }
            let pkg = crate::v1alpha2::check(&self.directory.join(path), &[Check::L0, Check::L1]);
            let ast = match pkg.ast {
                Some(ast) => Ast::Built(ast),
                // A law.yaml that is missing or cannot be read has another
                // BASIC-01 reason; it leaves the AST undetermined.
                None if pkg
                    .report
                    .diagnostics
                    .iter()
                    .any(|d| d.code.ends_with("/unsupported-version")) =>
                {
                    Ast::Unprocessable(format!(
                        "{path} has a schemaVersion this checker does not process"
                    ))
                }
                // L1 is incomplete whenever there is no AST; L0 tells a
                // package that fails from one that could not be checked.
                None if pkg.report.result(Check::L0) == Some(ResultValue::Incomplete) => {
                    Ast::Undetermined("the package check did not complete".into())
                }
                None => Ast::Unbuildable("the package does not pass L1".into()),
            };
            self.asts.insert(id.to_owned(), ast);
        }
    }
}

/// Export `commit` unless the cache has it. A tree refused for its content is
/// noted and cached as `None`. `Err` is a failure of the environment, which
/// ends the whole check.
pub(super) fn load_snapshot<'b>(
    b: &'b Bundle,
    commit: &str,
    repository: RepositoryKind,
    change: &Change<'_>,
    cache: &mut BTreeMap<String, Option<Snapshot<'b>>>,
    f: &mut Findings,
) -> Result<(), String> {
    if let Some(cached) = cache.get_mut(commit) {
        if let Some(snapshot) = cached {
            let needed = change.needs_ast(snapshot);
            snapshot.build_asts(needed);
        }
        return Ok(());
    }
    match read_snapshot(b, commit, repository, Links::List) {
        Ok(mut s) => {
            let needed = change.needs_ast(&s);
            s.build_asts(needed);
            cache.insert(commit.to_owned(), Some(s));
        }
        // Cancellation stops the check like an environment failure; the report
        // is then made incomplete by `cancellation::finish`.
        Err(e @ (ExportError::Environment(_) | ExportError::Io(_) | ExportError::Cancelled)) => {
            return Err(format!("{commit}: {e}"))
        }
        Err(ExportError::Tree(e)) => {
            f.incomplete.insert(CH);
            f.note(
                CH,
                Class::Undetermined,
                "CHG-02",
                change.common(),
                format!("{commit}: tree refused: {e}"),
                change.at,
                "",
            );
            cache.insert(commit.to_owned(), None);
        }
    }
    Ok(())
}
