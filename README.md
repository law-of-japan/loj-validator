# loj-validator

日本の法令Markdown（law-of-japan形式）を検査するRust製のCLIとライブラリです。
検査の結果は、法令データが[loj-spec](https://github.com/law-of-japan/loj-spec)の規則に合うことの根拠として使います。

適合レベルは検証対象ごとに独立しています。L1等の合格は、番号の小さいレベルの合格を保証しません。
L0〜L4の定義と現行仕様との対応は[適合レベル定義](docs/conformance-levels.md)を参照してください。

状態: 初期実装。crates.ioへは公開しない（全crateが `publish = false`）。

## 入手

ビルド済みのCLIを[GitHub Releases](https://github.com/law-of-japan/loj-validator/releases)で配布しています。
版とSHA-256を固定して取得し、`SHA256SUMS`と照合してから実行してください。

ソースからビルドするには、Rust 1.88以上が必要です。

```sh
cargo build --locked --release
```

法令リポジトリのPR・pushで検査する場合は、[再利用ワークフロー](docs/reusable-workflow.md)を利用できます。
既定では検査器をソースからビルドします。`validator-version`と`validator-sha256`で版とハッシュを固定すると、リリースのビルド済みバイナリを使います（[リリースのバイナリを使う](docs/reusable-workflow.md#リリースのバイナリを使う)）。

## 使い方

検査の経路は3つあり、入力と引数で選びます。経路は互いに独立しています。

| 経路 | 入力と選び方 | 説明 |
|---|---|---|
| 次期仕様（既定） | ディレクトリ、`law.yaml`、登録台帳、git bundle | [次期仕様の使い方](docs/next-spec-usage.md) |
| v1alpha1 | `--profile v1alpha1` | [v1alpha1の使い方](docs/v1alpha1-usage.md) |
| legacy | `.md`と`--structure-schema` | [legacy形式の使い方](docs/legacy-usage.md) |

```sh
# 次期仕様：版パッケージ、法令リポジトリ、登録台帳
loj-validator check DIR --format json
# 次期仕様：変更検査（git bundle）
loj-validator check BUNDLE --head COMMIT
# v1alpha1
loj-validator check . --profile v1alpha1
# legacy
loj-validator check INPUT.md --structure-schema schemas/law-of-japan.structure.yaml
```

ディレクトリと`law.yaml`の既定は次期仕様（`loj/v1alpha2`ほか）です。
v1alpha1のデータを`--profile v1alpha1`なしで検査すると、知らない版として未完了（終了コード3）になります。

### 終了コード

| コード | 意味 |
|---:|---|
| 0 | 合格 |
| 1 | 違反 |
| 2 | 引数・設定のエラー |
| 3 | 未完了（判定できない。legacyにはない） |

経路ごとの細かい違いは、各経路の文書にあります。
`--format json`では、エラーのときも標準出力にJSONを一つだけ出します。
次期仕様の出力の形と互換性の方針は[出力JSONの契約](docs/output-contract.md)に定めています。

固定テストの成功は、未知の全入力への完全適合や法的正確性の証明ではありません。

## 文書

- [適合レベル定義](docs/conformance-levels.md)
- [次期仕様の使い方](docs/next-spec-usage.md)、[v1alpha1の使い方](docs/v1alpha1-usage.md)、[legacy形式の使い方](docs/legacy-usage.md)
- [出力JSONの契約](docs/output-contract.md)
- [再利用ワークフロー](docs/reusable-workflow.md)
- [開発](docs/development.md)：構成、テスト、CI、リリースと配布、GitHub Actionsの依存の固定
- 実装の設計と制限（英語）：[次期仕様の実装](docs/next-spec-implementation.md)、[v1alpha1の実装](docs/v1alpha1-implementation.md)

## 上流と帰属

- 構造検証は [iwe-org/schematter](https://github.com/iwe-org/schematter) の `schematter-lib` 0.2.0（crates.ioの公開版、Cargo.tomlで `=0.2.0` に固定、公開APIのみ使用）。上流のライセンスはApache-2.0。上流のソースは本リポジトリに複製（vendor）していない。依存として取得される上流・推移的依存のライセンスはそれぞれの配布物に従う。
- `law-semantic` の実装・スキーマ・プロファイル・試験ケースは、所有者のプロトタイプ（評価リポジトリ `markdown-schema-evaluation` の `evaluations/semantic-layer`）から移行した。実行時・ビルド時にそのリポジトリへは依存しない。

## ライセンス

本リポジトリは [MIT License](LICENSE) で公開する。依存ライブラリにはそれぞれのライセンスが適用される。
