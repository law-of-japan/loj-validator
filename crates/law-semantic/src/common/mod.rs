//! Shared infrastructure for the next specification (`loj/v1alpha2`, `loj/v1alpha3` and the
//! `loj-history`, `loj-glyphs`, `loj-registry`, `loj-rebuild` kinds):
//! strict byte and YAML loading (CORE-03), and the check report
//! (`schemas/common/v1alpha2/report.schema.json` for loj/v1alpha3 packages,
//! `schemas/common/v1alpha1/report.schema.json` otherwise).
//!
//! `budget`, `markdown`, `number` and the YAML reader are also used by
//! the loj/v1alpha1 pipeline, which has the same rules for them.
pub(crate) mod budget;
pub(crate) mod combination;
pub(crate) mod documents;
pub mod findings;
pub(crate) mod markdown;
pub(crate) mod number;
pub mod report;
pub(crate) mod structure;
pub mod time;
pub mod yaml;

pub use report::{Check, Class, Diagnostic, Report, ResultValue};

/// loj-spec commit of the vendored next specification.
pub const SPEC_COMMIT: &str = "08be65d3149579dc759adcec4cdea94bf5794782";
/// Rule namespace of the common requirements.
pub const COMMON: &str = "common/v1alpha1";
/// Per-file read limit; larger inputs are reported as incomplete.
pub const MAX_FILE_BYTES: u64 = 16 * 1024 * 1024;

/// RID-04 registration-space input syntax.
#[must_use]
pub fn valid_registration_space(space: &str) -> bool {
    space.as_bytes().first().is_some_and(u8::is_ascii_lowercase)
        && space
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// Why strict text decoding failed (BASIC-02 / CORE-03 bytes).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BytesError {
    Empty,
    Utf8,
    Bom,
    Nul,
    BareCr,
}

impl std::fmt::Display for BytesError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            BytesError::Empty => "empty file",
            BytesError::Utf8 => "invalid UTF-8",
            BytesError::Bom => "byte order mark",
            BytesError::Nul => "NUL character",
            BytesError::BareCr => "bare CR line ending",
        })
    }
}

/// Decode strict UTF-8 without BOM, NUL or bare CR. The text is never normalized.
///
/// # Errors
///
/// The bytes are empty, are not UTF-8, start with a byte order mark, or
/// contain a NUL or a CR that is not followed by LF.
pub fn strict_text(bytes: Vec<u8>) -> Result<String, BytesError> {
    if bytes.is_empty() {
        return Err(BytesError::Empty);
    }
    let text = String::from_utf8(bytes).map_err(|_| BytesError::Utf8)?;
    if text.starts_with('\u{feff}') {
        return Err(BytesError::Bom);
    }
    if text.contains('\0') {
        return Err(BytesError::Nul);
    }
    let b = text.as_bytes();
    if b.iter()
        .enumerate()
        .any(|(i, c)| *c == b'\r' && b.get(i + 1) != Some(&b'\n'))
    {
        return Err(BytesError::BareCr);
    }
    Ok(text)
}

/// Why a file could not be read. Each of these leaves a check incomplete:
/// none says anything about the content of the file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReadError {
    /// The file system refused (missing, no permission, …).
    Io(String),
    /// The path names something that is not a regular file.
    NotRegularFile,
    /// The file is larger than [`MAX_FILE_BYTES`].
    TooLarge,
}

impl std::fmt::Display for ReadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ReadError::Io(e) => f.write_str(e),
            ReadError::NotRegularFile => f.write_str("not a regular file"),
            ReadError::TooLarge => f.write_str("file exceeds the 16 MiB implementation limit"),
        }
    }
}

impl std::error::Error for ReadError {}

impl std::error::Error for BytesError {}

/// Outcome of reading one YAML file of a kind.
pub enum Loaded {
    /// Parsed document and its source text.
    Ok(serde_json::Value, String),
    /// The file is missing or unreadable (incomplete).
    Unreadable(String),
    /// Bytes or YAML data model violation (the kind's format rule).
    Invalid(String),
}

/// Read a YAML file under CORE-03.
#[must_use]
pub fn load_yaml(path: &std::path::Path) -> Loaded {
    let bytes = match read_limited(path) {
        Ok(b) => b,
        Err(e) => return Loaded::Unreadable(e.to_string()),
    };
    parse_yaml_bytes(bytes)
}

pub(crate) fn parse_yaml_bytes(bytes: Vec<u8>) -> Loaded {
    let text = match strict_text(bytes) {
        Ok(t) => t,
        Err(e) => return Loaded::Invalid(e.to_string()),
    };
    match yaml::parse(&text) {
        Ok(v) if v.is_object() => Loaded::Ok(v, text),
        Ok(_) => Loaded::Invalid("top level must be a mapping".into()),
        Err(e) => Loaded::Invalid(e),
    }
}

/// Read a regular file, refusing anything over [`MAX_FILE_BYTES`].
///
/// # Errors
///
/// The path cannot be read, is not a regular file, or the file is larger
/// than the limit. None of these says anything about the content: the
/// check that needed the file is incomplete.
pub fn read_limited(path: &std::path::Path) -> Result<Vec<u8>, ReadError> {
    use std::io::Read;
    let io = |e: std::io::Error| ReadError::Io(e.to_string());
    let meta = std::fs::metadata(path).map_err(io)?;
    if !meta.is_file() {
        return Err(ReadError::NotRegularFile);
    }
    if meta.len() > MAX_FILE_BYTES {
        return Err(ReadError::TooLarge);
    }
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .and_then(|f| f.take(MAX_FILE_BYTES + 1).read_to_end(&mut bytes))
        .map_err(io)?;
    if bytes.len() as u64 > MAX_FILE_BYTES {
        return Err(ReadError::TooLarge);
    }
    Ok(bytes)
}

/// Compile one of the vendored JSON Schemas with `format` assertions enabled.
/// `resources` maps `$id` URIs of referenced schemas to their text.
#[must_use]
pub fn validator(schema: &str, resources: &[&str]) -> jsonschema::Validator {
    struct Embedded(std::collections::HashMap<String, serde_json::Value>);
    impl jsonschema::Retrieve for Embedded {
        fn retrieve(
            &self,
            uri: &jsonschema::Uri<String>,
        ) -> Result<serde_json::Value, Box<dyn std::error::Error + Send + Sync>> {
            self.0
                .get(uri.as_str())
                .cloned()
                .ok_or_else(|| format!("schema not vendored: {}", uri.as_str()).into())
        }
    }
    let schema: serde_json::Value = serde_json::from_str(schema).expect("embedded schema");
    let mut map = std::collections::HashMap::new();
    for r in resources {
        let v: serde_json::Value = serde_json::from_str(r).expect("embedded schema");
        let id = v["$id"].as_str().expect("schema $id").to_owned();
        map.insert(id, v);
    }
    jsonschema::options()
        .should_validate_formats(true)
        .with_retriever(Embedded(map))
        .build(&schema)
        .expect("embedded schema")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn strict_text_rejects_each_byte_violation() {
        assert_eq!(strict_text(vec![]), Err(BytesError::Empty));
        assert_eq!(strict_text(vec![0xff]), Err(BytesError::Utf8));
        assert_eq!(strict_text(b"\xef\xbb\xbfa".to_vec()), Err(BytesError::Bom));
        assert_eq!(strict_text(b"a\0".to_vec()), Err(BytesError::Nul));
        assert_eq!(strict_text(b"a\rb".to_vec()), Err(BytesError::BareCr));
        assert_eq!(strict_text(b"a\r\n".to_vec()).unwrap(), "a\r\n");
        // CJK compatibility ideographs survive untouched (CHAR-01).
        let s = "\u{fa51}\u{fa19}";
        assert_eq!(strict_text(s.as_bytes().to_vec()).unwrap(), s);
    }

    #[test]
    fn reading_fails_with_a_kind_and_the_text_of_the_report() {
        let dir = std::env::temp_dir().join(format!("loj-read-limited-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("a.yaml");
        std::fs::write(&file, b"a: 1\n").unwrap();
        assert_eq!(read_limited(&file), Ok(b"a: 1\n".to_vec()));
        assert_eq!(read_limited(&dir), Err(ReadError::NotRegularFile));
        assert!(matches!(
            read_limited(&dir.join("missing.yaml")),
            Err(ReadError::Io(_))
        ));
        // Exactly the limit is read; one byte more is refused before reading.
        let big = dir.join("big.yaml");
        let f = std::fs::File::create(&big).unwrap();
        f.set_len(MAX_FILE_BYTES).unwrap();
        assert_eq!(
            read_limited(&big).map(|b| b.len() as u64),
            Ok(MAX_FILE_BYTES)
        );
        f.set_len(MAX_FILE_BYTES + 1).unwrap();
        assert_eq!(read_limited(&big), Err(ReadError::TooLarge));
        drop(f);
        assert_eq!(ReadError::NotRegularFile.to_string(), "not a regular file");
        assert_eq!(
            ReadError::TooLarge.to_string(),
            "file exceeds the 16 MiB implementation limit"
        );
        assert_eq!(ReadError::Io("denied".into()).to_string(), "denied");
        // An unreadable file is not a finding about its content.
        assert!(matches!(load_yaml(&dir), Loaded::Unreadable(e) if e == "not a regular file"));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
