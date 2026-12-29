# HTMLコメントのマーカー

## DIR-01 マーカーの字句

- [マーカーの文法](../../grammar/v1alpha4/directives.ebnf)の開始・終了のマーカーを、単独の行で使わなければならない（MUST）。
- 次のマーカーだけを認める。名前は小文字とする。

  | マーカー | 必須の属性 | 任意の属性 | 要件 |
  |---|---|---|---|
  | `paragraph` | `number` | `numbering`（`explicit`／`implicit`）、`caption`（`present`）、`display-length` | [PARA-01](09-structures.md)、[PARA-02](09-structures.md)、[DISP-01](#disp-01-表示番号) |
  | `item` | `number` | `display-length` | [DISP-01](#disp-01-表示番号) |
  | `subitem` | `level`、`number` | `display-length` | [DISP-01](#disp-01-表示番号) |
  | `list` | `number` | — | [LIST-01](09-structures.md) |
  | `table` | `number` | — | [TABLE-01](09-structures.md) |
  | `row` | `key` | `role`（`header`） | [TABLE-02](09-structures.md) |
  | `cell` | — | `rowspan`、`colspan` | [TABLE-03](09-structures.md) |
  | `enact-statement` | — | — | [PRE-02](09-structures.md) |
  | `preamble` | — | — | [PRE-01](09-structures.md) |
  | `toc` | — | — | [TOC-01](09-structures.md) |
  | `amendment` | `number` | `instruction`（`implicit`） | [AMEND-01](09-structures.md) |
  | `amendment-content` | — | — | [AMEND-01](09-structures.md)、[AMEND-02](09-structures.md) |
  | `heading` | `kind`（`part`／`chapter`／`section`／`subsection`／`division`／`article`）、`number` | — | [HEAD-05](04-headings.md#head-05-底本の誤りのある見出し)。終了のマーカーを持たない |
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

- 兄弟の同じ種類・同じlevelの`number`は一意とする。図の重複は、本要件ではなく[FIG-01](12-figures.md#fig-01-図の位置)の規則で報告する。
- 表示番号を持たない次の構造の`number`は、同じ親の中のその種類の構造の原典上の順序（1から始まる連番）で、入力者が明示しなければならない（MUST）。原典に番号がないので、本文に番号を補わず、順序を属性で示す。番号のない構造も、法令の引用では順序で数えるためである。
  - 対象は、`numbering=implicit`の項（[PARA-01](09-structures.md)）、列記（[LIST-01](09-structures.md)）、表（[TABLE-01](09-structures.md)）、改正規定（[AMEND-01](09-structures.md)）、図（[FIG-01](12-figures.md#fig-01-図の位置)）である。
  - 違反は、対象の構造の要件（PARA-01、LIST-01、TABLE-01、AMEND-01、FIG-01）の規則で報告する。マーカーに`number`の属性がないことは、必須の属性の欠落であり、順序の違反ではなく[DIR-01](#dir-01-マーカーの字句)の規則で報告する。規則の正と報告する要件IDは分けてよく（[DDR-022](../../docs/design-decisions/022-spec-structure.md)）、診断の規則を構造ごとに保つことで、構造の要件だけを読んで違反を引けるためである。
- Paragraph、Item、Subitem、List、Cell、Preamble、EnactStatement、Tocは、子を除く自身の本文に、空白以外の文字を持たなければならない（MUST）。空白の字は[MD-04](03-markdown.md)による。コメントだけでも空でない原文となるが、法的な内容の有無は判定しない。表のセルの空の欄の書き方は[TABLE-03](09-structures.md)による。
- Tableは1つ以上のRowを、Rowは1つ以上のCellを持たなければならない（MUST）。TableとRowの直下に、空白だけの行以外の本文を置いてはならない（MUST NOT）。

## DISP-01 表示番号

- 表示番号は、本文の最初の空でない行の先頭のtoken（ASCII空白または全角空白で終わる）で検査する。`caption=present`の項では、見出しの行を除き、その次の空でない行で検査する（[PARA-02](09-structures.md)）。
- マーカーに`display-length`（1〜99の十進。字句は[マーカーの文法](../../grammar/v1alpha4/directives.ebnf)による）があるときは、上の箇条で検査する行（`caption=present`の項では見出しの行の次の空でない行）の先頭から`display-length`の値の数のコードポイントを表示番号とし、空白で終わることを求めない。原典で表示番号と本文の間に区切りがない場合（『法令全書』の「一重罪」等）は、空白を加えずに原文のまま書き、`display-length`に表示番号の字数を書かなければならない（MUST）。漢数字の表示番号に漢字の本文が続くと、区切りなしでは表示番号の終わりが決まらない（「十一人ノ…」は、表示番号が「十一」とも「十」とも読める）ためである。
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
- 番号を含む全文を`text`に残し、検出したtokenを`display`に保存する。表示のない第1項の`display`は空文字列とする。
- 第1項でも、認識できる数字のtokenで始まれば検査する。番号を意図しない数字で紛らわしい場合は、原典の確認を要し、自動で修正しない。
- 原典で番号のない第1項の本文が、数字のtoken（例: 「２　…」）で始まる場合は、本版では表せない。`numbering=implicit`は項が一つの親や、ほかの項に番号がある親では使えない（PARA-01）。未対応の構造として`unsupportedFeatures`に申告する（BASIC-03）。
- `numbering=implicit`の項（[PARA-01](09-structures.md#para-01-無番号の項)）と列記（[LIST-01](09-structures.md#list-01-列記)）は、表示番号を持たない。これらには表示番号の検査を行ってはならない（MUST NOT）。本文の先頭が数字や漢数字（例: 列記の各行の頭に置いた「一」（ひとつ））で始まっても、表示番号とみなさず、本文に残す。
- 表示番号を持たないノードの`display`は、[AST-01](06-semantic-model.md)による（空文字列）。
