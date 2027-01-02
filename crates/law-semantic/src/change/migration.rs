//! CHG-09 `migration` (from common/v1alpha3 on): one commit moves every version
//! package to one specification version along the AST mapping table of the
//! target version (AST-03 of loj/v1alpha4 and loj/v1alpha5), and changes no other canonical
//! data file, except the `schemaVersion` of the rebuild report that the
//! target combination requires. A change of a canonical data file outside
//! that range is reported under CHG-02, as for every other change kind.
use super::{Ast, Change, Findings, Snapshot, CH};
use crate::common::Class;
use serde_json::Value;
use std::collections::BTreeSet;

/// The common version that introduced the migration requirements.
pub(super) const COMMON: &str = "common/v1alpha3";
const REBUILD_V1: &str = "loj-rebuild/v1alpha1";
const REBUILD_V2: &str = "loj-rebuild/v1alpha2";

/// What the source of a migration may not hold.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Forbidden {
    /// Nothing is forbidden.
    Nothing,
    /// A ruby tag.
    Ruby,
    /// A ruby tag, or a `lojref:`/`lojxref:` link.
    RubyAndLinks,
}

/// The rows of the mapping tables: (from, to, what the source may not hold).
/// Every other pair, the reverse ones and those that keep the version
/// included, has no mapping.
const TABLE: [(&str, &str, Forbidden); 3] = [
    ("loj/v1alpha2", "loj/v1alpha4", Forbidden::RubyAndLinks),
    ("loj/v1alpha3", "loj/v1alpha4", Forbidden::Ruby),
    ("loj/v1alpha4", "loj/v1alpha5", Forbidden::Nothing),
];

fn mapping(from: &str, to: &str) -> Option<Forbidden> {
    TABLE
        .iter()
        .find(|(f, t, _)| *f == from && *t == to)
        .map(|(_, _, forbidden)| *forbidden)
}

/// The files of the version packages of `packages` in one snapshot: each
/// `law.yaml` and the documents it lists (spec/v1alpha4/01-overview.md: a
/// version package is `law.yaml` and the Markdown it lists). Other files in
/// a package directory are not part of the package (MAN-03).
fn package_files(snapshot: &Snapshot, packages: &BTreeSet<&String>, out: &mut BTreeSet<String>) {
    for id in packages {
        let Some(manifest) = snapshot.packages.get(*id) else {
            continue;
        };
        out.insert(manifest.clone());
        let Some(law) = snapshot.documents.get(manifest) else {
            continue;
        };
        for document in crate::repository::history::list(&law["documents"]) {
            if let Some(path) = document["path"].as_str() {
                out.insert(format!("versions/{id}/{path}"));
            }
        }
    }
}

/// The `schemaVersion` of a YAML document of the snapshot, if it is a string.
fn version<'a>(snapshot: &'a Snapshot, path: &str) -> Option<&'a str> {
    snapshot.documents.get(path)?["schemaVersion"].as_str()
}

/// The `schemaVersion` of a `law.yaml` of the snapshot, if this checker
/// processes it (VAL-04), also of one that violates CORE-03.
fn known_version<'a>(snapshot: &'a Snapshot, path: &str) -> Option<&'a str> {
    if let Some(version) = snapshot.invalid.get(path) {
        return *version;
    }
    version(snapshot, path).filter(|v| crate::v1alpha2::Version::parse(v).is_some())
}

/// The document without its top-level `schemaVersion`.
fn without_version(doc: &Value) -> Value {
    let mut doc = doc.clone();
    if let Some(object) = doc.as_object_mut() {
        object.remove("schemaVersion");
    }
    doc
}

impl Change<'_> {
    pub(super) fn migration(&self, before: &Snapshot, after: &Snapshot, f: &mut Findings) {
        let commit = self.commit;
        // The package of each revision with text: its law.yaml, before and after.
        let ids: BTreeSet<&String> = before
            .packages
            .keys()
            .chain(after.packages.keys())
            .collect();
        let mut sources = BTreeSet::new();
        let mut targets = BTreeSet::new();
        let mut pairs = Vec::new();
        for id in &ids {
            let (old, new) = (before.packages.get(*id), after.packages.get(*id));
            let present =
                |s: &Snapshot, p: Option<&String>| p.is_some_and(|p| s.files.contains_key(p));
            match (present(before, old), present(after, new)) {
                (true, true) => {}
                // VAL-04: without a law.yaml on either side nothing was added
                // or removed, but neither the versions nor the ASTs can be
                // compared: unprocessable (CHG-04).
                (false, false) => {
                    for snapshot in [before, after] {
                        let _ = self.unprocessable_package(snapshot, id, f);
                    }
                    continue;
                }
                (false, true) => {
                    self.error(
                        f,
                        "CHG-09",
                        format!("{commit}: migration adds version package {id}"),
                    );
                    continue;
                }
                (true, false) => {
                    self.error(
                        f,
                        "CHG-09",
                        format!("{commit}: migration removes version package {id}"),
                    );
                    continue;
                }
            }
            let (Some(old), Some(new)) = (old, new) else {
                continue;
            };
            // CHG-04 / VAL-04: a manifest whose version this checker does not
            // process has no AST, and its version is not used to judge the
            // range of the migration either: both are unprocessable. The
            // version of the other side is still judged. Each side is
            // reported on its own.
            let (from, to) = (known_version(before, old), known_version(after, new));
            for (side, snapshot) in [(from, before), (to, after)] {
                if side.is_none() {
                    let _ = self.unprocessable_package(snapshot, id, f);
                }
            }
            sources.extend(from);
            targets.extend(to);
            if let (Some(from), Some(to)) = (from, to) {
                pairs.push((id.as_str(), from, to));
            }
        }
        if sources.len() > 1 {
            self.error(
                f,
                "CHG-09",
                format!(
                    "{commit}: migration moves packages of more than one version ({})",
                    join(&sources)
                ),
            );
        }
        if targets.len() > 1 {
            self.error(
                f,
                "CHG-09",
                format!(
                    "{commit}: migration moves packages to more than one version ({})",
                    join(&targets)
                ),
            );
        }
        let unmapped: BTreeSet<(&str, &str)> = pairs
            .iter()
            .filter(|(_, from, to)| mapping(from, to).is_none())
            .map(|(_, from, to)| (*from, *to))
            .collect();
        for (from, to) in &unmapped {
            self.error(
                f,
                "CHG-09",
                format!("{commit}: no AST mapping table from {from} to {to}"),
            );
        }
        for (id, from, to) in &pairs {
            self.migrated_ast(before, after, id, from, to, f);
        }
        self.migration_scope(before, after, &ids, f);
        self.migration_combination(after, f);
    }

    /// The mapped AST of one package is the AST after the commit. Without an
    /// AST on either side, the package is not compared (CHG-04).
    fn migrated_ast(
        &self,
        before: &Snapshot,
        after: &Snapshot,
        id: &str,
        from: &str,
        to: &str,
        f: &mut Findings,
    ) {
        let commit = self.commit;
        let Some(forbidden) = mapping(from, to) else {
            return; // reported once per pair
        };
        // The precondition reads the package before the move only, so it is
        // checked whenever that package passes L1, whatever the other side.
        if forbidden != Forbidden::Nothing
            && matches!(before.ast(id, self.common()), Some(Ast::Built(_)))
        {
            match before.unmapped_notation(id, forbidden == Forbidden::RubyAndLinks) {
                Ok(None) => {}
                Ok(Some(what)) => {
                    self.error(
                        f,
                        "CHG-09",
                        format!("{commit}: revision {id} has a {what}, which the {from} mapping does not allow"),
                    );
                    return;
                }
                Err(e) => {
                    f.incomplete.insert(CH);
                    f.note(
                        CH,
                        Class::Undetermined,
                        "CHG-09",
                        self.common(),
                        format!("{commit}: links and ruby tags of revision {id} not checked: {e}"),
                        self.at,
                        "",
                    );
                    return;
                }
            }
        }
        let (old, new) = match (before.ast(id, self.common()), after.ast(id, self.common())) {
            (Some(Ast::Built(old)), Some(Ast::Built(new))) => (old, new),
            (old, new) => {
                // A revision that cannot build an AST is a CHG-04 note; a
                // package check that did not complete leaves the comparison
                // of CHG-09 undetermined.
                let (rule, why) = [old, new]
                    .into_iter()
                    .find_map(|ast| match ast {
                        Some(Ast::Unbuildable(e)) => Some(("CHG-04", e.as_str())),
                        _ => None,
                    })
                    .or_else(|| {
                        [old, new].into_iter().find_map(|ast| match ast {
                            Some(Ast::Undetermined(e)) => Some(("CHG-09", e.as_str())),
                            _ => None,
                        })
                    })
                    .unwrap_or(("CHG-04", "no AST"));
                f.incomplete.insert(CH);
                f.note(
                    CH,
                    Class::Undetermined,
                    rule,
                    self.common(),
                    format!("{commit}: revision {id} not compared: {why}"),
                    self.at,
                    "",
                );
                return;
            }
        };
        let mut mapped = old.clone();
        mapped["schemaVersion"] = Value::String(to.to_owned());
        if &mapped != new {
            self.error(
                f,
                "CHG-09",
                format!(
                    "{commit}: the AST of revision {id} after the migration is not the mapped AST"
                ),
            );
        }
    }

    /// The files a migration may change: the files of the version packages
    /// (`law.yaml` and the documents it lists before or after the commit,
    /// compared through their ASTs), and the top-level `schemaVersion` of
    /// the rebuild report (v1alpha1 to v1alpha2). The glyph notes keep every
    /// value: no glyph-notes version declares that its values keep their
    /// meaning under an earlier version. Both keep their Git file mode. The
    /// history manifest and every other canonical data file are outside the
    /// migration.
    fn migration_scope(
        &self,
        before: &Snapshot,
        after: &Snapshot,
        packages: &BTreeSet<&String>,
        f: &mut Findings,
    ) {
        let commit = self.commit;
        let mut files = BTreeSet::new();
        package_files(before, packages, &mut files);
        package_files(after, packages, &mut files);
        let paths: BTreeSet<&String> = before
            .files
            .keys()
            .chain(after.files.keys())
            .filter(|p| {
                super::policy::canonical(p)
                    && (before.files.get(*p) != after.files.get(*p)
                        || before.executable.contains(*p) != after.executable.contains(*p))
            })
            .collect();
        for path in paths {
            if files.contains(path.as_str()) {
                continue; // compared through the ASTs (and added/removed packages above)
            }
            let rebuild = path == crate::rebuild::FILE;
            let glyphs = path.starts_with("versions/") && path.ends_with("/glyphs.yaml");
            if !rebuild && !glyphs {
                self.error(
                    f,
                    "CHG-02",
                    format!("{commit}: migration cannot change {path}"),
                );
                continue;
            }
            if before.files.contains_key(path)
                && after.files.contains_key(path)
                && before.executable.contains(path) != after.executable.contains(path)
            {
                // The values may be kept, but the file is changed (CHG-09).
                self.error(
                    f,
                    "CHG-09",
                    format!("{commit}: migration changes the file mode of {path}"),
                );
            }
            if before.files.get(path) == after.files.get(path) {
                continue;
            }
            let (Some(old), Some(new)) = (before.documents.get(path), after.documents.get(path))
            else {
                if before.files.contains_key(path) && after.files.contains_key(path) {
                    f.incomplete.insert(CH);
                    f.note(
                        CH,
                        Class::Undetermined,
                        "CHG-09",
                        self.common(),
                        format!("cannot inspect changed YAML {path}"),
                        self.at,
                        "",
                    );
                } else {
                    let what = if after.files.contains_key(path) {
                        "adds"
                    } else {
                        "removes"
                    };
                    self.error(f, "CHG-09", format!("{commit}: migration {what} {path}"));
                }
                continue;
            };
            if without_version(old) != without_version(new) {
                self.error(
                    f,
                    "CHG-09",
                    format!(
                        "{commit}: migration changes values of {path} other than schemaVersion"
                    ),
                );
            }
            let (from, to) = (&old["schemaVersion"], &new["schemaVersion"]);
            let permitted = from == to || (rebuild && from == REBUILD_V1 && to == REBUILD_V2);
            if !permitted {
                self.error(
                    f,
                    "CHG-09",
                    format!("{commit}: migration cannot change the schemaVersion of {path} from {from} to {to}"),
                );
            }
        }
    }

    /// CORE-05: the files after the migration are of one combination of the
    /// table. An intermediate commit that fits none is a violation even when a
    /// later commit completes the move.
    fn migration_combination(&self, after: &Snapshot, f: &mut Findings) {
        let Some(history) = &after.history else {
            return;
        };
        match crate::repository::versions(&after.directory, history) {
            Ok(versions) => {
                if let Some(why) = versions.misfit() {
                    self.error(
                        f,
                        "CHG-09",
                        format!("{}: after the migration, {why}", self.commit),
                    );
                }
            }
            Err(why) => {
                f.incomplete.insert(CH);
                f.note(
                    CH,
                    Class::Undetermined,
                    "CHG-09",
                    self.common(),
                    format!("{}: {why}", self.commit),
                    self.at,
                    "",
                );
            }
        }
    }
}

fn join(versions: &BTreeSet<&str>) -> String {
    versions.iter().copied().collect::<Vec<_>>().join(", ")
}

impl Snapshot<'_> {
    /// What a Markdown document of the package of revision `id` holds that
    /// the mapping table does not allow: a ruby tag, headings included, or
    /// with `no_links` a `lojref:` or `lojxref:` link. The documents are those of its
    /// `law.yaml`, resolved as the package check resolves them; it is asked
    /// only of a package whose AST was built, so each can be read.
    fn unmapped_notation(&self, id: &str, no_links: bool) -> Result<Option<&'static str>, String> {
        let manifest = self.directory.join(format!("versions/{id}/law.yaml"));
        let law = self
            .documents
            .get(&format!("versions/{id}/law.yaml"))
            .ok_or("law.yaml is not readable")?;
        let mut paths = crate::common::documents::DocumentPaths::new(&manifest)
            .map_err(|e| format!("package paths cannot be resolved: {e}"))?;
        for document in crate::repository::history::list(&law["documents"]) {
            let name = document["path"].as_str().ok_or("document without a path")?;
            let path = paths.resolve(name).map_err(|e| e.message)?;
            let bytes = crate::common::read_limited(&path).map_err(|e| format!("{name}: {e}"))?;
            let text = crate::common::strict_text(bytes).map_err(|e| format!("{name}: {e}"))?;
            if no_links && crate::v1alpha2::marks::has_reference_link(&text) {
                return Ok(Some("lojref: or lojxref: link"));
            }
            if crate::v1alpha2::ruby::has_ruby_tag(&text) {
                return Ok(Some("ruby tag"));
            }
        }
        Ok(None)
    }
}

#[cfg(test)]
mod tests;
