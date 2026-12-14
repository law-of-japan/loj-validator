# legacy形式の使い方

入力が`.md`で`--structure-schema`を与えたときの経路です。Markdownを、**構造**と**意味**の2層で検証します。

- 構造層: 上流の [schematter](https://github.com/iwe-org/schematter)（`schematter-lib` 0.2.0）でdocument-schemaに照らし、正規化した見出し木とブロックを検査する。
- 意味層: 本リポジトリの `law-semantic` が、Markdownを宣言的プロファイルで意味AST（Law / Chapter / Article / Paragraph / Item / Supplement）へ写像し、JSON Schema・関係制約・同一ファイル内参照を検査する。

## 実行

```powershell
cargo build --locked --release
target/release/loj-validator check examples/chaptered-law.md --structure-schema schemas/law-of-japan.structure.yaml
target/release/loj-validator check examples/simple-law.md --structure-schema schemas/law-of-japan.structure.yaml --format json
```

ビルドせずに実行する場合：

```powershell
cargo run --locked -p loj-validator -- check INPUT.md --structure-schema schemas/law-of-japan.structure.yaml
```

書式：

```text
loj-validator check INPUT.md --structure-schema PATH [--profile PATH] [--law-id ID] [--format json|text]
```

| オプション | 既定値 | 説明 |
|---|---|---|
| `--structure-schema PATH` | なし（必須） | schematterのdocument-schema（YAML/JSON） |
| `--profile PATH` | 組込み `law-of-japan` | 意味層のマッピングプロファイル（JSON） |
| `--law-id ID` | `law` | 意味ASTの法令識別子。ノードIDは `law/article/1` のようになる |
| `--format json\|text` | `text` | 出力形式 |

`--law-id` の既定値はファイル名などから推測せず、固定値 `law` とする。結果を複数ファイルで比較・統合するときは明示的に指定する。

## 終了コード

| コード | 意味 |
|---|---|
| 0 | 両層とも合格 |
| 1 | 検証違反（どちらかの層が不合格） |
| 2 | ツール・設定エラー（引数誤り、入力が読めない・UTF-8でない、構造スキーマや プロファイルが壊れている等） |

入力が読める限り、**両層を常に実行する**。構造層が不合格でも、構造スキーマが壊れていても、意味層は実行され報告される（逆も同様）。設定エラーが一方にあれば全体は2になる。

## 出力

`--format json` では標準出力にJSONを1つだけ出す（ログは出さない）。引数誤り・入力読込失敗・設定エラーでもJSONとして解析できる。主なフィールド：

- `status`（`passed` / `failed` / `error`）、`exit_code`、`input`、`law_id`、`errors`（実行前エラー）、`summary`（error/warning件数）
- `layers.structure`: `status`、`engine`、`schema`、`diagnostics`、`errors`
  - 診断は `layer: "structure"`、`code: "STRUCTURE_VIOLATION"`、`keyword`、`message`、`hint`、`breadcrumb`、`schema_pointer`。schematterは原文位置を返さないため、原文範囲は付けない。
- `layers.semantic`: `status`、`profile`、`ast_version`、`mapping_complete`、`nodes`（種別ごとのノード数）、`reference_coverage`、`diagnostics`、`errors`
  - 診断はプロトタイプの形式（`code`、`severity`、`message`、`rule_id`、`node_id`、`primary_span`、`related_spans`、スキーマ違反では `instance_path`）をそのまま保ち、`layer: "semantic"` と `stage`（`mapping` / `schema` / `relational` / `reference`、`rule_id` から導出）を加える。
  - `primary_span` はUTF-8バイト範囲。text出力では行:列（文字単位）も表示する。

## 参照の扱い

対象は同一ファイル内のフラグメントリンク（`[第二条](#第二条)`）のみ。アンカー名はGitHubの基本的な見出しスラグ規則で生成する。参照先の存在・一意性・型（既定はArticle）・ラベルの条番号と参照先番号の一致を検査する。

外部URL・別ファイルへのリンクは検証しない。`REF_OUT_OF_SCOPE` 警告として診断に出し、`reference_coverage` の `out_of_scope` に数え、`complete: false` とする。この場合も終了コードは0になり得るが、「全参照の検証に合格した」ことは意味しない。text出力にも `INCOMPLETE` と表示する。意味ASTがスキーマ不適合の場合、`reference_coverage` は `null`（未評価）。

## 公開API

`law-semantic` の主な公開API：

- `map_markdown(source, path, law_id, profile)` — Markdown→意味AST。`Err` はプロファイル設定エラー。Markdown側の問題はASTの `diagnostics` に入る。
- `validate(schema, data)` / `validate_document(data)` — スキーマ検査と関係検査。違反の一覧を返す。
- `resolve_references(&mut data)` — 参照解決状態を再計算してASTに書き込む。
- `reference_coverage(data)` — 参照カバレッジ。
- `normalize_number(s)`、`mapping::merge(parts)`（同一法令の複数ファイル統合）、`references::slug`。
- 定数 `SEMANTIC_SCHEMA`、`LAW_OF_JAPAN_PROFILE` ほか。

AST全体を走査する関数は入力がスキーマに適合しない場合 `Err` を返し、パニックしない。

## 既定の構造スキーマ

`schemas/law-of-japan.structure.yaml` は組込みプロファイルに対応する最小限のスキーマ：

- 法令題名（`#`）が1つ。題名より前の本文は不可。
- 題名の下に、任意の章（`第N章`）、章のない場合の条（`第N条`、`第N条のM`、`（見出し）` 付き可）、任意の附則（`附則`）。
- 章の下は条のみ。条は本文ブロック（段落、`1.` 形式の項リスト、`- 一　` 形式の号リスト、引用、表、コード）を1つ以上持ち、下位見出しを持たない。
- 附則は直接の本文、または条を持つ。

schematterは見出しレベルを正規化する（`#` の直後の `#####` は子扱い）。生の見出しレベル（プロファイルの `levels`）は意味層が検査するため、`#####` の条は構造層で合格し意味層で `UNMAPPED` となる。

## 対応範囲と制限

- 1回の実行で1ファイル。複数ファイルの統合は `mapping::merge` をライブラリとして提供するが、CLIにはない。
- 参照は同一ファイルのフラグメントリンクのみ。「前条」「同項」等の暗黙・相対参照、他法令・別ファイル・改正時点をまたぐ参照は対象外。
- 意味層はFront Matterを扱わない（構造層のschematterはFront Matterを分離して検査する）。
- 表のセル構造、号の入れ子（細分）の意味型付けは未対応。入れ子の号リストは `INCOMPLETE` として保持・診断する。未対応のHTML・見出し等は黙って捨てず、診断する。
- 漢数字は位取り式・数字列式と全角/半角数字のみ。大字（壱など）や曖昧な表記は拒否する。
- アンカー生成はGitHubの基本規則の実装であり、実際のレンダラーとの照合はこのリポジトリでは再実行しない。
- 合格は、このプロファイルとスキーマで表現した規則に適合することを意味し、法令としての妥当性や全法令への適合を意味しない。

## マッピング状態

mapping_completeはマッピング診断にerrorがないことを表し、意味ASTのスキーマ適合や参照検証完了とは別の状態である。スキーマ不適合でも、既に得られたマッピング診断を消さずに返す。
