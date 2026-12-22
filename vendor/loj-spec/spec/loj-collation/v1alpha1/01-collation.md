# loj-collation/v1alpha1 — 照合記録

## COLL-01 ファイルと項目

- 本文を持つRevisionについて、正本の`versions/<revision_id>/collation.yaml`に照合記録を一つ置いてよい（MAY）。履歴の`text.sources`は版全体の出典であり、照合記録への参照を加えない。記録だけの変更は[CHG-01](../../common/v1alpha3/07-changes.md)の`metadata`に当たる。版を加える変更（`revisionAdd`）と、本文を直す変更（`correction`・`officialCorrection`・`restoration`）では、加えた版・宣言した版の照合記録を、従属するファイルとして同じcommitで加え・直せる（[CHG-02](../../common/v1alpha3/07-changes.md#chg-02-種類ごとの検査)）。
- `schemaVersion`の値は`loj-collation/v1alpha1`とする。値の厳密な一致、[schema](../../../schemas/loj-collation/v1alpha1/collation.schema.json)への適合、YAMLのデータモデルは[CORE-02・CORE-03](../../common/v1alpha3/01-overview.md)、ほかの値（知らない版を含む）の処理不能は[VAL-04](../../common/v1alpha3/03-validation.md)、schemaに合わない箇所の診断の規則は[VAL-07](../../common/v1alpha3/03-validation.md)による。schemaは閉じており、未知のフィールドを拒否する。本要件は、これらの違反と処理不能の理由を報告する規則である。処理不能の照合記録の版では、原典照合で項目を読まず、すべてのノードが判定不能（`unprocessableCollation`）になる（[SRCM-01](../../common/v1alpha3/12-source-match.md#srcm-01-l3の原典照合)）。
- `entries`の各項目は、同じ版の完全なノードIDの一覧`nodes`、出典の一覧`evidence`と、その箇所で照合した主張の確認状態`verification`を持たなければならない（MUST）。
- 一つのノードを、二つ以上の項目の`nodes`に挙げてはならない（MUST NOT）。挙げたノードは、どの項目にも対応させず、[原典照合](../../common/v1alpha3/12-source-match.md#srcm-01-l3の原典照合)で判定不能（`duplicateEntry`）とする。
- `nodes`の各ノードは、同じ記録版にある当該版の意味ASTになければならない（MUST）。この検査は版の意味ASTを使う。版がL1不合格で意味ASTを得られないときの扱いは、[VAL-02](../../common/v1alpha3/03-validation.md#val-02-独立した判定)による（存在を判定せず、その版の原典照合は判定不能である）。
- 本要件の違反（上の二つ）は、L3の原典照合（`sourceMatch`）の区分で、本要件の規則の`error`の診断として、違反のノードごとに一件報告する（重複は、いくつの項目に挙げても重複したノードごとに一件。一つの項目の`nodes`の中の重複はschemaで拒否する。意味ASTにないノードはそのノードごと）。違反のある項目に挙げたほかのノード、ほかの項目、ほかのノードの照合は続ける。
- [Evidence](../../common/v1alpha3/05-types.md)は同じ記録版の履歴のSourceを指す（Sourceの解決は[TYPE-03](../../common/v1alpha3/05-types.md)による）。入力者は、照合した箇所が頁をまたぐときは両方の頁の実体を、正誤による訂正を反映した箇所では公布の原典と官報正誤の双方を、Evidenceに挙げなければならない（MUST）。箇所と資料の対応はデータだけから判定できないので、機械で検査せず、原典照合で人が確かめる。
- 任意の`transcription`は、一つのノードだけを挙げた項目に置き、人が原典から翻字した`display`と`text`を持つ（二つ以上のノードを挙げた項目に置けないことは、schemaで検査する）。翻字のない側は空文字列とする。入力者は、翻字を本文と同じ[改行と字間](../../v1alpha4/03-markdown.md)と[字の選択](../../loj-glyphs/v1alpha3/01-glyphs.md)で書かなければならない（MUST）。この書き方は、比較の結果の差として現れるほかは機械で検査しない。OCR出力それ自体を比較の基準にしない。比較は[SRCM-03](../../common/v1alpha3/12-source-match.md#srcm-03-文字の比較)による。
