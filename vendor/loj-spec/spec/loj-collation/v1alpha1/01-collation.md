# loj-collation/v1alpha1 — 照合記録

## COLL-01 ファイルと項目

- 本文を持つRevisionについて、正本の`versions/<revision_id>/collation.yaml`に照合記録を一つ置いてよい（MAY）。履歴の`text.sources`は版全体の出典であり、照合記録への参照を加えない。記録だけの変更は[CHG-01](../../common/v1alpha3/07-changes.md)の`metadata`に当たる。
- `schemaVersion`は`loj-collation/v1alpha1`とし、[schema](../../../schemas/loj-collation/v1alpha1/collation.schema.json)と[共通のYAML](../../common/v1alpha3/01-overview.md)に従う。未知の版は[VAL-04](../../common/v1alpha3/03-validation.md)の処理不能とする。
- `entries`の各項目は、同じ版の完全なノードIDの一覧`nodes`、出典の一覧`evidence`と、その箇所で照合した主張の確認状態`verification`を持たなければならない（MUST）。一つのノードを複数の項目に書かない。同じ記録版の意味ASTにないノードは違反である。L1不合格でASTがなければ存在の判定はできない。
- [Evidence](../../common/v1alpha3/05-types.md)は同じ記録版の履歴のSourceを指す。頁をまたぐときは両方の実体を挙げる。正誤による訂正では、公布の原典と官報正誤の双方を挙げる。
- 任意の`transcription`は、一つのノードだけを挙げた項目で、人が原典から翻字した`display`と`text`を持つ。空の側は空文字列とする。翻字は本文と同じ[改行と字間](../../v1alpha4/03-markdown.md)と[字の選択](../../loj-glyphs/v1alpha3/01-glyphs.md)による。OCR出力それ自体を比較の基準にしない。比較は[SRCM-01](../../common/v1alpha3/03-validation.md#srcm-01-l3の原典照合)による。
