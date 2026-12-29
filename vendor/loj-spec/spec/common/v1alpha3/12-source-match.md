# L3の原典照合

L3の区分`sourceMatch`（[VAL-05](03-validation.md#val-05-l3の区分と主張)）で、版の本文と固定した原典資料の一致を確かめる手順を定める。SRCM-01が対象と区分の結果を、SRCM-02〜SRCM-04が照合記録との対応、文字の比較、記録を定める。

## SRCM-01 L3の原典照合

- `sourceMatch`は一つのRecordの全Revisionを調べる。本文が`absent`の版を除く。`partial`の欠落範囲は対象外である。原典照合は版の意味ASTを使う。本文があるのにL1不合格で意味ASTを得られない版の扱いは、[VAL-02](03-validation.md#val-02-独立した判定)による（判定不能）。
- 欠落範囲に当たるノードは、版の`text.gaps`（[HIST-08](../../loj-history/v1alpha2/01-history.md)）のScopeの`nodes`に挙げたノードと、その子孫とする。範囲の削除条のID（例: `main/article/66:68`）は一つのノードであり、そのノードと子孫だけを除く。版の意味ASTにないノードを挙げた項目は、除くノードがない。ノードの本文の一部だけが欠落する場合も、そのノードを挙げれば、ノード全体を除く。祖先は、子を除いた自身の`display`と本文が収録されているので、対象に残す。欠落範囲に当たるノードは`sourceMatch.nodes`に記録しない。
- `nodes`を持たないScopeが`gaps`に一つでもある版は、欠落範囲に当たるノードを機械で決められないので、その版の対象のすべてのノード（ほかのScopeの`nodes`で欠落範囲に当たるとしたノードを除く）を判定不能（`unresolvedGap`）とし、ノードを推測しない。条項参照で欠落との重なりを決められない場合を`noText`とする規則（[CLREF-03](11-clause-references.md)）と同じ考え方である。
- [意味AST](../../v1alpha4/06-semantic-model.md)の各ノードのうち、空でない`display`または自身の本文を持つものを対象とする。Lawの表題、条・附則・附属資料等の見出し、表示番号も含む。子を除いた自身の`text`の片を出現順に連結する。印は表示語句だけが残る。ルビは親字だけが`text`に残り、ノードの`rubies`（[RUBY-02](../../v1alpha4/11-ruby.md#ruby-02-ルビの意味ast)）を別に比べる。マーカーや見出しの記号を補わない。
- 各ノードは、照合記録の項目と資料の実体（[SRCM-02](#srcm-02-照合記録の項目と資料の実体)）を確かめ、文字を比較（[SRCM-03](#srcm-03-文字の比較)）して、結果を記録する（[SRCM-04](#srcm-04-原典照合の記録)）。
- `display`、`text`、ルビの比較（SRCM-03）がすべて一致すれば`match`とする。確かめられた差が一つでもあれば`mismatch`（違反）とし、判定不能の箇所もある場合に優先する。
- 不一致は本要件の`error`、判定不能は`undetermined`の診断とする。判定不能の理由を決める[SRCM-02](#srcm-02-照合記録の項目と資料の実体)・[SRCM-03](#srcm-03-文字の比較)と、結果を記録する[SRCM-04](#srcm-04-原典照合の記録)による判定も、本要件の規則で報告する。照合記録そのものの違反（ノードの重複、意味ASTにないノード）は、本区分でCOLL-01の`error`として報告する（[COLL-01](../../loj-collation/v1alpha1/01-collation.md)）。版ごとに診断をまとめ、全版を通して[VAL-04](03-validation.md#val-04-結果の値)により区分を判定する。一部の対象だけを比較できた区分は、違反がなければVAL-04の表で未完了となり、合格にならない。

## SRCM-02 照合記録の項目と資料の実体

- 各ノードに[照合記録](../../loj-collation/v1alpha1/01-collation.md)の項目を対応させる。照合記録のファイルが処理不能（知らない`schemaVersion`等。[VAL-04](03-validation.md#val-04-結果の値)）の版では、項目を読まず、その版の対象のすべてのノードを`unprocessableCollation`とする。ファイルがない版も含め、項目がなければ`missingEntry`、二つ以上の項目が挙げるノードは対応させずに`duplicateEntry`（[COLL-01](../../loj-collation/v1alpha1/01-collation.md)）、項目のEvidenceのうち一つでも`artifacts`の指定を欠けば、Sourceに実体が一つだけでも推定せず`unfixed`とする。従来の履歴の`uri`や`fixed`の文字列だけでは固定にならない。照合記録のない組では、本文のある版を合格にしない。
- 一つの項目に挙げたすべての実体を[TYPE-02](05-types.md)で確かめる。一つでも取得できなければ`unavailable`、ハッシュが一致しなければ`digestMismatch`とする。解けていない`text.variances`にかかるノードは`variance`とする。これらの理由のあるノードは判定不能（`undetermined`）である。他のノードの比較は続ける。

## SRCM-03 文字の比較

- 翻字がないときは、照合記録の`verification.state`が`confirmed`なら確認済み（`confirmed`）、それ以外は判定不能（`unverified`）とする。
- 翻字があるときは`display`と`text`をそれぞれ比較する。両側のCRLFだけをLFに替え、ほかはコードポイント列を変えずに比べなければならない（MUST）。単独のCR、空白、改行の有無、互換漢字、異体字セレクタの差を保つ。比較には、[CHAR-05](02-characters.md#char-05-派生処理の分離)の派生処理のうち、Unicode正規化、字体変換、踊り字の展開を使わない。`ambiguous`でも本文に選んだ字を使う。
- 本文の〓は、その位置と記録した字に対応する[字体注記](../../loj-glyphs/v1alpha3/01-glyphs.md)がなければ判定不能（`unsupportedGlyph`）である。裏付けがあれば〓のまま比べる。翻字の〓に対して本文に字があり、対応する`illegible`・`basis: otherSource`の注記があれば、その注記の出典をその字の照合箇所とする。読めた資料を含む各出典の実体が固定・取得できて一致したときだけ補った字を採る。注記のEvidenceのうち一つでも実体の指定を欠く場合は、照合記録の項目の対応（[SRCM-02](#srcm-02-照合記録の項目と資料の実体)）と同じく`unfixed`、実体を取得できない・ハッシュが一致しない場合は、実体の確かめ（SRCM-02）と同じく`unavailable`・`digestMismatch`として、判定不能とする。注記がなければ通常の差である。注記の種類や翻字が画像に合うかは人が確かめる。
- 翻字があるときは、ノードの`rubies`と翻字の`rubies`も比べなければならない（MUST）。翻字に`rubies`がなければ、翻字にルビはないものとする。
  - ルビは、`text`が一致したノードでだけ比べる。`text`に差があるか判定不能のノードでは、位置と親字の対応を決められないためである。そのノードの本文の側の結果は、`text`の比較で決まる。
  - ルビの位置と親字は、`text`の比較で両側のCRLFをLFに替え、補った字を採った後の文字列での値に直して比べる。両側の位置と親字が同じ項目を対応させ、一つの項目は一度だけ対応させる。同じ位置と親字の項目が翻字に二つ以上あれば、一覧で最初のものを対応させ、残りを対応する項目のないルビとする。
  - 対応したルビの字は、`text`と同じ方法で比べる。ルビの〓の裏付けと、ルビに補った字の出典には、`field: ruby`の字体注記を使う。対応する項目のない側のルビは差とする。このため、ルビの字が同じでも、親字の範囲が違えば差になる。

## SRCM-04 原典照合の記録

判定不能のノードには、当てはまる最初の行の`reason`を付ける。資料がなく比較に進めない場合は、文字の差を推定しない。

| reason | 判定不能の理由 |
|---|---|
| `unresolvedGap` | 版の欠落範囲が`nodes`を持たず、ノードが欠落範囲に当たるかを決められない |
| `unprocessableCollation` | 照合記録のファイルが処理不能で、項目を読めない（[VAL-04](03-validation.md#val-04-結果の値)。理由の診断はCOLL-01） |
| `missingEntry` | ノードを挙げた照合記録の項目がない |
| `duplicateEntry` | 二つ以上の照合記録の項目がノードを挙げている（[COLL-01](../../loj-collation/v1alpha1/01-collation.md)） |
| `unfixed` | 必要な出典の一つ以上に実体の指定がない |
| `digestMismatch` | 得た実体のハッシュが異なる（保存先の欠陥であり、記録の違反にしない。[TYPE-02](05-types.md)） |
| `unavailable` | 指定された実体を取得できない |
| `variance` | 資料間の食い違いが解けていない |
| `unsupportedGlyph` | 本文の〓に対応する注記がない |
| `unverified` | 翻字がなく、人の確認も確定していない |

- `sourceMatch.nodes`に各対象の`revision`、`node`、`result`と、判定不能のときは`reason`を一度ずつ記録する。実際に外部取得を行ったかを`networkUsed`で示す。合格を主張するときは、翻字との一致数`matched`と人の確認だけの数`confirmed`を併記しなければならない（MUST）。この二つの数はRecord全体で数える。
- 不一致の診断（[SRCM-01](#srcm-01-l3の原典照合)の規則の`error`）の`difference`には、`revision`、`node`、`field`（`display`、`text`または`ruby`）、比較した本文の先頭から0始まりのコードポイント位置`offset`と本文側の長さ`length`、両側の文字列`recorded`・`transcription`、資料・箇所・digestを含む`evidence`を挙げる。各フィールドで最長の共通接頭部を除き、残りから最長の共通接尾部を除いた区間を一件として報告する。`field: ruby`では、差のあるルビ（SRCM-03で対応する項目がないものを含む）ごとに一件とし、`offset`と`length`を親字の位置と長さ、`recorded`・`transcription`を各側のルビの全体（ルビがない側は空文字列）とする。`kind`は、両側のルビから共通の接頭部と接尾部を除いた部分で、次の規則により決める。`kind`は、差に異体字セレクタを含めば`variationSelector`、次に互換漢字を含めば`compatibility`、本文側が空なら`insertion`、翻字側が空なら`deletion`、ほかは`replacement`とする。
