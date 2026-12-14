# loj-validator

適合レベルは検証対象ごとに独立しています。L1等の合格は、番号の小さいレベルの合格を保証しません。
L0〜L4の定義と現行仕様との対応は[適合レベル定義](docs/conformance-levels.md)を参照してください。

日本の法令Markdown（law-of-japan形式）を、**構造**と**意味**の2層で検証するRust製CLIとライブラリ。

- 構造層: 上流の [schematter](https://github.com/iwe-org/schematter)（`schematter-lib` 0.2.0）でdocument-schemaに照らし、正規化した見出し木とブロックを検査する。
- 意味層: 本リポジトリの `law-semantic` が、Markdownを宣言的プロファイルで意味AST（Law / Chapter / Article / Paragraph / Item / Supplement）へ写像し、JSON Schema・関係制約・同一ファイル内参照を検査する。

状態: 初期実装。crates.ioへは公開しない（全crateが `publish = false`）。

法令リポジトリのPR・pushで検査する場合は、[再利用ワークフロー](docs/reusable-workflow.md)を利用できます。
既定では検査器をソースからビルドします。`validator-version`と`validator-sha256`で版とハッシュを固定すると、リリースのビルド済みバイナリを使います（[リリースのバイナリを使う](docs/reusable-workflow.md#リリースのバイナリを使う)）。

## 上流と帰属

- 構造検証は [iwe-org/schematter](https://github.com/iwe-org/schematter) の `schematter-lib` 0.2.0（crates.ioの公開版、Cargo.tomlで `=0.2.0` に固定、公開APIのみ使用）。上流のライセンスはApache-2.0。上流のソースは本リポジトリに複製（vendor）していない。依存として取得される上流・推移的依存のライセンスはそれぞれの配布物に従う。
- `law-semantic` の実装・スキーマ・プロファイル・試験ケースは、所有者のプロトタイプ（評価リポジトリ `markdown-schema-evaluation` の `evaluations/semantic-layer`）から移行した。実行時・ビルド時にそのリポジトリへは依存しない。

## ライセンス

本リポジトリは [MIT License](LICENSE) で公開する。依存ライブラリにはそれぞれのライセンスが適用される。
