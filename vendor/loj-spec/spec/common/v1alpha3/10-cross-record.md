# Record間の検査（L4）

L4「他法令との参照整合性」の検査を、Record間の参照について定める。区分と結果の値は[VAL-06](03-validation.md)による。

## XREF-01 関係の解決

- 関係（改正・廃止・全部改正等）の起点・終点のRecordを、登録台帳で解決できるかを検査する。他の登録空間のRecordは、登録空間とRecord IDの組で解決する。本版の入力は一つの登録台帳だけなので、他の登録空間のRecordは未取得になる（[VAL-03](03-validation.md)）。
- 解決の対象はRecordであり、リポジトリの存在ではない。本文を収録していないRecordも、登録台帳にあれば解決済みとする。
- 統合したRecordへの参照は統合先へ解決する。分割したRecordへの参照は候補を返し、解決済みにしてはならない（MUST NOT）。
- 分割したRecordへの参照の結果は、候補（`candidates`）とする。候補の参照は、登録台帳の`replacedBy`（[REG-02](../../loj-registry/v1alpha3/01-registry.md)）の各項目の`record`を、その確認状態によらず候補のRecordとして挙げる（`candidates`）。候補はRecordであり、Revisionや固定参照ではない。候補のRecordを、さらに統合先等へ解決しない。候補以外の結果の参照は、`candidates`を持たない。
- 候補の参照は、判定不能として報告する（[VAL-04](03-validation.md)の表で区分の結果を未完了にする）。確定した関係が分割したRecordを参照していても、違反にしない。どの候補が関係の起点・終点に当たるかは、登録台帳からは決まらないためである。
- 登録台帳で`status: withdrawn`（[REG-02](../../loj-registry/v1alpha3/01-registry.md)）のRecordを、不存在確認済みのRecordとする。確定した関係（`status: active`で、`verification.state`が`confirmed`の関係）が、起点または終点に不存在確認済みのRecordを参照している場合は、違反とする。
- 登録台帳にないRecord IDは、不存在確認済みとせず、未取得として報告する。登録台帳が網羅的である保証はないためである。未取得の参照（登録台帳にないIDと、登録台帳を取得できない場合）の扱いは、[VAL-04](03-validation.md#val-04-結果の値)による。

## XREF-02 関係の整合

- 起点（`origin: totalRevision`）のRevisionの`totallyRevises: {record, relation}`（[HIST-04](../../loj-history/v1alpha1/01-history.md)）が指す関係を、指されたRecordの履歴マニフェストで解決し、次のすべてを満たすかを検査する。
  - 指す`id`の関係が存在する。
  - 関係の`type`が`totallyRevises`である。
  - 関係の`status`が`active`である。
  - 関係の`from`が、当該`totallyRevises`を持つRevisionの属する履歴マニフェストのRecord（全部改正後のRecord）である。
- `from`が同じRecordかは、`from`を[XREF-01](#xref-01-関係の解決)で解決した結果で決める。統合したRecordは、統合先と同じRecordとして扱う。分割したRecordに解決した場合は、判定不能として報告する（[VAL-04](03-validation.md)の表で区分の結果を未完了にする）。
- いずれかを満たさなければ違反とする。指されたRecordの履歴マニフェストを取得できない場合は、未取得として報告する。
- 起点の側には関係への参照を記録しない（[HIST-03](../../loj-history/v1alpha1/01-history.md)）。本版で、関係と起点の記録を比べるのは、本要件の全部改正の対応だけである。関係の対象範囲は、比べる相手がないため検査しない。

## XREF-03 時点の整合

- 時点値の`sameAs`（[TIME-07](06-time.md)）が指すRevisionを解決し、両方の時点を比べる。
- 二つの時点は、[TIME-03](06-time.md#time-03-derivedとcalc)の一致の比べ方で比べる。参照先のRecordを収録していない場合は、未取得として報告する。

## XREF-04 条項参照の解決

- L4の区分`clauseReference`は、入力の登録台帳の各Recordについて、参照元として入力した履歴に属する全版パッケージにある[条項参照の印](../../v1alpha4/08-references.md)を対象とする。各印を次の順に判定し、印ごとの結果を報告しなければならない（MUST）。印がなければ対象なしとする。本文が`absent`の版には版パッケージがなく、印を探す対象には含めない。収録済みの参照元の本文を取得できず印の有無を確認できないときは、対象なしとせず判定不能とする。
- 参照元のL1の意味ASTで、語句を持つノードと位置を得る。構文・配置違反はL1に属する。参照元のL1が合格せず位置を得られない場合（表示語句が空の場合を含む）は、区分に判定不能を報告し、その印の結果は列挙しない。
- 印の`result`が`resolved`なら解決済みである。`nonexistent`（不存在確認済みのRecord）、`withdrawn`（撤回した版）、`self`（自身への誤った指定）、`missing`（ノードの不存在）、`invalidTarget`（種類・範囲の違反）は違反（`error`）とする。`unavailable`（未取得）、`noText`（本文なし）、`invalidAst`（参照先のL1不合格）、`uncertainTime`（時点または候補を確定できない）、`candidates`（分割または候補の結果が異なる）は判定不能（`undetermined`）とする。診断の規則は各段階の要件とし、区分の結果は[VAL-04](03-validation.md)による。
- 報告の`clauseReferences`には印ごとに次を記録する。上記の位置を得られない場合を除き、印を落としたり、同じリンク先をまとめたりしてはならない（MUST NOT）。
  - `from`は参照元の`space`、`record`（ID）、`revision`と、[REF-07](../../v1alpha4/08-references.md)と同じ`node`、`offset`、`length`である。両方の種類の印を表示語句に置き換えた後、子を除いた自身の本文の先頭から数える。登録空間の識別子が入力にないときだけ`space`を省く。
  - `target`はCommonMarkが解いたリンク先の`lojxref:`より後の文字列である。`result`に加え、解決に使ったRecord ID（統合先を含む）を`records`、候補のrevision_idを`revisions`に重複なく列挙する。該当がなければ空配列とする。Recordの分割では分割元と分割先を`records`に、版の分割では分割先を`revisions`に列挙する。
  - `snapshots`は判定に使った登録台帳・参照元・参照先の記録版（`repository`と完全な`commit`）の集合である。記録版を特定できない入力では判明したものだけを挙げ、適合の主張の制限は[VAL-03](03-validation.md)による。

## XREF-05 表示の整合

- 版パッケージの`law.number`（[MAN-01](../../v1alpha4/02-manifest.md)）を、登録台帳の採用中の番号主張（[REG-03](../../loj-registry/v1alpha3/01-registry.md)）と比べる。対象は、Recordの法令リポジトリのすべての版パッケージとする。
- 採用中の主張の`state`が`exists`または`illegible`の場合、`law.number`は、`raw`と一致するか、`structured.period.raw`の後に区切りを入れずに`raw`を続けた文字列と一致しなければならない（`structured.period`がなければ、`raw`との一致だけを見る）。一致しない場合（`law.number`が`null`の場合を含む）は、警告とする。
- 採用中の主張の`state`が`nonexistent`または`unknown`の場合、`law.number`が`null`でなければ、警告とする。
- 採用中の主張がない場合と、採用中の主張の`state`が`conflicting`の場合は、判定しない。
- 表示用の値の誤りであり、不合格にしない。字は正規化せずに比べる。

## XREF-06 公布の時点の整合

- 同じ起点のRecord（`from`）を持つ関係が、複数のRecordの履歴マニフェストにある場合に、関係の`promulgated`（[HIST-03](../../loj-history/v1alpha1/01-history.md)）を比べる。一つの改正法令の公布の時点は一つだからである。
- 起点が同じかは、`from`を[XREF-01](#xref-01-関係の解決)で解決した結果（登録空間とRecord IDの組。統合したRecordは統合先）で決める。分割したRecordに解決した関係は、比べない。
- 二つの`promulgated`は、[TIME-03](06-time.md#time-03-derivedとcalc)の一致の比べ方で比べる。一方だけが`promulgated`を持つ場合と、比べる関係のRecordを収録していない場合は、判定しない。
- 撤回した関係（`status: retracted`）は比べない。同じRecordの履歴マニフェストの中の関係どうしも、本要件では比べない。

## XREF-07 条項参照のRecordと指定した版

- 印のRecord IDを同じ登録空間で[XREF-01](#xref-01-関係の解決)の手順で解決する。台帳または登録がなければ`unavailable`、登録の撤回は`nonexistent`、分割は`candidates`として止める。統合は統合先をたどる。
- 統合先を含めて自身のRecordを指すときは、別の版を明記しなければならない（MUST）。版の省略と同じ版の指定は`self`とする。版もノードもない他Recordへの印はこの段階で`resolved`とする。廃止によって登録は失われない。
- 必要な履歴が得られなければ`unavailable`とする。版を指定したときは施行の時点を問わず、指定した版を調べる。履歴にないIDは`unavailable`、撤回は`withdrawn`、分割は`candidates`である。統合は統合先をたどり、元の指定を`target`に残す。統合先が自身の同じ版なら`self`とする。有効な版を一つ得たときはその版を候補とし、ノードの指定がなければ`resolved`とする。

## XREF-08 版を省いた条項参照の候補

- 版を省きノードを指定した印では、参照元の版の施行の時点をTとする。Tが[確定日](06-time.md)でなければ`uncertainTime`とする。
- 参照先の各`status: active`の版が、T以前に施行されたか、Tより後に施行されたかを、次の順に決める。
  1. 施行の時点が確定日の版は、日付でTと比べる。Tと同じ日はT以前とする。
  2. 施行の時点が精度が月・年の`date`の版は、その時点の区間（[TIME-03](06-time.md)）でTと比べる。区間の最後の日がT以前ならT以前、区間の最初の日がTより後ならTより後とする。区間がTを含めば、ここでは決まらない。
  3. 1・2で決まらない版のうち、1・2でT以前と決まった版の基礎状態（[HIST-04](../../loj-history/v1alpha1/01-history.md)を推移的にたどったもの）になっている版は、T以前に施行されたかによらず候補にならないので、前後を決めずに候補から除く。例えば、施行の時点が確定日でない収録開始の起点（`origin: coverageStart`）は、その後の版がT以前に施行されていれば比べない。
  4. 1〜3で決まらない版のうち、施行の時点が`pending`の版は、Tより後とする。施行の日が法令上まだ定まっておらず、その記録版の時点で施行されていないためである。施行の日が定まって`date`に更新された記録版では、1・2で比べ直す。
  5. 1〜4で決まらない版のうち、1・2・4または本項でTより後と決まった版を基礎状態（推移的にたどったもの）とする版は、Tより後とする。基礎状態より前に施行される版は、順序の検査（HIST-06）で警告する扱いであり、候補の決定ではその順序を前提とする。
  6. 1〜5で決まらない版（`unknown`、`notApplicable`、`base`が確定日でない`derived`、区間がTを含む版等）が一つでもあれば、ほかの版の前後によらず`uncertainTime`とし、候補を挙げない（`revisions`は空とする）。
- 参照先のactiveの版でT以前に施行されたものを集め、その中で、集めた版のうちの他の版の基礎状態（[HIST-04](../../loj-history/v1alpha1/01-history.md)を推移的にたどったもの）になっている版を除く。Tより後に施行された版の基礎状態であることでは除かない。残ったすべての版を候補としなければならない（MUST）。空なら`uncertainTime`とする。適用関係で絞らず、`unsurveyed`も含める。この手順は印の内部の判定に限り、[HIST-07](../../loj-history/v1alpha1/01-history.md)の一般の時点照会を定めない。
- 候補ごとにノードを調べる。すべて同じ結果ならその値とし、異なれば`candidates`とする。候補別の違反や判定不能で区分を重ねて判定しない。結果が分かれたときの診断は本要件による。

## XREF-09 条項参照のノードと期間中の変化

- 各候補の版パッケージのL1を本検査の中で判定し、その意味ASTを使う。本文が`absent`なら`noText`、取得できなければ`unavailable`、L1が不合格なら`invalidAst`とする。`partial`の`gaps`でScopeの`nodes`が示す欠落に対象が重なる場合と、`text`だけで重なりを決められない場合は`noText`とする。欠落と不存在を区別する。
- 参照先の`law.id`で完全なIDを作り、[REF-04〜06](../../v1alpha4/08-references.md)と同じく、両端の存在、対象にできる種類、範囲の親・種類・順を調べる。不在は`missing`、種類または範囲の誤りは`invalidTarget`、ほかは`resolved`である。範囲の削除条の中の一条を補わない。解決した対象が削除条（`status: deleted`）なら警告（`warning`）を付ける。
- 版を省いた印がTで解決したときは、参照元の版を直接の基礎状態とするactiveの版の施行日のうち最初の日を上限とする。後続がなければ上限はない。上限が確定しないときは後の変化を推定しない。Tより後、上限より前に施行された参照先のactiveの後続版（候補に由来し施行日が確定した版）ごとに、対象がなくなるか削除条になった場合は警告を報告しなければならない（MUST）。この再検査で印や区分の結果を変えず、後続版をTの候補に加えない。
