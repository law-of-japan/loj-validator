# Next specification implementation (loj/v1alpha2 to loj/v1alpha5 and the new kinds)

Target: loj-spec commit `f9d5057b491d63e1fe183948a6223034ce1cf8ef`, vendored as
`spec`, `schemas`, `conformance`, `grammar` and `LICENSE` in `vendor/loj-spec` with `COMMIT` and
`SHA256SUMS.json`. The v1alpha1 fixtures of `b704631` stay unchanged in
`vendor/loj-spec-v1alpha1`; the v1alpha1 and legacy pipelines are unchanged.

## Modules (`crates/law-semantic/src`)

| Module | Checks | Requirements |
|---|---|---|
| `common` | strict bytes, CORE-03 YAML, report, TimePoint arithmetic, schema-error mapping, version combinations | CORE-03, CORE-05, VAL-04, VAL-07, TIME-02/03 |
| `v1alpha2` | L0, L1 of one `loj/v1alpha2` to `loj/v1alpha5` version package (built on the v1alpha1 pipeline) | BASIC, MAN, MD, HEAD, NUM, DIR, DISP, AST, SRC, ID, REF, PARA, TABLE, PRE, TOC, AMEND |
| `v1alpha2/{marks,l2}` | L1 reserved scheme and opt-in L2 for one package of `loj/v1alpha3` or later | AST-01, REF-02..08 |
| `v1alpha2/ruby` | L1 ruby tags and `rubies` of one package of `loj/v1alpha4` or later | RUBY-01, RUBY-02 |
| `v1alpha2/{directives,syntax}` | L1 figure markers and `Figure` nodes of one package of `loj/v1alpha4` or later; deleted items and unnumbered divisions of `loj/v1alpha5` | FIG-01, FIG-02, DISP-02, HEAD-06 |
| `repository` | L0/L1 of every version, L3 `historyStructure`, L3 `evidence` | HIST, REV, TIME, TYPE, GLYPH |
| `registry` | registry check of `loj-registry/v1alpha1`, `v1alpha2` and `v1alpha3` Records; Record resolution | REG, RID |
| `xref` | L4 `relationResolution`, `relationConsistency`, `timeConsistency`, `displayConsistency`, `clauseReference` | XREF-01..06, CLREF-01..03 |
| `rebuild` | rebuild report check | REBR |
| `change` | commit range traversal, snapshot acquisition (`change/snapshots`), declarations and snapshot comparisons (`change/policy`) | CHG-02..04, CHG-06..09 |
| `fixref` | Record, fixed and Revision references; structured conversion | FIXREF-02..07 |
| `checks` | input kinds and dispatch (`Input`, `run`, `run_with_space`) | |

Explicit L4/clauseReference (rows 11, 13, 14 and 15) reports under the common version
of the referring Record. REF-09/10
share CommonMark projection and code-point offsets with L2. XREF-04 and
CLREF-01..03 resolve each mark through the registry (by the Record's `id`
only, VAL-03), explicit revision or maximal active ancestors at the source
date, then the target L1 tree. A target Record that fits no combination, or
whose history manifest is unprocessable, makes a mark that reads its history
`unprocessable` (its reason is that Record's `CORE-05` or `HIST-01`
diagnostic); so does a candidate package whose version is not the `loj`
version of the referring Record's row, that of its own packages (one `CORE-05` error per package). A mark that
stops at the registry, or names another Record without revision and node, is
`resolved` without reading the target. Later losses before the next source
revision only warn; a later revision whose text is absent, overlaps a gap, or
whose package is missing, unprocessable or fails L1 is a CLREF-03
`undetermined` note that VAL-04 does not count (code
`<common version>/clref-03/later-revision`). Directory inputs have no known snapshots.
All packages in this check share one 128 MiB read budget.
Bare L4 keeps its published categories. Bare L3 also keeps its published categories.

Explicit L3/sourceMatch (rows 13, 14 and 15) checks COLL-01 and SRCM-01. Node text comes
from the L1 tree and excludes children. Only CRLF folds to LF. Differences
strip the longest common prefix and then suffix in code points. Reports
group nodes by revision and count matches and human confirmations separately.
Rubies are compared only on a node whose `text` was judged equal: each recorded
ruby takes the first unused transcribed one with the same position and base,
both read after CRLF folding and after supplied characters were taken in, and
every ruby that differs or has no partner is one `field: ruby` difference.
A `Figure` is compared although it has no text: its result comes from the
artifacts and the `verification` of its entry alone, never `match`. A
transcription on it is one COLL-01 error per figure and is not read.
TYPE-03 binds each digest to its own Source before any read. The local store
is artifacts/<hex>.bin. Only --artifact-base enables an HTTPS fallback via
curl with a caller-supplied directory, no redirects, no metadata URLs, and a
20 second timeout per request. Only HTTP 2xx bodies are accepted. The curl
process inherits only PATH and SystemRoot. Packages, notes, collation and artifact bytes
share 128 MiB with 16 MiB per file. Registry and history loading retain their
separate limits. The check never claims authenticity or transcription independence.

### Dependencies across checks

The repository checker loads history and packages. It passes history, ASTs and
its findings accumulator to the rebuild checker, which loads the rebuild
document and checks it against those inputs. Both sets of findings belong to
one repository report. The registry loader and its Record resolution are
reused by xref (which loads repository histories) and fixref (which reads a
commit snapshot). Each caller constructs the report for its own checks.

Fixref and the change range walker need the same exported tree but differ in
when they need ASTs. `change/snapshots` owns acquisition and lazy construction,
while the range walker chooses commits and the policy decides which revisions
must keep their ASTs. These boundaries fit within law-semantic. The other
checks already consume the relevant loaded inputs or resolution operations,
so this migration introduces no further shared layer.

## Results

- Each check (L3/L4: category) is judged independently (VAL-02). Unknown
  `schemaVersion`s and unreadable inputs are `incomplete`, never `fail` or `pass`.
- A schema error is reported under the rule its schema location names: common types
  (`TYPE-0x`, `TIME-01`, `TYPE-05` for `claimRule`), `REV-01` for revision IDs, the
  kind's specific rule where a field belongs to one (e.g. `REG-03` for number claims,
  `GLYPH-05` for note content, `REBR-02` for legacy hashes), otherwise the kind's `-01`.
- Results aggregate violations first, then unprocessable input or `undetermined`,
  then pass. Warnings and pending findings do not change the result. Only the
  warning-only HIST-06/12 order comparisons exclude `undetermined` from aggregation.
- JSON always includes `target.repository` and `target.commit`. Directory inputs
  have no immutable commit binding: `commit` is the empty string, and their reports
  must not be used to claim conformance of an identified record version. Bundle
  change/reference results include the resolved commit when available.
- L3/L4 retain each input Record's report in the Rust `Report.records` API.
  `--record ID` emits one of these reports; omission emits the aggregate. The
  single-target report schema has no extra top-level `records` property. Selected
  reports judge only that Record, including required counterparts, not unrelated
  input failures. Duplicate or malformed Record identities make the input set
  unprocessable; no overwritten Record is silently skipped. Byte spans use `location.path/start/end`;
  YAML semantic findings use the extension `location.file/pointer`, without
  fabricated byte positions.
- Glyph notes of a version whose package fails L1 are not judged: `evidence` is
  `incomplete` (GLYPH-11).
- GLYPH-05: an `illegible` note (or number-claim glyph) with `basis: otherSource`
  must cite two or more distinct Sources of its file: one of kind `promulgation` or
  `officialCorrection`, and another not of kind `egov` or `index`. A Source that is
  not in the file counts for neither (TYPE-03 reports it). Which locator shows the
  illegible place, and whether the other Source is an original, are left to L3
  source comparison.
- HIST-05: every complete or partial staged-enactment package, including an
  intervening amendment, is checked as supplied, with provisions awaiting
  commencement included. Partial packages declare missing scopes in `gaps`.
  Establishing that only those scopes are missing and that every amendment
  is reflected requires comparison with the promulgated sources. The validator
  does not generate the date-specific views governed by VIEW-02.
- L4 `notFetched` references make the category `incomplete`, never `fail`.
- Registration space is explicit input (`run_with_space`, `--registration-space`).
  There is no implicit `loj` and `space.yaml` is ignored. Omitted-space RecordRefs
  still resolve locally without this context; explicit-space resolution and string
  conversion are undetermined when context is missing. Another explicit space is
  not fetched, except REG-02 replacedBy, which must resolve in the same registry.
- Git inputs use the `git` command; blobs are read raw so byte positions hold.
  The change and reference checks need `git` 2.32 or later on `PATH` (for `GIT_CONFIG_GLOBAL`); CI uses the
  runners' git. Without git, those checks are `incomplete` with a "git is not
  available" diagnostic. Only `refs/heads/*` is fetched from a bundle, so tags and
  other refs are not resolvable.
- A git command that fails after the bundle is open (timeout, output cap, any exit
  status other than the "absent" status 1) is never reported as a finding about the
  data. The change check ends as `incomplete` at the first such failure, with a
  "git failed" (or timeout/output) diagnostic; a reference is `notFetched` with that
  reason. A tree refused for its content is noted for that commit only. A commit
  whose message is not UTF-8 is a CHG-03 error, and its trees are not compared
  (its change kind is unknown, as with a missing `LoJ-Change`). These
  reports, like the one for a base or head missing from the bundle, carry
  `target.repository`.
- The change check covers the commits of `base..head`, each parent before its
  children (`git rev-list --topo-order --reverse`), each compared with its parent. Without `base` (CLI: no `--base`; conformance: an
  input without `base`, common-059..064) it covers every commit reachable from
  `head` (`git rev-list <head>`), from the commits without a parent on. A commit
  without a parent is compared with no record before it and must declare
  `revisionAdd` for law inputs or `metadata` for registry inputs, including a README-only root.
  The CLI selects the layout with `--repository-kind` (default `law`).
  A law root may create all of history.yaml and rebuild.yaml. AST equality is
  satisfied when there are no versions to compare. An incorrect root declaration raises CHG-03 (CHG-06 for a
  tree read by common/v1alpha3) and skips CHG-02 and CHG-04
  (the file mode included). A history with two or more roots joins them in a merge
  commit, which is a CHG-03 (CHG-06) error; each root is checked as a first commit.
  With a legacy boundary (CLI: `--legacy-boundary`; conformance: `legacyBoundary`,
  common-065..069), the range is `git rev-list <head> ^<base> ^<boundary>`: the
  boundary and its ancestors are legacy commits, never checked or reported, and a
  `base` among them checks from the first commit on. A canonical commit whose one
  parent is a legacy commit (`merge-base --is-ancestor` against the boundary, for
  parents outside the list) is a first commit, compared with no record, never with
  the boundary's tree. A branch merged in from another parent stays canonical unless
  it is reached from the boundary. A boundary not in the bundle, equal to `head`,
  not an ancestor of `head`, or given for a registry fails CHG-03 once, at
  `legacy boundary`, without any commit being checked. The boundary is never
  inferred from files or trailers.
  A snapshot is dropped from memory after the last commit compared with it.
  At most 10,000 commits are checked: `rev-list` lists at most one more
  (`--max-count`), and with more the check is incomplete ("more than 10000 commits
  to check", CHG-02 undetermined) before any commit is checked. This bounds the
  list printed and kept, not git's walk: `--topo-order` walks the whole range
  before it lists any commit, which only the 120 s command timeout bounds. The
  check as a whole runs for at most 3600 s, measured before each commit: past it,
  the check stops there as incomplete ("the change check ran longer than 3600 s")
  and keeps the findings made so far. The result is then `incomplete`, unless an
  error was already found: that violation holds whatever the unchecked commits
  hold, so the result is `fail` (fail > incomplete) with the undetermined note
  beside it. The commit being checked when the time passes finishes first, so the
  check can run past 3600 s by the time of one commit: reading its message and
  exporting the trees of the commit and its parent, each a git command or export
  with its own 120 s deadline (at most about 6 minutes), plus building and
  comparing the ASTs. Cancellation also stops the check between commits.
- A bundle is untrusted. git runs isolated from the caller's environment, user and
  system configuration and hooks. Automatic maintenance and GC are disabled so
  fetch cannot leave background repacking racing the object-store check. Git uses
  `fsckObjects`, a 120 s timeout per command and
  a cap on kept output. Bundle files over 1 GiB are refused. Before fetch, the
  most bytes the fetch can write under `objects/` are computed from the bundle
  header and the pack header, and a bundle whose bound exceeds a separate 1 GiB
  limit is refused as incomplete before git writes anything. git imports a
  bundle with `index-pack --fix-thin --stdin` at any object count: the pack is
  stored as it is (an empty repository has no bases to complete a thin pack
  with), and objects are inflated and deltas resolved only in memory, so the
  bound is the pack's bytes plus 52 bytes of index and reverse index per
  declared object, plus 8 KiB. A pack whose content differs from its declared
  count is refused by index-pack. The bound relies on this import path; a git
  that stored a bundle otherwise would fail the test
  `compressible_and_delta_packs_never_expand_on_disk`, and its store would still
  be refused by the post-fetch check. After fetch, the
  stored file bytes under `objects/` (packs, indexes and loose objects) are
  checked against the same 1 GiB limit, with its own 120 s traversal deadline
  starting after fetch (in addition to the per-command timeout).
  Each regular-file path is counted, including hardlink aliases. Unreadable or
  non-regular entries stop the check as incomplete. The exported tree is
  checked before anything is written: safe, portable, case-distinct names, regular
  files only, 16 MiB per file, 128 MiB and 100,000 files in all. The change
  check and fixed-reference resolution export only the canonical data files of
  the repository layout (CHG-01). The size limits bound what is read, so they
  count only those files; the name, entry-mode, case-collision and 100,000-file
  checks still cover the whole tree. A symbolic link or a submodule anywhere
  leaves a fixed reference not fetched; the change check lists those in the
  canonical data and judges them by their mode (CHG-02).
  Export reads the checked object IDs with one `git cat-file --batch` process,
  keeps at most 128 MiB of blob data plus batch headers in memory, verifies its
  response sizes, and shares a 120 s deadline across tree listing,
  validation, blob retrieval and file writes. The deadline is checked between
  filesystem operations; a blocked filesystem call cannot be interrupted.
- Known limit: the object-store bound counts file bytes, not allocated
  filesystem blocks, and does not cover the refs fetch writes (one small file
  per branch in the bundle header, which the 1 GiB bundle size bounds). Memory
  that index-pack uses to inflate objects has no limit of its own beyond the
  120 s timeout.
- On Unix, git starts in a dedicated process group; timeout kills that group,
  including descendants retaining pipes after the direct child exits. The pinned
  Unix-only `nix` dependency supplies safe signal APIs. On Windows, only the
  direct child is killed; inherited-pipe waits still have a deadline.
- `Bundle::Drop` removes its private `loj-bundle-*` and `loj-tree-*` temporary
  directories on normal return and panic unwinding (best effort if removal fails).
  The Unix next-spec CLI registers SIGINT/SIGTERM through pinned `signal-hook`
  and passes an atomic flag in a thread-local cancellation scope. Git checks it
  before spawning and at intervals of at most 50 ms while waiting. The owning thread kills
  the group before reaping its leader (preventing PID reuse), then returns through
  normal Drop cleanup. Cancellation wins over timeout when both are observed.
  Subsequent git calls in that scope cannot start. Nested scopes restore the
  previous flag, including on unwind; other threads do not inherit the flag.
  Other work polls the same flag at checkpoints in loops that grow with the
  input: per document, Revision, Record file, repository, exported file, commit
  and reference, and per Markdown token and tree node. A single YAML or
  CommonMark parse, a single hash and a blocked filesystem call are not
  interrupted and finish before the next checkpoint. A check that observes
  cancellation leaves its loop and returns through normal Drop cleanup; there
  is no unwinding. Because the loops stop early, the public entry points
  (`checks::run`, `checks::run_with_space`, `v1alpha2::check` and the `fixref`
  checks) check the flag once more before returning: when it is set, every
  selected result (and every Record report) is `incomplete`, partial
  diagnostics, references, resolutions and ASTs are discarded, and one
  undetermined VAL-04 diagnostic remains. Outside a scope checkpoints never
  cancel, so results are unchanged. A flag set after the last checkpoint but
  before that final check also cancels the report, even if every check had
  completed. A cancelled `--ast` run writes no AST.
  After execute returns, the CLI checks the flag once: cancellation produces
  exit 3 and a JSON error with kind `incomplete`; later signals do not change
  the result. Registrations remain until exit, so repeated signals cannot
  interrupt cleanup or output. Windows, legacy and v1alpha1 are unchanged.
  This interruption boundary precedes publication of any validation report:
  a cancelled invocation reports interruption even if it has already found a
  violation. The usual fail-over-incomplete aggregation applies to completed
  validation reports, not to this CLI interruption error. Signal registration
  failure also returns 3 because the environment could not support a safely
  interruptible check; it is neither an input violation nor an argument error.
  Abort, SIGKILL and host failure can still bypass Drop and leave files behind.
  No global signal handler or automatic stale-directory sweep is installed
  by the library. Use a dedicated temporary volume/directory for untrusted checks
  and reclaim it after all validator and child processes have stopped. Do not
  delete matching directories that may belong to a live check.

## CLI

```text
loj-validator check PATH [--level L0|L1|L2|L3|L4]... [--category NAME]... [--check NAME]...
                         [--format json|text] [--ast FILE] [--registration-space SPACE] [--record ID]
loj-validator check --registry DIR --repository DIR... [--category NAME]...
loj-validator check BUNDLE [--repository-kind law|registry] [--base COMMIT] --head COMMIT
                           [--legacy-boundary COMMIT]
loj-validator check BUNDLE --registry DIR --reference REF
```

Package reports for `loj/v1alpha3` use `schemas/common/v1alpha2/report.schema.json`
(CORE-05 rows 3 and 5), those for `loj/v1alpha4` that of common/v1alpha3 and those for
`loj/v1alpha5` that of common/v1alpha4. Rows 1 and 4 retain `common/v1alpha1`.
`law.yaml` and directories now default to the next specification; v1alpha1 is selected
with `--profile v1alpha1`. Exit codes: 0 pass, 1 fail, 2 usage/tool error, 3 incomplete
or nothing passed.

## Conformance runner (`tests/next_conformance.rs`)

- Every listed expected result and diagnostic must match; unspecified checks may
  have extra results. Success rejects errors of the case's own check/category,
  excluding unprocessable-input reasons. A successful case may expect incomplete.
  An expected AST matches exactly; no AST is required for an L0-only case.
- Diagnostics in either kind of case match `rule`, `schemaVersion` and `class`.
  When an expected diagnostic specifies `location`, its `path`, `start` and `end`
  must match; other diagnostic fields and additional diagnostics are allowed.
- Negative cases require all listed diagnostics; expected result values govern aggregation.
- `references` (CONF-04): every expected entry is reported with the same `target` and
  `result`, comparing split Record candidates as a set; extra references are allowed.
- `nodeReferences`: match each listed target and result, and from and revision when specified.
- `resolution`: exact.

| Suite | Normative | Passed | Informative (not counted) |
|---|---|---|---|
| loj/v1alpha2 | 232 | 232 | 1 (pkg-026, L2) |
| loj/v1alpha3 | 284 | 284 | 0 |
| loj/v1alpha4 | 89 | 89 | 0 |
| loj/v1alpha5 | 33 | 33 | 0 |
| common/v1alpha4 | 14 | 14 | 0 |
| common/v1alpha3 | 132 | 132 | 0 |
| common/v1alpha1 | 106 | 106 | 0 |
| loj-history/v1alpha1 | 68 | 68 | 0 |
| loj-history/v1alpha3 | 9 | 9 | 0 |
| loj-glyphs/v1alpha1 | 34 | 34 | 0 |
| loj-glyphs/v1alpha2 | 5 | 5 | 0 |
| loj-glyphs/v1alpha3 | 13 | 13 | 0 |
| loj-collation/v1alpha1 | 30 | 30 | 0 |
| loj-registry/v1alpha1 | 16 | 16 | 0 |
| loj-registry/v1alpha2 | 30 | 30 | 0 |
| loj-registry/v1alpha3 | 14 | 14 | 0 |
| loj-rebuild/v1alpha1 | 7 | 7 | 0 |
| loj-rebuild/v1alpha2 | 9 | 9 | 0 |

`loj/v1alpha3` shares the `loj/v1alpha2` pipeline. The manifest's `schemaVersion`
selects the schemas and is carried by every diagnostic and the AST. One difference
is DISP-01: an item display may be `第` and exactly one NUM-01 kanji
component (`第十一`), never digits, a branch or an empty rank. The number is compared
without `第`, and the display and text keep it. Paragraphs and subitems never take
this form, and each item is checked on its own, so ranked and plain items may be
mixed. XREF-05 reads the law number of either version.

For unreadable or unsupported declarations, `check_with_fallback` takes the
diagnostic version from the selected suite. Auto-detection in `check` retains
the v1alpha2 default. A recognized declaration always overrides the fallback.

In v1alpha3, a table marker makes the entire appendix structured. The builder
checks each source file for GFM tables after all files in the scope have been
read. Table and row IDs extend the appendix ID. Rows marked `role=header`
must form a prefix of each table. Cells have their own text for GLYPH-04 and
cannot be L2 targets. Appendix offsets concatenate only its own text.
TYPE-07 aligns the scope label with its nodes from v1alpha3 on
(`v1alpha2/syntax/scope.rs`). The label is split into parts at 及び, 並びに,
their older forms and 、; a later part that starts below an earlier part's
first unit is read within it (第三条第二項及び第三項). A part named by number
becomes node ID segments: the supplement (附則, any key), divisions (編章節款目,
which may omit the divisions above them), the article, paragraph, item and
subitems (イ, （１）, by depth below the item). A part starting at the article
or above is matched from the scope; one starting below it (第二項) may sit
under any parent. 第N条からM条まで and 乃至 name every article of the version
in that range, or the deleted range N:M; a two-article 及び label names its
deleted range when a node is that range. A part naming an appendix (別表…)
is undetermined whatever its nodes: an appended material has no number (its
ID carries the manifest key) and TYPE-07 does not compare the title
(`display`), as the specification requires (law-of-japan/loj-spec#260).
Each numbered part needs a node and each node needs a part,
or the scope fails. A single article inside a deleted
range node, a part that goes on by content after its number (第二条成人の日の項;
its node must still be below 第二条), a division with an article, ranges of
other units, captions, appendices (別表), the supplements of amending laws and
content descriptions are undetermined; a part named by content may name any
node. Each supplied ID is checked for existence first, and the label is
aligned only when all exist. The Scopes are those of the items in a revision's
`basis` and, from loj-history/v1alpha2 on, the `scope` and each `provisions` of its
conditions of application (HIST-07), compared with the package of the revision
that has the condition (TYPE-08). An empty or mistyped `provisions` is HIST-07.
From common/v1alpha3 on they are also the `gaps` and the `scope` of each `variances`
of the text (HIST-08); a numbered part of a gap also matches a `Figure` below its
node (`align_gap`), as a figure has no words of its own. Repositories under the
published common versions keep their results.
Whether a provision is a condition of application, and whether the survey was
complete, is not checked, as the specification says. Scope node diagnostics use
the common version of the combination: common/v1alpha3 or v1alpha4 for a v1alpha4 AST,
common/v1alpha4 for a v1alpha5 AST,
common/v1alpha2 for a v1alpha3 AST and common/v1alpha1 for a v1alpha2 AST.
From common/v1alpha3 on the label is read by its own rules (`ScopeRules::V3`):
quoted text is opaque, more joiners split parts, the words of an amending
instruction end the numbered part before them, and a later numbered run after
such an instruction is opaque. 附則 is opaque when the version has two or more
supplements, and so are the later parts read below it. A range label
(law-of-japan/loj-spec#465), including two whole articles joined by 及び in
order, is one part and matches its range node or the nodes of both ends. An
article inside a deleted range of the version, or a range that the version does
not have with such an end, is undetermined whatever the nodes; so is an item inside a
range of deleted items (DISP-02, loj/v1alpha5). A node
named by no part is not an error, and a label can report both an error and an
undetermined part. A part that does not start with a numbered run is opaque.

Since loj-spec 3539c27 the following rules are also checked:

- HEAD-05 (loj/v1alpha4 on): a heading marker `<!-- loj:heading kind=… number=… -->`
  gives the kind and number of the heading on the next line, which must follow
  after exactly one line terminator. A marker at the end of the file, before a
  line that is not a heading, or in an appendix is a violation.
- DISP-01 (loj/v1alpha4 on): `display-length` on a paragraph, item or subitem
  (1–99) reads a display number without a separator as its first N characters;
  paragraph 1 is never omitted. Earlier versions refuse the attribute.
- GLYPH-05 (loj-glyphs/v1alpha3): the evidence of a glyph read in another source
  gives each place a role; schema errors in those roles are GLYPH-05 and other
  errors in evidence entries TYPE-03.
- HIST-06/HIST-12 (loj-history/v1alpha2 on): month and year dates are ordered by
  their day intervals; a comparison of overlapping intervals is undetermined.
- CLREF-02 (XREF-08 until loj-spec 7d433b9): a clause reference without a
  revision takes its candidates by the six steps of CLREF-02.
- SRCM-01/COLL-01: nodes inside a gap are left out of the source match, and a
  node listed twice is reported once as `duplicateEntry`.
- CHG-02: collation records are dependent files of a version, and glyph notes
  must keep their positions relative to the text around a change (warning).

Since loj-spec 50909a6 the following rules are also checked:

- VAL-04: when a YAML file (`law.yaml` included) violates CORE-03, by its bytes or by
  the YAML data model (a syntax error, a duplicate key, several documents), its
  `schemaVersion` is read from its lines that start with `schemaVersion:`, without
  YAML (`common::schema_version_line`). Several such lines must give one value. Only a
  known version of the file's kind makes the violation a finding of that version;
  otherwise the file is unprocessable (`incomplete`) and the violation is not
  reported. So a file with a trailing comment on that line, one written as JSON and an
  empty one are unprocessable once they violate CORE-03. The version read also decides
  the combination of the Record and whether a registry is mixed. common/v1alpha1 and
  v1alpha2 do not say how to read such a file: one whose line gives a version is a
  violation of that version as before, and one whose version cannot be read belongs to
  neither, so a later common version decides. An unknown version is reported under the
  newest version of its kind among the rows of the newest common version processed
  (`loj/v1alpha5`, `loj-history/v1alpha3`, `loj-glyphs/v1alpha3`, `loj-registry/v1alpha3`,
  `loj-rebuild/v1alpha2`; `combination::newest`). For a package of a law repository whose
  other files fit a row, it is the newest `loj` version of that row's common version
  (`loj/v1alpha4` with `loj-history/v1alpha2`). So is a missing `law.yaml`
  (BASIC-01) and a missing `glyphs.yaml` that `glyphNotes` names by the revision's own
  path (GLYPH-01, L3 evidence incomplete).
- VAL-04 (common/v1alpha3 on): L0..L2 of a law repository cover every `complete` or
  `partial` revision. One whose `law.yaml` is missing, or is a path the checker does
  not read (a link, a directory), is unprocessable at each of these levels for a
  BASIC-01 reason (of the version above), so
  the level is `fail` if another package fails it and `incomplete` otherwise. So is an
  element of `revisions` that does not tell whether it has a package or where: it is no
  mapping, its `text.status` is missing or unknown, or it has text and no well-formed
  `id` (no path is made from it, even if such a directory exists). That reason is
  HIST-01 in the version of the manifest. The `status` of a revision (retracted, merged,
  split) does not matter. L2 leaves out the packages without a mark. HIST-08
  stays a violation of the history structure. A Record that fits no row is treated the
  same way. The published common versions (rows 1, 3, 4 and 5) do not decide this
  (DDR-016): there such a revision, or one with a malformed ID, is still left out of L0/L1, and L2 of a repository
  is still `notApplicable`. A Record whose only packages are missing has no `loj`
  version; it fits row 11 or 13 by its history manifest and is judged by them (CORE-05).
- VAL-04 (common/v1alpha3 on): when `history.yaml` gives no list of revisions (it is
  missing or unreadable, has an unknown `schemaVersion`, violates CORE-03, or its
  `revisions` is missing, no array or empty), L0..L2 are unprocessable for a HIST-01 reason,
  never `notApplicable`. The reason carries the version read, else loj-history/v1alpha2;
  the violation itself belongs to the history structure. `versions/` is not searched.
  Without packages the combination comes from the history version and the rebuild
  report: with loj-rebuild/v1alpha1 only rows 1 and 4 fit, whose published common
  version keeps the earlier `notApplicable`. A directory with `versions/` and neither
  `history.yaml`, `records/` nor `law.yaml` is taken for such a repository.
- VAL-04 (common/v1alpha3 on): the diagnostics of a package in a law repository carry its
  `revision`, and their `path` is relative to the directory of `law.yaml` (SRC-01), as
  for one package. HIST-01 reasons carry none. Reports of the published combinations,
  whose schemas have no `revision`, keep the path in the repository
  (`versions/<revision_id>/...`). An L3 report that includes diagnostics of packages
  follows the same rule.
- HIST-08 and the glyph notes: nothing is looked up at a path made from a malformed
  revision ID, which could lead out of the repository. Notes that such a revision names
  by its own path are unread (GLYPH-01, L3 evidence incomplete).
- HIST-08: that missing `glyphs.yaml` is also a violation of the history manifest in
  loj-history/v1alpha2. The text of loj-history/v1alpha1 does not say whether it is one
  and no case fixes it (DDR-021), so there HIST-08 is `undetermined` and the history
  structure is incomplete: neither a violation the text does not state nor a pass.
- REG-02 (loj-registry/v1alpha3): a `replacedBy` that ends, through merged Records, at
  an `id` no Record has is `undetermined` while the `id` of some Record file cannot be
  read (an unprocessable file, or one that violates CORE-03), whatever its file name.
  Another registration space, and a Record that was read but does not resolve (split,
  withdrawn), stay violations.
- MAN-03 (loj/v1alpha4): a main provision or supplement in the paragraph form split
  over two or more files is MAN-03 instead of PARA-03/HEAD-03; mixing the forms stays
  PARA-03/HEAD-03.
- REG-01/RID-01 (loj-registry/v1alpha3): a Record file name must equal its `id`
  (REG-01); a file stem that differs from the id other than by case also claims its
  own name, so another Record whose id is that name in any case is a RID-01
  collision.
- COLL-01/SRCM-01: a node whose collation record cannot be processed (an unreadable
  `collation.yaml` or an unknown version) has the reason `unprocessableCollation`.
- CHG-07 (common/v1alpha3, or the version the tree of `head` is read by if later;
  CHG-03 until loj-spec 7d433b9): a `base` that is not
  in the bundle, equals `head` or is not an ancestor of `head` fails the check
  without checking any commit; a bad boundary keeps its common/v1alpha1 CHG-03
  diagnostic, as the combination of the Record is not read before any commit is. A `head` missing from the bundle
  is undetermined.
- CHG-04: a package whose `schemaVersion` is unknown before or after a change makes
  the change check unprocessable (BASIC-01 of the newest `loj` version read with the common version of the
  commit, `/unprocessable`)
  instead of a CHG-04 note. So does a package without its `law.yaml`
  (in a `migration`, without it on both sides; on one side it is a package added or removed,
  CHG-09).

Since loj-spec 7d433b9 the following rules are also checked:

- CHG-06..09 (common/v1alpha3 on) split CHG-02 and CHG-03 for the commits read by
  those versions: a merge commit and a first commit declaring another kind are
  CHG-06, an unsuitable `base` CHG-07, the file mode of canonical data CHG-08,
  and the checks of `migration` CHG-09 (a change outside its range stays
  CHG-02). Commits read by common/v1alpha1 keep CHG-02 and CHG-03.
- CLREF-01..03 replace XREF-07..09 with the same judgments, apart from the
  `unprocessable` result and the undetermined recheck described above.
- CLREF-03: a gap overlaps a target that is a node listed in a gap's Scope or
  one of its descendants (either end, for a range); a target that is only an
  ancestor of a listed node, or a listed node strictly between the two ends of
  a range, does not.
- VAL-03 (common/v1alpha3 on): a RecordRef, a clause reference's Record ID and a
  `replacedBy` of a `loj-registry/v1alpha3` Record resolve by the `id` of a
  Record, compared code point by code point. An alias, a value differing only
  in case, and the file name of a Record whose file name is not its `id`
  (REG-01) are Record IDs not in the registry (not fetched). Judgments by
  common/v1alpha1 and v1alpha2, and fixed reference resolution (common/v1alpha1
  FIXREF), follow RID-03 of the registry version: aliases resolve, ignoring
  case, in a loj-registry/v1alpha1 or v1alpha2 registry and not in a v1alpha3 one. The collision check of RID-01 is unchanged.
- REB-02's reading of old repository names through `aliases`
  (`change/policy.rs`, `mappings`) is not a reference resolution and is
  unchanged.

Since loj-spec f9d5057 the drafts loj/v1alpha5, common/v1alpha4 and
loj-history/v1alpha3 are also checked:

- DISP-02 (loj/v1alpha5): `status=deleted` on a paragraph, item or subitem makes a node
  with `status: deleted` and no content. Its display is followed by exactly `削除` up to
  the end of the line; any other text, a child, a missing display, `numbering=implicit`
  or `caption=present` is one DISP-02 finding at the opening marker. An item may have a
  range `N:M`, read from the two numbers and the word between them. The word alone
  is no declaration: `三　削除` without the attribute is an item with that text.
- DIR-02/HEAD-02: an item range or a range of deleted articles holds every number in
  it. Overlaps are reported at the definition that is later in the text (SRC-01), once.
- HEAD-06 (loj/v1alpha5): a heading marker with `numbering=none` makes a division with a
  null `number` and the ID segment `unnumbered`. A marker with both or neither of
  `number` and `numbering`, or with `kind=article`, is DIR-01; the kind and number of its
  heading are then unknown, so no finding is made from them (`undecided`). The kind is
  compared with the next numbered division of the same parent, or the last one before.
  A later file of a scope still must start with a heading (MAN-03), so a marker cannot
  start it.
- TIME-08 (loj-history/v1alpha3): the shape of `previousTerms` has its own rule, and the
  time points in it are checked as any other (TIME-01..04). No comparison reads them:
  not HIST-05/06/12, and not XREF-03. XREF-01 looks up `changedBy.record` as it does
  `determinedBy.record`, never as a violation.
- HIST-05 (loj-history/v1alpha3): `effective.previousTerms` on a revision whose basis is
  a relation is a violation. HIST-07: so is `afterTermination: true` in a manifest
  without a `termination`; an empty list is none. A `true` on another revision than the
  last is not reported, as the specification says.
- CLREF-03 warns of deleted paragraphs, items and subitems as of deleted articles.

REF-08 rejects CommonMark links with a case-insensitive `lojxref:` prefix at
L1, including references and autolinks. They are never counted as L2 marks.

From `loj/v1alpha4` on, `v1alpha2/ruby.rs` finds the tags named `ruby`, `rt` or `rp`
(any ASCII case, with attributes) that CommonMark reads as raw HTML. In an HTML
block of any type it takes the earliest string of a raw HTML form each time, so
tags in comments and attribute values do not count. Four inline tags with plain
text between them, unchanged by CommonMark, are one ruby: the text keeps the
base, and `rubies` holds the offset in the own text, the base and the reading.
Fragments cover the base only, so source positions stay exact. Any other tag in
a body is RUBY-01, one finding for each run of such tags on a line. Tags in
a heading are HEAD-01 (HEAD-03 in a supplement heading), except that the title of an
appendix and a heading with a `heading` marker are RUBY-01; tags in a caption line
are PARA-02, judged on the original line. Earlier versions keep the tags as text.

From `loj/v1alpha4` on, a `figure` marker (FIG-01) is a child without a closing marker:
`Builder::container` adds the node and leaves the stack as it is, so the text of
the parent goes on after the line. Its parent is a paragraph, item, subitem or
appended material; anywhere in an amendment content it is DIR-02, whatever its
direct parent (an open `Frame`). It does not make an appendix a structured one.
A number out of the order 1..n, and a repeated one, is one FIG-01 finding per
figure. References cannot name a figure (REF-02). Whether a figure was left out,
or its content has an artifact, is not checked, as the specification says.

From `loj/v1alpha3` on, CommonMark link events identify marks. Inline marks
contribute only raw label Markdown to L1 text, including for CHG-02 and
GLYPH-04. Source fragments retain original byte ranges. L2 counts code
points in each node's own text. An empty label (pkg-025) has no reportable
`from` because the schema requires a positive length. REF-02 gives its byte span.
L2 checks syntax even when L1 fails. Only a complete L1 tree supplies the
package-wide ID index, amendment ancestry and sibling order for REF-03..06.
To bound memory, a package may have at most 20,000 CommonMark links with
either the lojref or lojxref scheme and 16 MiB of destinations after reference expansion.
Exceeding either limit makes L1 and L2 incomplete (VAL-04).
Packages default to L0 and L1. Selecting L2 on `loj/v1alpha2` is incomplete.
L2 of a law repository of common/v1alpha3 or later combines the L2 of its packages. Each
entry of `nodeReferences` then has the `revision` of its package (VAL-04); the report of
one package has none.

Each Record is checked under the registry version it declares, and its diagnostics
carry that version; `loj-registry/v1alpha3` Records use the common/v1alpha3 types. `loj-registry/v1alpha2` adds the required `names` list (REG-06):
name ids are unique in the Record, no two names share `kind` and `value` (compared as
code points, never normalized), every name has evidence, and `retracted` is refused.
Schema errors in a name are REG-06 unless a common type (TYPE-03..05) owns them, and a
missing top-level field of a Record of either version is REG-02 (VAL-07). Names are
never used to resolve references (RID-03).

Each glyph-notes file is checked under the version it declares, and its diagnostics
carry that version; without a notes file, GLYPH-02/03/11 cite v1alpha1, where they are
the same. A note of `loj-glyphs/v1alpha3` can name a ruby (`field: ruby` and its index,
GLYPH-04). GLYPH-02/03/11 read the rubies only in combinations 13, 14 and 15, told by
`loj-history/v1alpha2` or later, and cite v1alpha3 for them even without a notes file. The CHG-02
warning about shifted notes leaves out notes on rubies. `loj-glyphs/v1alpha2` adds the K0-only exception of GLYPH-06: a note whose
`recorded` text holds a K0-only compatibility ideograph must not be `selected`. A
K0-only ideograph is one whose own IRG sources in the Unicode 15.1 Unihan data
(VAL-08) are all `K0-` values of `kIRG_KSource`, at least one. The 256 such code
points are a table in `repository/k0_only.rs`, generated by
`scripts/unihan_k0_only.py` from the Unihan archive whose SHA-256 the module records.
Characters with K0 and other sources (U+F970, U+F9D0) and UTC-only ones (U+FA17) keep
the general rule. The free-text reason of an `ambiguous` note is not checked. The
table follows the Unicode version VAL-08 pins: when the specification pins another
version, regenerate it from that version's Unihan archive and update the recorded hash.

### Version combinations (CORE-05)

`common/combination.rs` supports rows 1, 3, 4, 5, 11, 13, 14 and 15 of the table in
`spec/README.md` (rows 2, 6–10 and 12 are retired: they differed from rows 1, 5, 4, 3,
5, 5 and 11 only in the registry or the rebuild report, which are no columns). A check
is run only when the versions of the files it reads fit one row; otherwise it is
unprocessable (VAL-04): `incomplete`, with one `CORE-05` diagnostic of class
`undetermined` (rule of `common/v1alpha1`), and no other finding of that check. A
kind with no file fits any row. The rebuild report has its own table:
`loj-rebuild/v1alpha1` fits rows 1 and 4, `loj-rebuild/v1alpha2` every other
row. So has the registry ("登録台帳の版"): each common version lists the registry
versions read with it, now all three for each, and a registry whose Records are of
several versions fits no row. A row's rules follow its common version. The CLI processes every row; when a
Record fits several, it takes the one of the newest common version, then the smallest
number. CONF-05 (common/v1alpha3 on) judges each conformance case as the result of a
checker that processes only the rows its suite assumes (spec/README.md,
"適合ケースが前提とする組"): `checks::with_combinations` limits the rows, and
`next_conformance.rs` runs every suite with its rows, checked against the table of the
vendored `spec/README.md`. So a history-only repository of `loj-history/v1alpha1`
(rows 1, 3, 4, 5 and 11) takes row 1 in that suite (rows 1 and 4) and row 11 in
common/v1alpha3 (rows 11 and 13). One of `loj-history/v1alpha3` takes row 14. Every case runs with its suite's rows. For a `loj-rebuild/v1alpha2`
report, the rebuild check states the reason with an error-class `REBR-01`
diagnostic of that version (coded `/unprocessable`, so still `incomplete`)
instead of `CORE-05`, as its REBR-01 requires. Files that cannot be read or declare an unknown version
are left out; their own checks report them as unprocessable.

- A law repository's versions are those of `history.yaml`, every version package
  with text, every `glyphs.yaml` and `rebuild.yaml`. L3 and the
  rebuild check read the repository as a whole and follow its combination; findings
  made while loading the packages (HIST-02) are dropped with them. L0 and L1 read
  one package each and are always run. So a repository with a rebuild report and
  `loj/v1alpha3` packages, or with packages or glyph notes of two versions, passes
  L0/L1 but is incomplete at L3 and for the rebuild check (CLI exit code 3).
- A registry's versions are those of its Record files: the registry check is
  unprocessable when Records of two versions are present, whichever they are. It then
  has one `CORE-05` error of the newest common version processed without a location (coded
  `/unprocessable`, VAL-04), and no violation of its files, in `records/` or against
  CORE-03, is reported. A file whose version cannot be read does not take part and
  keeps its own `REG-01` reason.
  Otherwise it is judged by the registry version and the common version that cites
  (`registry::common_version`), whatever rows are processed.
  Reference resolution (FIXREF) through such a registry is `notFetched`.
- L4 reads the registry and every input repository together: their versions are
  combined. A registry of mixed versions leaves every given Record without a row:
  one unprocessable `CORE-05` error each, and nothing is judged.
- When the inputs of L4 fit no row together but some Record fits row 11, 13, 14 or 15, or
  none fits any, each Record takes its own row (the newest common version, then the
  smallest row). A Record that fits none is left out, every category is incomplete
  and the Record gets one unprocessable `CORE-05` error: of common/v1alpha4 when it
  has a file of loj-history/v1alpha3 or loj/v1alpha5, else of common/v1alpha3
  (`repository::rules_common`). A Record
  whose row is of an earlier common version (1, 3, 4 or 5; for example `loj/v1alpha3`
  packages next to `loj/v1alpha4` ones) is not judged itself, since those versions do
  not decide per Record: every category is incomplete with one undetermined `CORE-05`
  note. It has a row, so the Records of rows 11, 13, 14 and 15 still read it as a counterpart
  and as a target, where its packages are `unprocessable` for their `loj` version.
- VAL-03 (common/v1alpha3 on) asks a change check to record its `base` and legacy
  boundary with its target, as `base` and `legacyBoundary` of `target` next to
  `commit` (the `head`). They are recorded as given, each only when given, and
  only in a report of those versions, since the `target` of the common/v1alpha1
  and v1alpha2 report schemas allows nothing else. The condition is the one of
  the change check's diagnostics: a commit compared with a tree read by
  those versions on either side, or a diagnostic of them (a
  migration, an unsuitable `base`, CHG-06..09). A check that ends with only
  common/v1alpha1 findings (an unsuitable boundary alone), or whose commits are
  all compared under common/v1alpha1, does not record them. `Report::merge`
  keeps the first report's values.
- Change checks are not combined: they compare snapshots package by package and
  Record by Record. Their diagnostics use the later of the common versions that
  the two snapshots are read by (`repository::rules_common`). It is common/v1alpha4 for
  a history manifest of `loj-history/v1alpha3` or a `loj/v1alpha5` package, and
  common/v1alpha3 when the history manifest is `loj-history/v1alpha2`, or the
  versions of its files take a row of common/v1alpha3 among the rows processed
  (a Record with `loj/v1alpha4` packages, or a history-only Record when every
  row is processed, takes row 11). A merge commit and a first commit declaring
  another kind are not compared, so their own tree decides (common/v1alpha1
  when it cannot be read). `migration` is at least common/v1alpha3.
- L4 judges every Record by the common version of the one row all inputs fit,
  or, when they fit none together, by each Record's own row (above). So the
  diagnostics of inputs that fit row 11 or 13 together carry common/v1alpha3, and
  those of row 14 or 15 common/v1alpha4.

Passing the fixed cases is a necessary condition only (CONF-02).

## Normative boundaries

- There are 1,125 normative cases in the supported suites and one informative L2 case. `derivedFrom` and
  `rejectedBy` are audit metadata, never instructions to regenerate or skip inputs.
- MD-04 emptiness uses the 25 Unicode 15.1 White_Space code points. Paragraph
  captions require `caption=present`; Toc placement and mixed number scripts are
  checked. TABLE-04 uses occupied intervals, not a grid proportional to span values.
- PARA-03: paragraphs at main-scope document level are children of MainProvision;
  after a classification without an article they belong to the classification
  (DIR-02). Mixing, more than one main file in the paragraph form, and an empty
  main provision are PARA-03; MAN-03's article-boundary check is skipped for the
  paragraph form, and PRE/TOC placement also requires no main paragraph yet.
- AMEND-01/02: an open `amendment-content` is a frame with its own classification
  stack and current article. A heading whose innermost open container is the
  content is read as a classification or article of that scope and closes no
  marker; a supplement label there is HEAD-01. The amendment shape, its numbering,
  the single group of a content, and an amendment inside a content are checked
  on the finished tree (AMEND-01/02). The instruction text is never parsed.
- AMEND-01 `instruction=implicit`: `implicit` is the only value of the
  attribute (`explicit` is a DIR-01 error); every Amendment of the AST carries
  `instruction`, `explicit` when the attribute is omitted. An implicit amendment
  holds exactly one content and no text before it, not even a blank line, and
  only blank text after it. One that follows another implicit amendment of the
  same parent with only blank parent text between them is AMEND-01; other
  children between them do not separate them, as only parent text does.
- HEAD-04: `削除` is followed by a blank line or the end of the file. When the
  next line is a heading or a closing marker (in an amendment content as at the
  document level), the article is still deleted and HEAD-04 is reported.
- LIST-01/02: a `list` takes `number` only; a branch number is accepted by the
  lexer and reported as LIST-01, since list numbers are the order 1..n among the
  sibling lists. A list holds text only (a marker in it is a DIR-02 parent error),
  has no display number (`display` is empty, a leading 一 stays text) and is
  `{parent}/list/{number}`. A paragraph, item or subitem with both items or
  subitems and lists is LIST-02, reported once at its first list; directly in an
  amendment content the same mix is AMEND-02, where lists are a group of their own.
- HIST-13 tracks deleted row keys along each basedOn branch; partial, absent and
  invalid-L1 revisions are skipped without treating their rows as deletions.
  Glyph candidates come only from the revision's default path. The Unicode 15.1
  compatibility decomposition set excludes the twelve non-decomposing ideographs.
- `sourceUris`, `glyphCheck`, `glyphPreservation` and `collection` are the current
  field names; the closed schemas reject their former names.
- CHG-02 checks dependent metadata and file boundaries as well as AST equality.
  Declared corrections and restorations do not build or compare their ASTs;
  cached snapshots build them only if a later change needs the comparison.
  Evidence is checked in the resulting history, without requiring new evidence.
  CHG-03 reads only a syntactically valid final trailer paragraph, with ASCII
  space/tab trimming and LF splitting; merge commits and duplicate `LoJ-Change`
  or `LoJ-Revisions` trailers are rejected without comparison, for every kind.
  CHG-04 reports each uncomparable AST, even when a format violation also exists.
  A review trailer removes only the automatic-format violation, not incompleteness.
  A revision cannot build an AST when its package fails L0 or L1. From
  common/v1alpha3 on a partial text that passes L1 is compared like any other;
  under the earlier versions it counts as one that cannot build an AST. A
  snapshot is shared by commits that may differ in the common version, so it
  keeps the AST and `Snapshot::ast` decides for each comparison. A package whose check is incomplete (L0 incomplete: an unreadable
  file, a limit, an unsupported version) is not such a revision: its
  comparison is a CHG-02 undetermined note, and a format commit changing it is
  not a CHG-04 violation. A node of a fixed reference (FIXREF-07) is resolved
  in the package that passes L1, whatever the status of its text, under every
  common version; a package whose `schemaVersion` is not processed leaves the
  reference `notFetched`, explained by BASIC-01 (VAL-04). Snapshots borrow the
  bundle whose exports they read (`Snapshot<'b>`), so ASTs built on demand
  cannot outlive those exports.
  `migration` (`change/migration.rs`) follows common/v1alpha3 or v1alpha4, and its
  diagnostics carry that version and CHG-09 (a change of a canonical data file
  outside its range is CHG-02); the other kinds follow the version of their
  trees (above). The
  mapping tables are those of loj/v1alpha4 and loj/v1alpha5: to loj/v1alpha4 from loj/v1alpha2 (no link whose
  destination starts with `lojref:`/`lojxref:` in any ASCII case, found with
  CommonMark so code spans, images and unused definitions do not count) or
  loj/v1alpha3, and to loj/v1alpha5 from loj/v1alpha4, replacing the top-level AST `schemaVersion` only. To
  loj/v1alpha4, a ruby tag (RUBY-01), also in a heading, fails the precondition; the move to loj/v1alpha5 has none. Each
  package must exist before and after, all must come from one version and go
  to one version along a table row, and the mapped AST must equal the new AST.
  The precondition is checked whenever the old package passes L1; when either
  AST cannot be built, the package is CHG-04 undetermined (CHG-09 when a package
  check is incomplete). A package is its `law.yaml` and
  the documents it lists (before or after the commit); any other file in a
  package directory is outside the migration. `rebuild.yaml` and
  every `glyphs.yaml` keep their presence, Git file mode and every YAML value except the
  top-level `schemaVersion`; only the rebuild report may change it, from
  v1alpha1 to v1alpha2 (no glyph-notes version declares that its values keep
  their meaning). Any other canonical data file, `history.yaml` included, may
  not change. The versions after the commit must fit a row, so an
  intermediate commit that moves only the report fails.
  The law layout checks `history.yaml`, `rebuild.yaml` and `versions/**`.
  For every kind, the files of a version package are its `law.yaml` and the
  documents it lists before or after the commit (MAN-03). Any other file under
  `versions/` (other than `glyphs.yaml`), such as an unlisted `notes.md` in a
  package directory, is canonical data outside every package, so only
  `metadata` may change it. A version without text (`text.status` neither
  `complete` nor `partial`) has no package, and a package whose `law.yaml` is
  absent both before and after lists nothing, so the other files in such a
  directory are such data too (the missing `law.yaml` itself fails L1
  separately). When a package's `law.yaml` exists but cannot be read, and
  the kind's range depends on whether it lists a changed file, the range check
  for that file is CHG-02 undetermined.
  The registry layout checks `space.yaml` and `records/**` (CHG-01); other files may change under any kind
  and are not checked. `auxiliary` requires every canonical data file to keep its
  path, bytes and Git file mode (`100644`/`100755`, from the tree listing), builds
  and compares no AST, and so is never CHG-04 undetermined. The change check's
  export lists a symbolic link (`120000`) or submodule (`160000`) by its mode and
  object ID from the tree listing and never follows, reads or writes it; any other
  mode, an unsafe name and the input budget still refuse the tree. Outside the
  canonical data such an entry is ignored. As canonical data, a link or submodule
  that the commit adds or changes is a CHG-02 failure by its mode; `auxiliary`
  compares it as an entry (mode and object ID). Every other kind cannot read the
  data it stands for, so while one is in the canonical data before or after the
  commit, the comparison is CHG-02 undetermined (the mode failure still fails).
  A change of the Git file mode alone is a change of the file for every kind:
  outside the kind's range it is CHG-02, inside it no finding (so `format` may
  turn a package file back to `100644`). Every kind other than `auxiliary` (whose
  own comparison already fails any mode change of canonical data) also requires
  each canonical data file the commit adds or changes, by bytes or by mode, to be
  `100644`, and reports a `100755` one (or a link or submodule) as CHG-02 (CHG-08
  under common/v1alpha3); a commit without a parent adds
  every file. The mode is read from the tree, so this holds even when the history
  manifest cannot be used. A file the commit leaves untouched is not checked, and
  commits that CHG-03 or CHG-06 fails without comparison are not checked either.
  A file made `100755` outside the kind's range is reported twice (CHG-02, or
  CHG-02 and CHG-08 under common/v1alpha3), once
  for the range and once for the mode, as the specification names each.
  `auxiliary` reads no history manifest either: a commit is decided by the bytes
  even when `history.yaml` is unreadable, has an unsupported `schemaVersion` or an
  invalid Revision ID. Every other kind reads the manifest, so such a commit (as
  either side) leaves that comparison incomplete, noted once per commit.
- `fixref::to_string_reference` and `to_structured` preserve identity fields;
  `check_structured` checks the auxiliary path without following it. Source.fixed
  structural validation belongs to its containing file; fetching remains outside
  L3/L4, while sameAs comparison belongs to L4.
- Glyph checks verify node resolution and recorded text at the declared offset;
  they cannot detect an accidental match at a different intended location.
  Source matching, view generation, time queries and lossless file rewriting are
  not provided, and their conditional requirements are not claimed as implemented.

Date arithmetic in the next-specification API (`Date::add_days`, `after_months`)
returns `Option<Date>` for invalid dates or unrepresentable years. Intermediate
arithmetic uses i128; TimePoint calc evaluation outside years 1..=9999 or its
integer-count representation returns None and a TIME-03 undetermined finding.

## Execution contracts

| Route | CLI dispatch and library entry | Result boundary and regression coverage |
| --- | --- | --- |
| Next specification | `main::uses_next_spec` selects the default check command. `next::parse` constructs a `checks::Input` from explicit inputs or `Input::detect`. Library callers use `checks::run` or `run_with_space`. | The dispatcher finalizes cancellation, fills unhandled checks and selects requested results. The CLI selects a record and renders its report and exit code. Package AST output uses `checks::run_package`, which retains the AST and applies the same report finalization. See `next_cli`, `interrupt_cli` and `next_conformance`. |
| v1alpha1 | The explicit v1alpha1 profile dispatches to `v1alpha1::check(input, level)`. | The library returns the profile-specific JSON result. CLI rendering and status are exercised by `v1alpha1_cli`, specification results by `v1alpha1_conformance`. |
| Legacy | Markdown and structure-schema arguments enter the legacy parser. The CLI library combines structural validation with the semantic operations exported at the `law_semantic` crate root. | The CLI renders the combined report through `emit`. The `cli` integration tests cover diagnostics, JSON and exit status. |
