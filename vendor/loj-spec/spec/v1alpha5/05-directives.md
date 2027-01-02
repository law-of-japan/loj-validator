# HTMLコメントのマーカー

## DIR-01 マーカーの字句

- [マーカーの文法](../../grammar/v1alpha5/directives.ebnf)の開始・終了のマーカーを、単独の行で使わなければならない（MUST）。
- 次のマーカーだけを認める。名前は小文字とする。

  | マーカー | 必須の属性 | 任意の属性 | 要件 |
  |---|---|---|---|
  | `paragraph` | `number` | `numbering`（`explicit`／`implicit`）、`caption`（`present`）、`display-length`、`status`（`deleted`） | [PARA-01](09-structures.md)、[PARA-02](09-structures.md)、[DISP-01](#disp-01-表示番号)、[DISP-02](#disp-02-削除した項号細分) |
  | `item` | `number` | `display-length`、`status`（`deleted`） | [DISP-01](#disp-01-表示番号)、[DISP-02](#disp-02-削除した項号細分) |
  | `subitem` | `level`、`number` | `display-length`、`status`（`deleted`） | [DISP-01](#disp-01-表示番号)、[DISP-02](#disp-02-削除した項号細分) |
  | `list` | `number` | — | [LIST-01](09-structures.md) |
  | `table` | `number` | — | [TABLE-01](09-structures.md) |
  | `row` | `key` | `role`（`header`） | [TABLE-02](09-structures.md) |
  | `cell` | — | `rowspan`、`colspan` | [TABLE-03](09-structures.md) |
  | `enact-statement` | — | — | [PRE-02](09-structures.md) |
  | `preamble` | — | — | [PRE-01](09-structures.md) |
  | `toc` | — | — | [TOC-01](09-structures.md) |
  | `amendment` | `number` | `instruction`（`implicit`） | [AMEND-01](09-structures.md) |
  | `amendment-content` | — | — | [AMEND-01](09-structures.md)、[AMEND-02](09-structures.md) |
  | `heading` | `kind`（`part`／`chapter`／`section`／`subsection`／`division`／`article`）と、`number`または`numbering`（`none`）のどちらか一つ。`numbering=none`のときの`kind`は`article`以外 | — | [HEAD-05](04-headings.md#head-05-底本の誤りのある見出し)、[HEAD-06](04-headings.md#head-06-番号のない分類の見出し)。終了のマーカーを持たない |
  | `figure` | `number` | — | [FIG-01](12-figures.md#fig-01-図の位置)。終了のマーカーを持たない |

- `<!--`の直後、マーカーの名前と最初の属性の間、属性の間、最後の属性（属性がなければ名前）と`-->`の間には、ASCII空白をちょうど1個置く。タブ、改行、引用符、2個以上の連続した空白、末尾の空白を禁止する。属性の順は任意とする。
- 未知の属性、属性の重複・欠落、未知のマーカーは違反とする。終了のマーカーは属性を持たない。`end-heading`と`end-figure`は未知のマーカーである。

```markdown
<!-- loj:paragraph number=1 -->
本文
<!-- loj:item number=1 -->
一　号の本文
<!-- loj:subitem level=1 number=1 -->
1　細分の本文
<!-- loj:end-subitem -->
<!-- loj:end-item -->
<!-- loj:end-paragraph -->
```

## DIR-02 対応・入れ子・空の禁止

- `heading`と`figure`を除くすべての開始のマーカーは、同じファイルの中に、明示的に対応する終了のマーカーを持たなければならない（MUST）。最も内側を、同じ種類の終了で閉じる。省略、交差、余分な終了、見出しやEOFを越える未閉鎖は違反とする。改正内容の直下の見出しは、改正内容とそれを囲むマーカーを閉じないので、これを越える未閉鎖に当たらない（[AMEND-02](09-structures.md)）。
- 親は次のとおりでなければならない（MUST）。

  | マーカー | 親 |
  |---|---|
  | `paragraph` | Article、直接の項の形式のSupplementaryProvision、MainProvision（本則の形式と混在の扱いは[PARA-03](09-structures.md)）、またはAmendmentContent |
  | `item` | Paragraph、またはAmendmentContent |
  | `subitem` | `level=1`はItem、`level=n`は`level=n-1`のSubitem（`level`は1〜10、飛び越し不可）。AmendmentContentの直下では任意の`level`（[AMEND-02](09-structures.md)） |
  | `list` | Paragraph、Item、Subitem、AmendmentContent（号・細分との混在の扱いは[LIST-02](09-structures.md)） |
  | `table` | Paragraph、Item、Subitem、AmendmentContent、AppendedMaterial |
  | `figure` | Paragraph、Item、Subitem（いずれも、改正内容の中のものを除く）、AppendedMaterial（[FIG-01](12-figures.md#fig-01-図の位置)） |
  | `amendment` | Paragraph、Item、Subitem（改正内容の中の項・号・細分に置くことの禁止は[AMEND-02](09-structures.md)による） |
  | `amendment-content` | Amendment |
  | `row` | Table |
  | `cell` | Row |
  | `heading` | なし（文書の直下）、または改正内容。開いているほかのコンテナの中に置けない（[HEAD-05](04-headings.md#head-05-底本の誤りのある見出し)） |
  | `enact-statement`、`toc`、`preamble` | なし（文書の直下。位置は[PRE-01](09-structures.md)・[PRE-02](09-structures.md)・[TOC-01](09-structures.md)） |

- 兄弟の同じ種類・同じlevelの`number`は一意とする。範囲の番号を持つ削除した号（[DISP-02](#disp-02-削除した項号細分)）は、範囲に含まれるすべての番号を持つものとして一意性を判定する。範囲に番号が含まれる号や、範囲が重なる二つの号は、番号の重複である。図の重複は、本要件ではなく[FIG-01](12-figures.md#fig-01-図の位置)の規則で報告する。
- 表示番号を持たない次の構造の`number`は、同じ親の中のその種類の構造の原典上の順序（1から始まる連番）で、入力者が明示しなければならない（MUST）。原典に番号がないので、本文に番号を補わず、順序を属性で示す。番号のない構造も、法令の引用では順序で数えるためである。
  - 対象は、`numbering=implicit`の項（[PARA-01](09-structures.md)）、列記（[LIST-01](09-structures.md)）、表（[TABLE-01](09-structures.md)）、改正規定（[AMEND-01](09-structures.md)）、図（[FIG-01](12-figures.md#fig-01-図の位置)）である。
  - 違反は、対象の構造の要件（PARA-01、LIST-01、TABLE-01、AMEND-01、FIG-01）の規則で報告する。マーカーに`number`の属性がないことは、必須の属性の欠落であり、順序の違反ではなく[DIR-01](#dir-01-マーカーの字句)の規則で報告する。規則の正と報告する要件IDは分けてよく（[DDR-022](../../docs/design-decisions/022-spec-structure.md)）、診断の規則を構造ごとに保つことで、構造の要件だけを読んで違反を引けるためである。
- Paragraph、Item、Subitem、List、Cell、Preamble、EnactStatement、Tocは、子を除く自身の本文に、空白以外の文字を持たなければならない（MUST）。空白の字は[MD-04](03-markdown.md)による。コメントだけでも空でない原文となるが、法的な内容の有無は判定しない。表のセルの空の欄の書き方は[TABLE-03](09-structures.md)による。
- Tableは1つ以上のRowを、Rowは1つ以上のCellを持たなければならない（MUST）。TableとRowの直下に、空白だけの行以外の本文を置いてはならない（MUST NOT）。

## DISP-01 表示番号

- 表示番号は、本文の最初の空でない行の先頭のtoken（ASCII空白または全角空白で終わる）で検査する。`caption=present`の項では、見出しの行を除き、その次の空でない行で検査する（[PARA-02](09-structures.md)）。
- マーカーに`display-length`（1〜99の十進。字句は[マーカーの文法](../../grammar/v1alpha5/directives.ebnf)による）があるときは、上の箇条で検査する行（`caption=present`の項では見出しの行の次の空でない行）の先頭から`display-length`の値の数のコードポイントを表示番号とし、空白で終わることを求めない。原典で表示番号と本文の間に区切りがない場合（『法令全書』の「一重罪」等）は、空白を加えずに原文のまま書き、`display-length`に表示番号の字数を書かなければならない（MUST）。漢数字の表示番号に漢字の本文が続くと、区切りなしでは表示番号の終わりが決まらない（「十一人ノ…」は、表示番号が「十一」とも「十」とも読める）ためである。
  - 表示番号の直後の字がASCII空白または全角空白である場合は、`display-length`を書いてはならない（MUST NOT）。区切りのある表示番号は、先頭のtokenで読む。
  - `display-length`の字数の表示番号の後にも、同じ行に空でない本文を置く規則（下の「番号に続く同じ行に、空でない本文を置く」）が及ぶ。字数が行の長さ以上であれば、その規則の違反となる。
  - `numbering=implicit`の項には、`display-length`を書いてはならない（MUST NOT）。`display-length`を書いた第1項は、先頭の字を表示番号として置く項であり、その字は下の字種と番号の規則で検査する。
  - 原典に区切りがあるかどうかは、原典と比べて確かめる。区切りの空白を加えて書いた本文は、原典の字の列と一致しない。
- 表示番号の字種は、種類ごとに次のとおりとする。本文の枝番号は`の`または`ノ`で区切る。

  | 種類 | 許す字種 |
  |---|---|
  | paragraph | ASCIIの十進、全角の十進 |
  | item | NUM-01の漢数字、ASCIIの十進、「第」に漢数字の成分一つを続けた順位表示 |
  | subitem | ASCIIの十進、いろは、括弧付きのASCIIの十進、括弧付きの全角の十進 |

- 号の順位表示（例: `第一`）は、先頭の「第」を除いた漢数字を正規化してマーカーの番号と照合する。漢数字はNUM-01の一成分であり、`第十一`を含む。`の`・`ノ`で続く枝番号を持たない。各号を個別に照合するので、同じ親の号に通常の表示と順位表示が並ぶ場合も扱える。`display`と`text`には「第」も残す。
- いろはは、次の片仮名1字とする。正規化した値は、この列の順（1〜47）とする。

  イ ロ ハ ニ ホ ヘ ト チ リ ヌ ル ヲ ワ カ ヨ タ レ ソ ツ ネ ナ ラ ム ウ ヰ ノ オ ク ヤ マ ケ フ コ エ テ ア サ キ ユ メ ミ シ ヱ ヒ モ セ ス

  - ヰ（25）とヱ（43）を使わない法令もある。その場合も、値はこの列の順とし、欠けた値は番号の欠番として扱う（例: ウの次のノは26）。
  - 平仮名、半角の片仮名、ほかの字は、いろはとして受け付けない。
- 括弧付きの十進は、全角の開き括弧（U+FF08）、NUM-01のASCIIの十進または全角の十進の成分1個、全角の閉じ括弧（U+FF09）の順に続けたもの（例: `（１）`、`（12）`）とする。正規化した値は、括弧の中の数とする。ASCIIの括弧（`(1)`）は受け付けない。
- いろはと括弧付きの十進の表示番号は、枝番号を持たない。いろは・括弧付きの十進の細分の枝番号（例: `イの二`）と、この表にない細分の表示（ローマ数字の`（ｉ）`等）は、本版では表せない。勝手に十進へ転記せず、未対応の構造として`unsupportedFeatures`に申告する（BASIC-03）。
- 同じ親の細分の表示番号は、すべて同じ字種（ASCIIの十進、いろは、括弧付きのASCIIの十進、括弧付きの全角の十進のいずれか）でなければならない（MUST）。字種と`level`は結び付けない。どの段にどの字種を使うかは法令によって異なるためである。
- 一つの表示番号のすべての成分は、同じ字種とする（[NUM-01](04-headings.md)）。例えば、itemの`二の2`（漢数字とASCIIの十進）、paragraphの`2の２`（ASCIIと全角の十進）は、どちらも成分の間の字種の混在として違反とする。
- 表示番号の正規化した値は、`number`と等しくなければならない（MUST）。
- `paragraph number=1`だけは番号を省略できる。それ以外には表示番号が必要である。番号に続く同じ行に、空でない本文を置く。
- 削除した項・号・細分（[DISP-02](#disp-02-削除した項号細分)）を除き、番号を含む全文を`text`に残し、検出したtokenを`display`に保存する。表示のない第1項の`display`は空文字列とする。
- 第1項でも、認識できる数字のtokenで始まれば検査する。番号を意図しない数字で紛らわしい場合は、原典の確認を要し、自動で修正しない。
- 原典で番号のない第1項の本文が、数字のtoken（例: 「２　…」）で始まる場合は、本版では表せない。`numbering=implicit`は項が一つの親や、ほかの項に番号がある親では使えない（PARA-01）。未対応の構造として`unsupportedFeatures`に申告する（BASIC-03）。
- `numbering=implicit`の項（[PARA-01](09-structures.md#para-01-無番号の項)）と列記（[LIST-01](09-structures.md#list-01-列記)）は、表示番号を持たない。これらには表示番号の検査を行ってはならない（MUST NOT）。本文の先頭が数字や漢数字（例: 列記の各行の頭に置いた「一」（ひとつ））で始まっても、表示番号とみなさず、本文に残す。
- 表示番号を持たないノードの`display`は、[AST-01](06-semantic-model.md)による（空文字列）。

## DISP-02 削除した項・号・細分

- 原典が、番号を残して本文を「削除」とした項・号・細分（例: `三　削除`）は、開始のマーカーに`status=deleted`を書いて表す。属性の値は`deleted`だけとする。

  ```markdown
  <!-- loj:item number=3 status=deleted -->
  三　削除
  <!-- loj:end-item -->
  <!-- loj:item number=19:20 status=deleted -->
  十九及び二十　削除
  <!-- loj:end-item -->
  ```

- `status=deleted`を書けるのは、表示番号を持つ項・号・細分だけである。`numbering=implicit`、`caption=present`と一緒に書いてはならない（MUST NOT）。表示番号のない第1項に書いてはならない（MUST NOT）。
- 表示番号の読み方と番号の照合は、範囲の番号を持つ号を除き、[DISP-01](#disp-01-表示番号)による。表示番号の後のASCII空白・全角空白の並びを除いた残り（`display-length`があるときは、表示番号の直後から）は、行末まで厳密に`削除`でなければならない（MUST）。そのほかの行は、空白だけの行に限る。表示番号に続く本文が足りないこと（`三`だけの行等）も、DISP-01ではなく本要件の規則で報告する。子を持ってはならない（MUST NOT）。
- 意味ASTは`status: deleted`、`content: []`とし、`display`は表示番号とする。`caption`は持たない。`削除`の字と、その前の空白は意味ASTに残らない。`status=deleted`のない項・号・細分は、意味ASTに`status`を持たない。
- 削除を、本文の語の出現だけで推測してはならない（MUST NOT）。`status=deleted`のない`三　削除`は、「削除」という本文を持つ号であり、違反ではない。操作の名前としての「削除」と区別できないためである。属性の付け忘れは、原典照合で確かめる。
- 二つ以上の号をまとめた表示（例: `十九及び二十　削除`、`四から七まで　削除`）は、範囲の番号を持つ一つの号として書く。
  - 表示番号は、始めの番号、結ぶ語、終わりの番号を、空白を置かずに続けたものとする。結ぶ語は、`及び`、`及ヒ`、`乃至`、`から`のいずれかとし、`から`のときに限り、末尾に`まで`を置く。始めと終わりの番号は、号の字種のうち漢数字かASCIIの十進とし（枝番号を含む）、両方を同じ字種とする。順位表示（`第一`）は使えない。
  - `number`は、始めと終わりの正規の番号を`:`で結んだ範囲の番号とする（例: `19:20`、`二の二から二の四まで`は`2-2:2-4`）。範囲の番号は、号の`status=deleted`のマーカーにだけ書ける（字句は[マーカーの文法](../../grammar/v1alpha5/directives.ebnf)による。ほかの位置に書いた範囲の番号は、[DIR-01](#dir-01-マーカーの字句)の違反として報告する）。番号の順は[HEAD-04](04-headings.md#head-04-削除条)の順とする。始めの番号は、終わりの番号より前でなければならない（MUST）。表示番号から求めた範囲の番号は、`number`と等しくなければならない（MUST）。
  - 範囲に含まれる番号と、その番号の号が実在したかを推測しないことは、HEAD-04の範囲の削除条と同じとする。号ごとの削除した号に分けたASTにしてはならない（MUST NOT）。
- 削除した項・号・細分は、改正内容（[AMEND-02](09-structures.md)）の中にも同じ規則で置ける。
- 三つ以上の号を列挙した削除の表示、項・細分の範囲、`号`の字を含む範囲の表示（例: `第四十四号から第四十六号まで　削除`）は、本版では未対応とする。
