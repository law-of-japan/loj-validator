# 出力JSONの契約（次期仕様）

次期仕様の`loj-validator check ... --format json`が標準出力に出すJSONの形と、その互換性の方針を定める。
検査器の出力を機械で読む利用者（再利用ワークフロー、ほかのリポジトリのスクリプト）は、この文書とスキーマに頼ってよい。
READMEや[次期仕様の使い方](next-spec-usage.md)の説明と食い違うときは、この文書を正とする。

v1alpha1（`--profile v1alpha1`）とlegacy（`.md`と`--structure-schema`）の出力は、この契約の対象外である。それぞれの形は従来どおりとする。

## 出力の形

標準出力には、JSONの値を1つだけ出す。値は、次の**報告**か**エラー**のどちらかである。

| 出力 | 見分け方 | スキーマ | 終了コード |
|---|---|---|---|
| 報告 | トップレベルに`error`がない | loj-specの`schemas/common/<版>/report.schema.json` | 0・1・3 |
| エラー | トップレベルに`error`がある | [`schemas/check-error.schema.json`](../schemas/check-error.schema.json) | 2・3 |

標準出力に書けなかったときは、何も出さずに終了コード2で終わることがある。

### 報告

報告の形は仕様（loj-spec）が定める。このリポジトリは写しを持たず、固定している仕様（`vendor/loj-spec`）のスキーマを契約の本体とする。

- どの入力の報告も、`common/v1alpha3`と`common/v1alpha4`の`report.schema.json`に合う。この二つは同じ形の報告を認め、`common/v1alpha1`・`common/v1alpha2`のものが認める報告をすべて認める。
- さらに、入力を読む共通の版の`report.schema.json`にも合う。共通の版は、仕様の対応表（CORE-05）の組で決まる。適合ケースでは次のとおりである。

  | 適合ケースの組（suite） | 報告のスキーマ |
  |---|---|
  | `loj/v1alpha5`、`common/v1alpha4`、`loj-history/v1alpha3` | `common/v1alpha4` |
  | `loj/v1alpha4`、`common/v1alpha3`、`loj-collation/v1alpha1`、`loj-glyphs/v1alpha3` | `common/v1alpha3` |
  | `loj/v1alpha3` | `common/v1alpha2`（と`common/v1alpha3`） |
  | そのほか | `common/v1alpha1`（と`common/v1alpha3`） |

  ただし、CLIは対応表のすべての組を処理するので、二つ以上の組に当たる入力は共通の版が最も新しい組で読む（[適合レベル](conformance-levels.md)）。例えば、履歴マニフェストだけを持つ法令リポジトリの変更検査は`common/v1alpha3`の報告になり、`target`に`base`・`legacyBoundary`を記録する。その報告は`common/v1alpha3`以降のスキーマだけに合う。

- 変更検査の報告の`target`の`commit`は`--head`のcommitである。報告の共通の版が`common/v1alpha3`以降のとき（変更検査の診断をその版で出すとき。条件は[適合レベル](conformance-levels.md)にある）は、与えた`--base`と`--legacy-boundary`を、与えた文字列のまま`target`の`base`と`legacyBoundary`に記録する（VAL-03）。与えていない値の項目は出さない。`common/v1alpha1`・`common/v1alpha2`の報告には出さない（それらのスキーマの`target`は、この項目を認めない）。
- 法令リポジトリを入力とし、共通の版が`common/v1alpha3`以降のとき、版パッケージについての`diagnostics`の項目には、その版のrevision_idを`revision`として出す（VAL-04）。その`location`の`path`は、`law.yaml`のあるディレクトリからの相対パスである（SRC-01）。履歴マニフェストについての診断と、一つの版パッケージを入力とするときの診断には`revision`を出さない。共通の版が`common/v1alpha1`・`common/v1alpha2`のときも出さず（それらのスキーマが認めない）、`path`は`versions/<revision_id>/`から始まる。
- `nodeReferences`の各項目の`revision`は、法令リポジトリを入力とするL2でだけ出し、印のある版のrevision_idを示す（VAL-04）。一つの版パッケージを入力とするL2では出さない。
- `results`は空でない。各項目の`result`は`pass`・`fail`・`notApplicable`・`incomplete`のいずれかで、意味は仕様のVAL-04による。
- 終了コードは`results`から次の順に決まる。`fail`が1つでもあれば1。`incomplete`が1つでもあるか、`pass`が1つもなければ3。ほかは0。

#### 「対象なし」の見分け方

終了コード3は、「未完了」と「対象なし」（入力にどの検査の対象もない）の両方を表す。終了コードの意味は変えず、次の規則で見分ける。

- 終了コードが3で、出力に`error`がなく、`results`のすべての`result`が`notApplicable`なら、対象なしである。
- ほかの終了コード3は、未完了である。

`results`の値は仕様（VAL-04）が定めるので、この規則は報告の内容からの推測ではない。トップレベルに判別用の項目を足すと仕様のスキーマ（トップレベルは`additionalProperties: false`）に合わなくなるので、足さない。

### エラー

検査が報告を出さずに終わったときは、次の形を出す。

```json
{"error": {"kind": "usage", "message": "unknown level: L9"}}
```

| `kind` | 意味 | 終了コード |
|---|---|---|
| `usage` | 引数が正しくない（知らないオプション、矛盾する組み合わせ、入力がない等） | 2 |
| `argument` | 引数が指すものが入力にない（`--record`のRecordがない） | 2 |
| `output` | 出力ファイルを書けない（`--ast`） | 2 |
| `internal` | 検査器の不具合（パニック） | 2 |
| `incomplete` | 検査が中断された（UnixのSIGINT・SIGTERM） | 3 |

`message`は人が読むためのもので、文言は変わり得る。プログラムは`kind`と終了コードで判断する。

読めない入力、知らない`schemaVersion`、実装上限の超過、gitの失敗は、エラーではなく報告の`incomplete`として出す（VAL-04）。

## 互換性の方針

次の変更を**破壊的な変更**とする。

- 報告またはエラーの項目を削除する。項目の型や意味を変える。
- `error.kind`の値を削除する。値の意味を変える。
- 終了コードの意味を変える。上の「対象なし」の見分け方を変える。
- 報告の形を、固定している仕様のスキーマに合わない形にする。

次の変更は破壊的な変更としない。利用者は、知らない項目と知らない値を無視するか、未完了として扱う。

- 仕様のスキーマが認める項目を報告に加える。
- 固定する仕様を更新し、仕様の新しい版に合わせて項目や値が増える。どの版の仕様を固定しているかは、`vendor/loj-spec/COMMIT`（コードでは`SPEC_COMMIT`）で示す。
- `error.kind`に値を加える。加えた値の終了コードは2か3とする。
- `message`の文言を変える。

破壊的な変更をするときは、その変更のプルリクエストとリリースノートに書く。リリースノートに載せる内容は`docs/release-notes/v<版>.md`に書く（[開発の手順](development.md#リリースと配布)）。

## 検査

`crates/loj-validator/tests/output_contract.rs`が、固定している仕様のすべての適合ケース（次期仕様）をCLIで実行し、出力がJSONの値1つであること、上のスキーマに合うこと、終了コードが報告やエラーの種類と合うことを確かめる。エラーの各種類も同じテストで確かめる。
