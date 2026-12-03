# 共通の要件 v1alpha2 — 構成

本ディレクトリは、5種類のファイルにまたがる要件を定める。どの種類のファイルにも適用する。規範とする範囲、要求レベル、要件IDの付け方は[規範仕様の入口](../../README.md)による。

本版は、[common/v1alpha1](../v1alpha1/01-overview.md)に、L2の正式な判定（[VAL-01](03-validation.md)、[VAL-07](03-validation.md)）と、L2の参照の結果の報告と比べ方（[CONF-01](04-conformance.md)、[CONF-02](04-conformance.md)）を加えた版である。L2を定める版パッケージ（`loj/v1alpha3`）と組み合わせて使う（[組み合わせて使える版](../../README.md#組み合わせて使える版)）。共通の型は変えていないので、共通の型のschemaは、common/v1alpha1の[types.schema.json](../../../schemas/common/v1alpha1/types.schema.json)を使う。適合ケースの索引・期待結果・検査の報告のschemaは、[schemas/common/v1alpha2](../../../schemas/common/v1alpha2/expected.schema.json)にある。設計の理由は[DDR-035](../../../docs/design-decisions/035-l2-references.md)にある。

## CORE-01 データの構成

- LoJのデータは、次の正本と、正本から生成する派生ビュー（[VIEW-01](09-views.md)）からなる。
  - 登録台帳: 法令を同定するRecordの集合。法令リポジトリとは別の一つのリポジトリに置く。
  - 法令リポジトリ: 一つのRecordの履歴。履歴マニフェストと、版ごとの版パッケージ・字体注記と、再構築報告を置く。
- 正本ブランチのGit履歴を、記録版の履歴とする。旧リポジトリのcommitの上に始めた正本ブランチでは、旧履歴のcommitは記録版の履歴に含まない（[CHG-03](07-changes.md#chg-03-種類の宣言)）。正本の変更は、変更の種類を宣言した正本ブランチのcommitとして記録する（[CHG-03](07-changes.md)）。編集の体制と作業の進め方は、運用で定める（[要件の適用対象](../../README.md#要件の適用対象)）。正本ブランチの履歴を、force push等で書き換えてはならない（MUST NOT）。
- 適合の判定と固定参照の対象は正本だけである。派生ビューは判定の対象にも、判断の根拠にもならない。

## CORE-02 ファイルの種類とschemaVersion

| ファイル | 置き場所 | schemaVersionの接頭辞 | 要件 |
|---|---|---|---|
| 版パッケージ（`law.yaml`と本文） | 法令リポジトリの`versions/<revision_id>/` | `loj/` | v1alpha3 |
| 履歴マニフェスト（`history.yaml`） | 法令リポジトリの最上位 | `loj-history/` | loj-history/v1alpha1 |
| 字体注記（`glyphs.yaml`） | 版パッケージと同じディレクトリ | `loj-glyphs/` | loj-glyphs/v1alpha1 |
| 再構築報告（`rebuild.yaml`） | 法令リポジトリの最上位 | `loj-rebuild/` | loj-rebuild/v1alpha1 |
| 登録台帳のRecord（`records/<Record ID>.yaml`） | 登録台帳のリポジトリ | `loj-registry/` | loj-registry/v1alpha1 |

- 各ファイルは、最上位の`schemaVersion`で自身の種類と版を宣言しなければならない（MUST）。ほかのファイルの版を、ファイルの中で指定してはならない（MUST NOT）。
- 検査器は、知らないschemaVersionのファイルを、知っている版として読んではならない（MUST NOT）。処理不能として報告する（[VAL-04](03-validation.md)）。
- 各ファイルのschemaは閉じている。未知のフィールドを黙って無視してはならない（MUST NOT）。新しいフィールド・構造・意味は、新しいschemaVersionでだけ定める。
- 法的な時点は時点値（[TIME-01](06-time.md)）で表す。日付の文字列やnullを直接置いてはならない（MUST NOT）。
- 例外として、版パッケージ（`loj/v1alpha3`）の`law.number`と`law.promulgatedAt`は、版の本文に添える表示用の値であり、法的な時点・法令番号の記録ではない。これらを根拠・順序・同定に使ってはならない（MUST NOT）。法令番号の正は登録台帳の採用中の番号主張（[REG-03](../../loj-registry/v1alpha1/01-registry.md)）、公布の時点の正は履歴マニフェストの関係の`promulgated`（[HIST-03](../../loj-history/v1alpha1/01-history.md)）とする。

## CORE-03 YAMLのデータモデル

- YAMLで書くファイルは、次をすべて満たさなければならない（MUST）。
  - YAML 1.2のJSON互換データモデルによる単一の文書で、最上位はmappingとする。
  - キーは文字列とする。重複キー、タグ、アンカー、エイリアス、merge key、複数文書を使ってはならない（MUST NOT）。
  - スカラーは、文字列、JSON形式の数、`true`、`false`、`null`に限る。
  - 日付を意図する値は、引用した文字列で書く。
- ファイルは、BOMのない厳密なUTF-8で、NULを含まない。行末はLFまたはCRLFとし、単独のCRを使ってはならない（MUST NOT）。
- 違反は、そのファイルの形式の要件（`law.yaml`はMAN-01、そのほかは各系列の01）の違反として報告する。

## CORE-04 版番号

- schemaVersionは`<接頭辞>v<主版>alpha<番号>`等の形で、種類ごとに版を持つ。新しい種類は`v1alpha1`から始める。
- alphaの版は、版の間の互換を保証しない。ただし、一度公開した版の意味を変えてはならない（MUST NOT）。意味を変えるときは、版番号を上げる。
- 「公開」と「意味を変える」の定義は、[規範仕様の入口](../../README.md#版の状態)の「版の状態」による。公開していない版（草案）は、版番号を上げずに変えてよい（MAY）。
- 共通の型（`schemas/common/`）と本ディレクトリの要件の版は、それを使う種類の版とは別に上げる。

## CORE-05 種類ごとの版と対応表

- 5種類のファイルは、それぞれ独立に版番号を上げる。一つの種類の変更で、ほかの種類の版番号を上げない。
- 組み合わせて使える版（共通の型の版を含む）は、[規範仕様の入口](../../README.md)の対応表で公開する。
- 対応表にない組み合わせを、検査器は処理しなくてよい（MAY）。処理しない場合は、不合格ではなく処理不能として報告する（[VAL-04](03-validation.md)）。
