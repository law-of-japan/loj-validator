# 開発

このリポジトリで開発する人向けの説明です。作業の規則は[AGENTS.md](../AGENTS.md)にあります。必要なRust版は1.88以上で、常に`Cargo.lock`を使います（`--locked`）。

## 構成

```text
Cargo.toml                         ワークスペース（Cargo.lockで依存を固定）
crates/law-semantic/               意味層ライブラリ
  schema.json                      意味ASTのJSON Schema（2020-12、version 0.1）
  profiles/*.json                  マッピングプロファイル（law-of-japan、paragraph-headings、egov-derived-bare）
  src/mapping.rs, number.rs        Markdown→意味AST、番号正規化（マッピング）
  src/validation.rs, references.rs スキーマ・関係制約・参照解決（検証）
  tests/                           意味AST 28例、マッピング境界、参照、API
crates/loj-validator/              2層の実行とCLI
  src/lib.rs                       check / check_structure / check_semantic / 報告生成
  src/main.rs                      引数解析と出力のみ
  tests/cli.rs                     CLI統合試験
schemas/law-of-japan.structure.yaml  組込みプロファイルに合わせた既定の構造スキーマ
schemas/check-error.schema.json    次期仕様のCLIのエラー出力のJSON Schema
examples/                          架空法令の合成例
docs/                              適合レベル・実装設計と制限
```

## テスト

```powershell
cargo fmt --all --check
cargo test --workspace --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
```

CIの独立したジョブで、両方の`vendor/loj-spec*`のファイル集合と生バイトのSHA-256を
`SHA256SUMS.json`に照合します。欠落・一覧外のファイル・改変・シンボリックリンクを
検出します（空ディレクトリは対象外）。生成メタデータの`COMMIT`と`SHA256SUMS.json`だけは一覧比較から除外し、
通常ファイルとしての存在を確認します。`COMMIT`と実装中の固定値の一致は適合テストが確認します。
ローカルではPython 3.9以上の標準ライブラリだけで実行できます。

```powershell
python -B -m unittest discover -s scripts -p test_verify_vendor.py
python -B scripts/verify_vendor.py
```

- `law-semantic`: プロトタイプの単体試験4件（番号正規化の表形式試験2件、スラグ、フラグメント）、意味AST 28例（期待診断コード集合の完全一致）、マッピング境界17例と2表現の同等性、参照12仕様×2表現と対の同等性・アンカー重複・ソース分離、API・不正設定の試験。
- `loj-validator`: 例の両層合格、構造のみ不合格でも意味層を実行、構造を緩めた場合の意味層の項欠落・重複・リンク切れ検出、両層不合格、見出しレベル正規化の不一致、範囲外参照のカバレッジ表示、壊れたYAML/JSON/プロファイル/ファイルでの終了コード2とJSON出力、引数誤り。

試験の入力はすべて合成例。公的な法令XML/HTML、取得済みアーカイブ、評価結果の全文は含めていない。

## CI

GitHub Actionsはpush・pull request・手動実行で起動する。

- Linux / Windows / macOSのstable Rustでビルド・全試験。
- LinuxのRust 1.88.0で最小対応版のビルド・全試験。
- Linuxのstable Rustで整形とClippy（警告をエラー扱い）。

すべてCargo.lockを使う。Actionは`.github/workflows/actions.lock`でコミットに固定し、権限はcontents: readのみ。公開・配布は、次の「リリースと配布」のワークフローだけが行う。

## リリースと配布

ビルド済みのCLIを[GitHub Releases](https://github.com/law-of-japan/loj-validator/releases)で配布する。crates.ioへは公開しない。

- 配布物：Linux x86_64（`x86_64-unknown-linux-musl`、静的リンク）、macOS arm64（`aarch64-apple-darwin`）、Windows x86_64（`x86_64-pc-windows-msvc`）の実行ファイルと、それらのSHA-256を並べた`SHA256SUMS`。ファイル名は`loj-validator-<版>-<target>`（Windowsは`.exe`付き）。
- 利用者は、版とSHA-256を固定して取得し、`SHA256SUMS`と照合してから実行する。再利用ワークフローでは、`validator-version`と`validator-sha256`で固定する（[再利用ワークフロー](reusable-workflow.md#リリースのバイナリを使う)）。
- リリースノートには、固定しているloj-specのコミット（`SPEC_COMMIT`）と、適合ケースを通している仕様の版を書く（`scripts/release.py`が生成する）。破壊的な変更など、利用者に知らせる変更は`docs/release-notes/v<版>.md`に書く。このファイルがあれば、`scripts/release.py`がノートの初めに載せる。なければ、生成した内容だけのノートになる。ノートはリポジトリの外で読まれるので、相対リンクを書かない。

版は`MAJOR.MINOR.PATCH`で、ワークスペースの`Cargo.toml`の`version`に書く。1.0.0までは次のとおり上げる。

- [出力JSONの契約](output-contract.md)の破壊的な変更、終了コードの意味の変更、CLIの引数の削除：MINORを上げる。
- 固定する仕様の更新、検査の追加・修正、そのほかの変更：PATCHを上げる。

手順：

1. `version`を上げるPRを`main`にマージする。破壊的な変更がある版では、同じPRに`docs/release-notes/v<版>.md`を加える。`python scripts/release.py notes v<版>`でノートを確かめられる。
2. そのコミットに`v<版>`のタグを打ってpushする（例：`git tag v0.2.0 <commit>`、`git push origin v0.2.0`）。
3. `release`ワークフローが、タグと`version`の一致と、コミットが`main`にあることを確かめる。各対象でRust 1.88.0により全テストを実行してから`--release --locked`でビルドし、リリースを作る。同じ版のリリースがあれば失敗し、置き換えない。

ビルドのジョブは読み取りの権限だけで動き、`contents: write`はリリースを作るジョブだけが持つ。`release.yml`か`scripts/release.py`を変えるPRと手動実行では、リリースを作らずにビルドとテストだけを行う。

## GitHub Actions の依存の固定

ワークフローが使う Actions は、`.github/workflows/actions.lock` に記録したコミットで実行される（[Workflow dependency lockfiles](https://docs.github.com/en/actions/concepts/security/workflow-dependency-lockfiles)、[loj-spec#249](https://github.com/law-of-japan/loj-spec/issues/249)）。このファイルは `gh actions-lock` が生成するもので、手で編集しない。

- 準備：`gh extension install github/gh-actions-lock`
- ワークフローを加えたとき、`uses:` を変えたとき：リポジトリの根で `gh actions-lock` を実行し、ワークフローと `actions.lock` の変更を同じPRに含める。`@v4` のような参照は、`@v4.4.0` のような完全なタグに書き換わる。
- 記録したコミットを上流の新しいコミットへ進めるとき：`gh actions-lock --relock` を実行する。
- `--accept-moved` は、記録したコミットが上流から消えた理由を確かめるまで使わない。
- PRでは、`verify-lockfile` ワークフローが `gh actions-lock --verify` で食い違いを検査する。手元では、`gh actions-lock --verify-local` でネットワークを使わずに確かめられる。
- レビューでは、`actions.lock` の差分で、加わった・変わった依存の `commit` と出所（`owner_id`・`repo_id`）が意図したものかを確かめる。lockfile は意図しない変更を防ぐもので、依存が安全であることを保証するものではない。
