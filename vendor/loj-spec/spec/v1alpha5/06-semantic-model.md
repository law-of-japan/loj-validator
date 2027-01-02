# 意味ASTとソース

## AST-01 意味ASTの形

- 規範のJSON表現は[AST Schema](../../schemas/v1alpha5/ast.schema.json)による。`schemaVersion`、Manifestと同じ`law`、`root`を持つ。
- ノードは`kind`、`id`、`number`、`display`、`content`を持つ。Articleは`status`を、Subitemは`level`を、Paragraphは`numbering`を、Rowは`key`を、Amendmentは`instruction`（`explicit`／`implicit`。[AMEND-01](09-structures.md)）を持つ。削除したParagraph・Item・Subitemは`status: deleted`を持つ（[DISP-02](05-directives.md#disp-02-削除した項号細分)）。Rowは`role`（[TABLE-02](09-structures.md)）を、Amendmentは`number`を、Cellは`rowspan`・`colspan`を（[TABLE-03](09-structures.md)）、Paragraphは`caption`を（[PARA-02](09-structures.md)）、textを許すノードは`rubies`を（[RUBY-02](11-ruby.md#ruby-02-ルビの意味ast)）持てる。ほかのフィールドを持ってはならない（MUST NOT）。
- `number`は正規の番号の文字列とする。範囲のラベルの削除条のArticleは、範囲の番号（[HEAD-04](04-headings.md)）とし、二つ以上の号をまとめた削除した号のItemも同じとする（DISP-02）。番号を持たないLaw、MainProvision、SupplementaryProvision、AppendedMaterial、AmendmentContent、EnactStatement、Toc、Preamble、Rowと、番号のない分類（[HEAD-06](04-headings.md#head-06-番号のない分類の見出し)）は`null`とする。Amendment・List・Table・Figureの`number`と、`numbering=implicit`のParagraphの`number`は、同じ親の中の順序（[DIR-02](05-directives.md)）である。Cellの`number`は行の中での位置（1始まり）とする。
- `display`は次のとおりとする。Lawは`law.title`、MainProvisionは空文字列、SupplementaryProvisionは附則の見出しの原文のラベル（HEAD-03）、AppendedMaterialは宣言した`title`。分類（Part、Chapter、Section、Subsection、Division）とArticleは、見出し全体のラベルの原文（[HEAD-01](04-headings.md#head-01-見出しの形)。条の`（見出し）`を含む。範囲の削除条は範囲のラベルの原文（[HEAD-04](04-headings.md#head-04-削除条)）、[HEAD-05](04-headings.md#head-05-底本の誤りのある見出し)と[HEAD-06](04-headings.md#head-06-番号のない分類の見出し)のマーカーを付けた見出しはラベルの原文の全体）。List、Table、Row、Cell、Amendment、AmendmentContent、EnactStatement、Toc、Preamble、Figureは空文字列。Paragraph・Item・Subitemは、表示番号の要件（[DISP-01](05-directives.md)）による（`numbering=implicit`の項と表示のない第1項は空文字列）。
- `content`は、textのオブジェクトまたは子ノードの、順序のある配列でなければならない（MUST）。textは原文のMarkdownであり、HTMLにした結果ではない。
- textでは、L2の参照の印と条項参照の印（認識は[REF-02](08-references.md#ref-02-印の構文)）のうちインラインリンクのものを、そのリンクのテキスト（原文のMarkdownのまま）に置き換える。印のリンク先とtitleは、textに残さない。置き換えは、リンク先の形、印の位置、参照先の有無によらない。参照リンク・自動リンクの印と、印でないリンク（`loj:`、`http(s):`、`#`、相対パス等）は、置き換えずに残す。このため、インラインリンクの印を付けても外しても、意味ASTは変わらない。
- textでは、ルビの形を親字に置き換え、ルビをノードの`rubies`に記録する（[RUBY-02](11-ruby.md#ruby-02-ルビの意味ast)）。
- 親と子は次のとおりとなる。この表は、入力の要件から導かれる意味ASTの親と子の要約である。各行の制約の正と、違反を報告する規則は、「正の要件」の列の要件による。列に本要件（AST-01）を挙げた制約だけを、AST-01の規則で報告する。

  | 親 | 許す子・回数 | 正の要件 |
  |---|---|---|
  | Law | EnactStatement 0〜1、Toc 0〜1、Preamble 0〜1、MainProvision ちょうど1、SupplementaryProvision 0以上、AppendedMaterial 0以上。この順 | [PRE-01](09-structures.md#pre-01-前文)、[PRE-02](09-structures.md#pre-02-制定文)、[TOC-01](09-structures.md#toc-01-目次)（前置部分）、[MAN-03](02-manifest.md#man-03-読み込みの順序とファイルの分割)（区間の順と、`main`のscopeに1つ以上のファイルが要ること。本則はちょうど1になる）、[HEAD-03](04-headings.md#head-03-附則と附属資料のscope)（附則・附属資料） |
  | MainProvision | rank 1〜5の分類・Articleの群、またはParagraphの群のどちらか、計1以上（[PARA-03](09-structures.md)） | [HEAD-02](04-headings.md#head-02-分類と所属)、[PARA-03](09-structures.md#para-03-項の形式の本則) |
  | Part/Chapter/Section/Subsection/Division | 自身より大きいrankの分類またはArticle、計1以上 | 本要件（子の数。下の箇条）、[HEAD-02](04-headings.md#head-02-分類と所属)（rankと所属） |
  | Article（active） | Paragraph 1以上 | [HEAD-04](04-headings.md#head-04-削除条) |
  | Article（deleted） | 子なし、本文なし | [HEAD-04](04-headings.md#head-04-削除条) |
  | SupplementaryProvision | 分類・Articleの群、またはParagraphの群のどちらか、計1以上 | 本要件（子の数。下の箇条）、[HEAD-02](04-headings.md#head-02-分類と所属)（所属）、[HEAD-03](04-headings.md#head-03-附則と附属資料のscope)（形式の混在） |
  | Paragraph・Item・Subitem（deleted） | 子なし、本文なし | [DISP-02](05-directives.md#disp-02-削除した項号細分) |
  | Paragraph | Item 0以上、List 0以上、Table 0以上、Amendment 0以上、Figure 0以上、text 1以上。ItemとListの両方は持たない（[LIST-02](09-structures.md)） | [DIR-02](05-directives.md#dir-02-対応入れ子空の禁止)、[LIST-02](09-structures.md#list-02-列記の範囲) |
  | Item | level=1のSubitem 0以上、List 0以上、Table 0以上、Amendment 0以上、Figure 0以上、text 1以上。SubitemとListの両方は持たない（LIST-02） | [DIR-02](05-directives.md#dir-02-対応入れ子空の禁止)、[LIST-02](09-structures.md#list-02-列記の範囲) |
  | Subitem | 次のlevelのSubitem 0以上、List 0以上、Table 0以上、Amendment 0以上、Figure 0以上、text 1以上（level 10は子のSubitemを持たない）。SubitemとListの両方は持たない（LIST-02） | [DIR-02](05-directives.md#dir-02-対応入れ子空の禁止)、[LIST-02](09-structures.md#list-02-列記の範囲) |
  | Amendment | text 1以上、その後にAmendmentContent ちょうど1。この順。`instruction`が`implicit`のものは、AmendmentContent ちょうど1だけ（[AMEND-01](09-structures.md)） | [AMEND-01](09-structures.md#amend-01-改正規定と改正内容) |
  | AmendmentContent | rank 1〜5の分類・Articleの群、Paragraphの群、Itemの群、同じlevelのSubitemの群、Listの群、Tableの群のどれか一つ（計1以上）、またはtext ちょうど1（[AMEND-02](09-structures.md)）。改正内容の中のParagraph・Item・Subitemは、AmendmentとFigureを子に持たない | [AMEND-02](09-structures.md#amend-02-改正内容の中身)、[DIR-02](05-directives.md#dir-02-対応入れ子空の禁止)（Figure） |
  | Table | Row 1以上 | [DIR-02](05-directives.md#dir-02-対応入れ子空の禁止) |
  | Row | Cell 1以上 | [DIR-02](05-directives.md#dir-02-対応入れ子空の禁止) |
  | Figure | 子なし、本文なし | [FIG-02](12-figures.md#fig-02-図の意味astと内容) |
  | List | text ちょうど1（[LIST-01](09-structures.md)） | [DIR-02](05-directives.md#dir-02-対応入れ子空の禁止)、[LIST-01](09-structures.md#list-01-列記) |
  | Cell | text ちょうど1 | [DIR-02](05-directives.md#dir-02-対応入れ子空の禁止)、[TABLE-03](09-structures.md#table-03-セル) |
  | EnactStatement、Toc、Preamble | text ちょうど1 | [DIR-02](05-directives.md#dir-02-対応入れ子空の禁止)、[PRE-01](09-structures.md#pre-01-前文)、[PRE-02](09-structures.md#pre-02-制定文)、[TOC-01](09-structures.md#toc-01-目次) |
  | AppendedMaterial | 不透明ならtext 0以上、Figure 0以上で、計1以上。構造を記録した場合はtext 0以上、Table 1以上、Figure 0以上。出現の順 | [HEAD-03](04-headings.md#head-03-附則と附属資料のscope)、[TABLE-01](09-structures.md#table-01-表の構造)、[FIG-01](12-figures.md#fig-01-図の位置) |

- 分類（Part、Chapter、Section、Subsection、Division）は、子（自身より大きいrankの分類またはArticle）を1つ以上持たなければならない（MUST）。改正内容の中の分類も同じである。違反は、本要件の規則で報告する。
- 附則（SupplementaryProvision）は、子（分類・Article、またはParagraph）を1つ以上持たなければならない（MUST）。違反は、本要件の規則で報告する。
- textを許すのは、Paragraph、Item、Subitem、List、Cell、Amendment、AmendmentContent、EnactStatement、Toc、Preamble、AppendedMaterialだけである。
- 子の前後に本文を許し、出現の順を保持しなければならない（MUST）。連続するtextは結合して一つの要素とし、空文字列のtextを作らない。
- AppendedMaterialの本文は最初の見出しの行末の直後からscopeの末尾までとし、子の表と図の区間を除く。
- 本文の区間は、開始のマーカーの行末の直後から、次の子の開始行の行頭、または終了のマーカーの行頭までとする。子の終了行の行末の直後から、親の本文を再開する。図（終了のマーカーを持たない）では、`figure`のマーカーの行を子の開始行かつ終了行とする。空行を保持し、本文の末尾の改行も保持する。本文の行の終端は、元の入力のまま（LFまたはCRLF。[BASIC-02](01-overview.md)）とし、正規化しない。構造の外の区切りの空行は、意味ASTに含めない。
- ASTのフィールドの順は意味を持たず、配列の順は意味を持つ。

## AST-02 意味の検査

- すべてのノードのIDは一意でなければならない（MUST）。
- 親子の制約、IDの導出、元の入力との本文の一致、`display`と`number`、Manifestのメタデータの一致は、schemaだけでは十分に検査できない。意味の検査を必須とする。
- 入力が不合格の場合、部分的なASTを返してよい（MAY）が、有効な完全なASTとして返してはならない（MUST NOT）。
- 番号・`key`の重複は、そこから導いたノードIDの重複を生む。この現象は、番号・`key`の重複を定める規則（分類・条は[HEAD-02](04-headings.md)、項・号・細分・表は[DIR-02](05-directives.md)、図は[FIG-01](12-figures.md#fig-01-図の位置)、行の`key`は[TABLE-02](09-structures.md)）の違反として報告する。本要件の違反として報告するのは、連鎖する違反（[VAL-07](../common/v1alpha4/03-validation.md)）である。番号・`key`の重複を本要件の違反だけで報告する実装は、それらの規則の違反を報告していない。

## AST-03 旧版からのASTの対応表

[変更検査](../common/v1alpha4/07-changes.md)で本版へ移す場合に限り、次の対応を使う。各版パッケージを移す前の仕様でL1に合格していることを前提とする。

| 移す前 | 追加の前提 | 本版の意味ASTへの対応 |
|---|---|---|
| `loj/v1alpha4` | なし | 最上位の`schemaVersion`だけを`loj/v1alpha5`に置き換える |

- `loj/v1alpha2`・`loj/v1alpha3`からの対応は定めない。本版を含む組の履歴マニフェストの版（`loj-history/v1alpha3`）は、それらの版を含む組と一緒に使えないので、`migration`で直接移せないためである。先に`loj/v1alpha4`へ移す（[`loj/v1alpha4`のAST-03](../v1alpha4/06-semantic-model.md#ast-03-旧版からのastの対応表)）。
- `law`、全ノードの順序・種類・属性・ID、`text`、`display`を含む残りの値はすべて保存する。このため、字体注記（[loj-glyphs/v1alpha3](../loj-glyphs/v1alpha3/01-glyphs.md)）の`node`・`offset`と[Scope](../common/v1alpha4/05-types.md)の`nodes`はそのまま使える。
- 前提を満たさない入力、表にない移行元、逆向きの変換には対応を定めない。`migration`で前提を満たさない版は[CHG-09](../common/v1alpha4/07-changes.md#chg-09-migrationの検査)の違反である。L1不合格などで比較できない版の扱いは[CHG-04](../common/v1alpha4/07-changes.md)による。

## SRC-01 ソースの位置

- 本要件は、意味ASTと診断の位置を定める。位置はASTと診断の一部であり、実装が元の入力を保持するか（[SRC-02](#src-02-元の入力の保持)）によらない。
- 位置は`{path, start, end}`で、元のファイルのUTF-8のバイト数による半開区間[start, end)とする。CRLFは2バイト、日本語は実際のUTF-8の長さとする。境界でUnicodeの文字を分断しない。UTF-16のコード単位の数を位置にしてはならない（MUST NOT）。`path`は、`law.yaml`のあるディレクトリからの相対パスで、`documents[].path`と同じ表記とする（`law.yaml`自身は`law.yaml`）。
- 合成したLaw・MainProvisionは、空の位置の列を持つ。分類・条は見出しの行（行末を含む）を、明示のコンテナ（項・号・細分・列記・表・行・セル・改正規定・改正内容・前文・制定文・目次）は開始行の行頭から終了行の行末までを、図は`figure`のマーカーの行（行末を含む）を、附則・附属資料のscopeは最初の見出しの行を位置とする。本文の片は、文字列と一致する位置を持ち、複数のファイルにわたる場合は位置の列を持つ。
- 行・列の表示は任意であり、バイト位置の代わりにならない。
- 次の違反の診断の位置は、次のとおりとしなければならない（MUST）。
  - 未閉鎖は、開始のマーカーの行。対応しない終了は、その終了のマーカーの行。属性の不正（属性の重複を含む）は、そのマーカーの行。
  - 重複は、後の定義の行。後か先かは、読み込みの順（[MAN-03](02-manifest.md)の`documents`の順と、ファイルの中の出現の順）で決め、ファイルの名前の順にはよらない。定義の行は、分類・条（改正内容の中のものを含む）では見出しの行、明示のコンテナ（行の`key`の重複を含む）では開始のマーカーの行、図では`figure`のマーカーの行とする。
  - 見出しの違反（[HEAD-01](04-headings.md)・[NUM-01](04-headings.md)の見出しの形、[HEAD-03](04-headings.md)の附則・附属資料の最初の見出し。附属資料の最初の見出しと`appendices[].title`の不一致を含む）は、その見出しとして検査した行。
  - 表示の不一致は、表示番号を検査した本文の行（[DISP-01](05-directives.md)）。
  - 削除した項・号・細分の違反（[DISP-02](05-directives.md#disp-02-削除した項号細分)の違反のすべて）は、その開始のマーカーの行。表示番号がDISP-01に合わないときは、上の表示の不一致による。
  - `heading`のマーカーの違反（[HEAD-05](04-headings.md)・[HEAD-06](04-headings.md)の違反のすべて。次の行が見出しでない、置けない位置に置いた、付けられない見出しに付けた、`kind`が並びに合わない等）は、そのマーカーの行。与えた番号と、番号のない分類の重複（HEAD-02）は、上の重複の規則による。
  - 項の見出しの違反（見出しの行の形、その後の本文の行の欠落）は、見出しの行として検査した本文の行（[PARA-02](09-structures.md)）。
  - 附属資料の最後でないファイル（scopeの最初のファイルを含む）のブロックの閉鎖の不足は、そのブロックの開始行。空白だけの後続のファイルは、そのファイルの全体（[MAN-03](02-manifest.md)）。
- Manifestの意味の違反の位置は、定めない。`path: law.yaml`の文書全体を指してよい（MAY）。
  - 定義: Manifestの意味の違反は、Markdownの本文によらず、`law.yaml`と`documents`のファイルで判定するManifestの違反（MAN-01・MAN-02の違反、MAN-03の読み込みの順序の違反）をいう。
  - 含むもの: `law.yaml`の中の重複（YAMLの重複キー、パスの重複、keyの重複）。これらは上の一覧の重複には当たらない。
  - 含まないもの: 附属資料の`title`と最初の見出しの不一致。これは上の一覧の見出しの違反とする。
- 上の一覧にない診断の位置は、定めない（例: 削除条の形の違反、[HEAD-04](04-headings.md)）。
- 一覧の位置は、違反の元になった行で決まり、違反を見つけた時点や回復の方法にはよらない。例えば、未閉鎖は、終了がないと分かるのがEOFや後の見出しであっても、開始のマーカーの行を指す。回復の後に続く診断の位置は、定めない。
- 診断の位置の行は、行頭から行末の改行（LFは1バイト、CRLFは2バイト）までとする。最後の行に改行がなければ、ファイルの末尾までとする。分類・条の見出しの行の位置と同じ数え方である。

## SRC-02 元の入力の保持

- 本要件は、版パッケージのファイルを損失なく書き出す機能を提供する実装に適用する（[要件の適用対象](../README.md#要件の適用対象)）。損失なく書き出すとは、利用者が変えなかった部分を、元の入力のバイト列のまま出力することをいう（例: 元のファイルの復元、編集した結果の保存、意味ASTからのファイルの再出力）。表現を意図して変える出力（整形等）は、変えた部分について本要件の対象ではない。検査の結果（診断、AST、結果の値）だけを返す実装には適用しない。
- その実装は、意味ASTとは別に、元の入力の全バイトとソースの対応を保持しなければならない（MUST）。意味のJSONだけでは、損失のないファイルの保存形式にならない。マーカー、見出し、区切りの空白、最終の改行を含む元の`law.yaml`とMarkdownを、書き出す結果に使えるように保つ。
- 元の入力の再構成に、正規の番号や`display`だけを使ってはならない（MUST NOT）。
- 保持の方法と期間は、書き出す結果に影響しない限り、実装に委ねる。
