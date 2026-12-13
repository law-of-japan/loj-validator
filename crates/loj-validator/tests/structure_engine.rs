//! `STRUCTURE_ENGINE` names the structure engine in the JSON output, as the
//! basis for reproducing a result. It must name the schematter-lib version
//! that is actually built, which `Cargo.lock` records (CI builds `--locked`).

/// The versions of `package` in a `Cargo.lock`.
fn locked_versions(lock: &str, package: &str) -> Vec<String> {
    let name = format!("name = \"{package}\"");
    lock.split("[[package]]")
        .filter(|entry| entry.lines().any(|line| line.trim() == name))
        .filter_map(|entry| {
            entry.lines().find_map(|line| {
                line.trim()
                    .strip_prefix("version = \"")
                    .and_then(|rest| rest.strip_suffix('"'))
                    .map(str::to_owned)
            })
        })
        .collect()
}

#[test]
fn structure_engine_names_the_locked_schematter_lib() {
    let lock = include_str!("../../../Cargo.lock");
    let versions = locked_versions(lock, "schematter-lib");
    assert_eq!(
        versions.len(),
        1,
        "one schematter-lib in Cargo.lock: {versions:?}"
    );
    assert_eq!(
        loj_validator::STRUCTURE_ENGINE,
        format!("schematter-lib {}", versions[0])
    );
}

#[test]
fn locked_versions_reads_only_the_named_package() {
    let lock = "version = 4\n\n[[package]]\nname = \"a\"\nversion = \"1.0.0\"\n\n\
                [[package]]\nname = \"schematter-lib\"\nversion = \"0.2.0\"\n\
                dependencies = [\n \"a\",\n]\n\n[[package]]\nname = \"schematter-lib-x\"\nversion = \"9.0.0\"\n";
    assert_eq!(locked_versions(lock, "schematter-lib"), ["0.2.0"]);
    assert_eq!(locked_versions(lock, "a"), ["1.0.0"]);
    assert!(locked_versions(lock, "b").is_empty());
}
