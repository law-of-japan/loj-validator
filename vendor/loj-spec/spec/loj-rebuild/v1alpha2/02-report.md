# 再構築報告

## REBR-01 置き場所と形式

- 再構築報告は、法令リポジトリの最上位の`rebuild.yaml`とする。一つのRecordにつき一つとし、再構築を進めるたびに同じファイルを更新する。過去の内容は、正本のGit履歴で追う。
- 旧リポジトリから移していないRecord（新しく登録したRecord）には、再構築報告を置かない。
- `schemaVersion`は厳密に`loj-rebuild/v1alpha2`でなければならない（MUST）。ほかの値（知らない版を含む）のファイルは、処理不能として未完了とし、不合格にしない（[VAL-04](../../common/v1alpha2/03-validation.md)）。YAMLのデータモデルは[CORE-03](../../common/v1alpha2/01-overview.md)に従う。ファイルは、その`schemaVersion`のschemaに合わなければならない（MUST）。schemaは閉じており、未知のフィールドを拒否する。schemaに合わない箇所の診断の規則は、[VAL-07](../../common/v1alpha2/03-validation.md)による。
- 本報告を付けた組とは、Recordの報告を除くファイルの版が当たる[対応表](../../README.md#組み合わせて使える版)の組のうち、本版の報告を付けられる組（[再構築報告の版](../../README.md#再構築報告の版)）をいう。二つ以上の組に当たるときは、共通の型の版が最も新しい組とし、それでも二つ以上残るときは番号の最も小さい組とする。残る組は、そのRecordが持つファイルの種類の列と共通の型の版が同じであり（例えば字体注記を持たないRecordが組3と組5に当たる場合）、どれを選んでも判定は変わらない。この決め方は、L4でRecordごとに組を決める決め方（[CORE-05](../../common/v1alpha3/01-overview.md#core-05-種類ごとの版と対応表)）と同じである。本項で定めるのは、CORE-05のその項が共通の型のv1alpha3以後の組（組11・13〜15）にだけ適用され、本版の報告を付ける組3・5には適用されないためである。
- 再構築報告の検査では、本報告を付けた組がない場合（報告を除くファイルの版がどの組にも当たらない場合と、組1・4にだけ当たる場合）、[VAL-04](../../common/v1alpha2/03-validation.md)の処理不能の理由を本報告の版の診断（REBR-01）で示す。この診断は、本報告ごとに一件とし、位置は定めない。`rebuild.yaml`の`schemaVersion`が知らない値の場合は、上の知らない版の処理不能による。組に当たらない入力では、どの共通の型の版の規則を適用するかが決まらないが、再構築報告の検査の対象の`rebuild.yaml`の版は決まるためである。共通の型v1alpha3が組に当たらない理由を示すCORE-05の診断（[VAL-04](../../common/v1alpha3/03-validation.md)）は、再構築報告の検査には使わない。
- 再構築報告は正本に属するが、法令の状態のデータではない（REB-06）。
- 再構築報告だけを変える変更の種類は`metadata`とする（[CHG-01](../../common/v1alpha2/07-changes.md)）。
- 再構築報告の検査（schema、Revision・Source・ノードIDの解決、旧commitの存在（旧リポジトリを取得できる場合））は、適合レベルの外で行う。
- 共通の型のv1alpha3以後の組（組11・13〜15）では、その結果を適合レベル（L0〜L4）の結果として主張しないことは、[VAL-07](../../common/v1alpha3/03-validation.md#val-07-規則と診断)による。
- 共通の型のv1alpha2の組（組3・5）では、その結果を、法令データの適合として主張してはならない（MUST NOT）。共通の型のv1alpha2のVAL-07は、この要求を持たないためである。

## REBR-02 項目

| フィールド | 必須 | 内容 |
|---|---|---|
| `schemaVersion` | 必須 | `loj-rebuild/v1alpha2` |
| `record` | 必須 | 自身のRecordRef |
| `legacy` | 必須 | 旧リポジトリ（`repository`）と、凍結した時点の規定のブランチのcommit（`frozenAt`） |
| `sourceChecks` | 必須（空可） | 使った資料ごとの、文字情報の保持を確かめた根拠（REBR-03） |
| `mappings` | 必須（空可） | 旧commitとRevisionの対応（REBR-04） |
| `pending` | 必須（空可） | 旧リポジトリにあるが、まだ再構築していない改正（REBR-04） |
| `differences` | 必須（空可） | 原典と旧本文の間に見つかった差（REBR-05） |

- 資料は、履歴マニフェストの`sources`の`id`で参照する。再構築報告で資料を定義し直してはならない（MUST NOT）。
- 旧リポジトリのcommitは、完全なハッシュで指さなければならない（MUST）。ブランチ名・タグ名（凍結した`master`を含む）で指してはならない（MUST NOT）。
- 旧リポジトリは凍結するため、見つかった差を旧リポジトリで直してはならない（MUST NOT）。

## REBR-03 資料の確認結果

- `sourceChecks`の各項目は、`source`（Sourceの`id`）、`evidence`、任意の`note`を持つ。資料の性質（文字情報の保持）は、項目に写さず、Sourceの`glyphPreservation`（[TYPE-02](../../common/v1alpha2/05-types.md)）にだけ記録する。同じ性質を二か所に記録すると、食い違いを値の突き合わせでしか見つけられないためである。loj-rebuild/v1alpha1の再構築報告を本版に移すときは、`sourceChecks`の各項目の`glyphPreservation`を除き、その値がSourceの値と違っていれば、資料を確かめ直してSourceの値を直す。
- Sourceの`glyphPreservation`が`preserved`でない資料から起こした本文を、原典どおりと主張してはならない（MUST NOT）。その版の`text.glyphCheck`を`verified`にするには、`preserved`の資料と照合する（[GLYPH-10](../../loj-glyphs/v1alpha1/01-glyphs.md)）。
- `sourceChecks`は、旧リポジトリから移したときに、どの根拠で資料を確かめたかの記録である。確かめた時期は、必要なら`note`に書く。上の主張の禁止とGLYPH-10の条件は、Sourceの`glyphPreservation`の値で確かめる。

## REBR-04 旧commitとの対応と未再構築の改正

- `mappings`の各項目は、旧commit（`commit`）、対応するRevision（`revisions`、0件以上）、`verification`、任意の`note`を持つ。一つの旧commitが複数のRevisionに対応してもよい（MAY）。
- Revisionに対応しない旧commit（書式の修正、旧リポジトリでの誤りの訂正等）は、`revisions: []`と理由を記録する。旧commitを省略してはならない（MUST NOT）。省略すると、対応の有無を確かめたかどうかを区別できない。
- 対応は判断である。旧commitのメッセージ・日付だけを根拠に、`confirmed`にしてはならない（MUST NOT）。
- `pending`の各項目は、任意の旧commit（`commit`）、旧リポジトリでの呼び名（`label`）、再構築していない理由（`reason`。例: 「1966年以降の官報を入手していない」）を持つ。

## REBR-05 原典と旧本文の差

- `differences`の各項目は、`revision`、`class`、`legacy`（旧commitとファイルのパス）、`evidence`、`verification`を持つ。`class`ごとに次を記録する。

  | `class` | 内容 | 記録の単位 |
  |---|---|---|
  | `wording` | 文言の差（字体の差を除く） | 箇所ごと。`node`（新しい版のノードID）、`recorded`（新しい本文の該当部分）、`legacyText`（旧本文の該当部分） |
  | `structure` | 構造の差（表を箇条書きにしている、無番号の項に番号を補っている等） | 箇所ごと。`node`と説明（`note`） |
  | `omission` | 旧本文にない部分（附則の欠落等） | 箇所ごと。`node`または対象範囲（`scope`） |
  | `glyph` | 字体だけの差（原典の旧字体を、旧本文が新字体にしている等） | 版ごとに1件。件数（`count`）と、任意の例（`examples`） |

- `class`が`glyph`でない項目は、`count`・`examples`を持ってはならない（MUST NOT）。件数で記録するのは字体の差だけである。
- 字体だけの差かどうかは、派生処理（新字体への変換）で両方をそろえた結果を比べて判定してよい（MAY）。派生処理の結果は、本文に書き戻さない（[CHAR-05](../../common/v1alpha2/02-characters.md)）。
- 差の原因が分からないもの（例: 官報正誤による差か、旧データの誤りか）は`verification: unverified`とし、理由に確かめていない点を書く。原因が分かるまで、旧データの誤りと決めつけてはならない（MUST NOT）。
