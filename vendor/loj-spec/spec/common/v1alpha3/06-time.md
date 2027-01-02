# 時点値

公布・施行・適用開始・失効等の法的な時点は、時点値（TimePoint）で表す。

## TIME-01 時点値の状態

| `state` | 意味 | 必須のフィールド | 例 |
|---|---|---|---|
| `date` | 日が確定している | `value`、`raw`、`precision`、`evidence`、`verification` | 平成十九年一月一日 |
| `derived` | 基準の時点から規則により計算する | `rule`、`base`、`raw`、`evidence`、`verification` | 公布の日から起算して三十日を経過した日 |
| `pending` | 法令上まだ定まっていない | `raw`、`delegation`、`evidence`、`verification` | 政令で定める日、条約が効力を生ずる日 |
| `unknown` | 調査上不明 | `reason` | 原典未取得 |
| `notApplicable` | 該当しない | `reason` | 公布行為を伴わない状態 |

- 時点値は、状態ごとの必須のフィールドを持たなければならない（MUST）。
- `pending`・`unknown`・`notApplicable`に`value`を、`derived`以外の状態に`rule`・`calc`・`base`を、`unknown`・`notApplicable`に`raw`を、`pending`に`determinedBy`を置いてはならない（MUST NOT）。確定させた根拠（`determinedBy`）は、確定して`date`とした時点値が持つ（TIME-04）。

## TIME-02 date

- `value`はグレゴリオ暦の日付で、`precision`（`day`／`month`／`year`）に合わせた書式（`YYYY-MM-DD`／`YYYY-MM`／`YYYY`）で書かなければならない（MUST）。
- `raw`に原表記（和暦・漢数字等）を保存し、グレゴリオ暦の値で置き換えてはならない（MUST NOT）。
- 精度が日に満たない値は確定日ではない。確定日でない時点値を確定日として順序の比較に使わないことは、[TIME-03](#time-03-derivedとcalc)による。
- 暦や精度が不明な値を、推定で`date`にしてはならない（MUST NOT）。
- グレゴリオ暦への換算は、明治6年1月1日以後の日付に限って必須とする。それより前の日付の換算規則は本版では定めない。換算の根拠を示せない日付を推定で`date`にせず、`unknown`とし、原表記を`reason`に書く。

## TIME-03 derivedとcalc

- `rule`は計算規則の原文、`base`は基準となる時点値である。
- 確定日とは、精度が日の`date`、または`base`が確定日である`derived`をいう。これ以外の時点値（精度が月・年の`date`、`pending`、`unknown`、`notApplicable`、`base`が確定日でない`derived`）は、確定日ではない。
- 時点の区間とは、精度が月の`date`ではその月の最初の日から最後の日まで、精度が年の`date`ではその年の1月1日から12月31日まで、確定日ではその日だけの日付の範囲をいう。`pending`、`unknown`、`notApplicable`と、`base`が確定日でない`derived`は、区間を持たない。
  - 二つの時点を区間で比べるときは、一方の区間の最後の日が他方の区間の最初の日より前であれば、前者を先とする。区間が重なれば、順序は決まらない。
  - 区間の比較は、区間の両端の確定した日付だけで順序を決めるものであり、確定日でない時点を確定日とみなすこと（本要件が禁じる）には当たらない。確定日の定義は変えない。
  - 区間の比較をどの検査に使うかは、使う要件が定める（例: [CLREF-02](11-clause-references.md)の条項参照の候補）。一致を比べる検査（[XREF-03](10-cross-record.md)等）には使わない。
- 二つの時点の一致を比べる検査（[XREF-03](10-cross-record.md)、[XREF-06](10-cross-record.md)）では、両方が確定日であるときだけ日付を比べる。食い違えば違反とし、一方が確定日でなければ判定不能とする。どちらも、その検査の要件の規則で報告する。
- `base`が確定日なら、計算結果の日付を`YYYY-MM-DD`の書式で`value`に書かなければならない（MUST）。`base`が確定日でないなら、`value`を書いてはならない（MUST NOT）。
- `derived`は、任意の`calc`で計算を機械が読める形で示せる（MAY）。`rule`が下の表の`calc`のいずれかで表せるなら、`calc`を書くべきである（SHOULD）。`calc`のない`derived`の`value`は計算結果と比べられないためである。表せるかは入力者の判断であり、機械では確かめない。

  | `calc` | 意味 | 原文の例 | 計算 |
  |---|---|---|---|
  | `{op: sameDay}` | 基準の時点と同じ日 | 公布の日から施行する | 基準の日 |
  | `{op: nextDay}` | 基準の時点の翌日 | この法律の施行の日の翌日から施行する | 基準の日の翌日 |
  | `{op: afterElapsed, unit: day, count: N}` | 基準の日から起算してN日を経過した日 | 公布の日から起算して三十日を経過した日から施行する | 基準の日を1日目として数え、N日目の翌日（基準の日＋N日） |
  | `{op: afterElapsed, unit: month, count: N}`、`unit: year` | 基準の日から起算してNか月（N年）を経過した日 | 公布の日から起算して六月を経過した日から施行する | 暦に従って計算し（民法第143条）、期間の末日の翌日 |

- `calc`があり、`base`が確定日なら、`value`は`calc`による計算結果と一致しなければならない（MUST）。`calc`がない`derived`の`value`は、計算結果との一致を検査しない。実装は、検査しなかったことを警告（`class: warning`）として報告してよい（MAY）。この報告は判定不能（`undetermined`）ではなく、結果を未完了にしない（[VAL-04](03-validation.md)）。
- 確定日でない時点値（上の定義による）を、確定日として順序の比較に使ってはならない（MUST NOT）。
- `calc`は`rule`の代わりにしない。`calc`と`rule`の対応は入力者の判断であり、L3の原典照合で確かめる。
- （補足）「明治三十一年六月三十日マテ之ヲ施行セス」のように、施行しない期間の末日だけを定め、その期間が過ぎて施行されたときは、施行の日を直接定めた文言がないが、末日を`base`とする`derived`とし、`rule`に原文を、`calc`に`{op: nextDay}`を書いて表せる。この書き方は、記録をそろえるための説明であり、新しい要求を加えず、検査の結果を変えない。
- 期日が別に定まる規則（「…から起算して一年を超えない範囲内において政令で定める日」等）は、`derived`ではなく`pending`である。

## TIME-04 pendingと確定

- `pending`は、定め方の原文を`raw`に、委任先・条件を`delegation`（原文と出典）に持つ。
- `pending`の時点が法令上確定した場合は、`state: date`とし、確定前の定め方を`delegation`に、確定させた根拠（施行期日政令等のRecordと出典）を`determinedBy`に保持しなければならない（MUST）。確定前の値を消してはならない（MUST NOT）。
- `determinedBy`を持つ時点値は、`delegation`を持たなければならない（MUST）。
- `determinedBy`の`record`（RecordRef）は、登録台帳に登録した施行期日政令等のRecordを指す。根拠の法令が登録台帳になければ、`notCollected`のRecordとして登録して指し、未登録を表す仮の値を置かない（[TYPE-01](05-types.md#type-01-recordref)）。

## TIME-05 unknownとnotApplicable

- `unknown`の`reason`には、不明の理由（未調査、資料不足、判読不能、資料間不一致）を書く。確認した資料の範囲を`surveyed`（Evidenceの一覧）に書くことを推奨する（SHOULD）。
- `notApplicable`の`reason`には、該当しないと判断した根拠を書く。

## TIME-06 時点値の確認状態と出典

- すべての時点値は、確認状態（`verification`）と出典（`evidence`）を持てる。確認済みの時点値も確認状態を持つ主張であり、確認済みの条件は[TYPE-05](05-types.md)による。
- 時点値の誤りの訂正は、時点値の上書きと、記録版の履歴（`metadata`の変更、[CHG-01](07-changes.md)）で追跡する。

## TIME-07 sameAs

- 時点値は、任意の`sameAs`（`record`と`revision`）で、同じ時点を定める他のRecordのRevisionを指せる（MAY）。例: 「特例法の施行の日」は、特例法の最初のRevisionの施行時点と同じ。
- `sameAs`があっても、時点値自身の状態・値・原表記を省略してはならない（MUST NOT）。参照先のRecordを収録していない場合にも、時点が分かるようにするためである。
- 参照先との一致は、L4の時点の整合（[XREF-03](10-cross-record.md)）で検査する。
