# Manifest

## MAN-01 law.yamlの形

- `law.yaml`は、[CORE-03](../common/v1alpha3/01-overview.md)のYAMLのデータモデルに従う単一のmappingでなければならない（MUST）。
- 本要件で報告するのはYAMLのデータモデルの違反であり、`law.yaml`のバイトの違反は[BASIC-02](01-overview.md)で報告する。ただし、YAMLのデータモデルの違反のある`law.yaml`の版を`schemaVersion`の行から読めないときは、処理不能とし、本要件の違反として報告しない（[VAL-04](../common/v1alpha3/03-validation.md#val-04-結果の値)）。
- すべての階層の未知のフィールドを拒否し（[CORE-02](../common/v1alpha3/01-overview.md#core-02-ファイルの種類とschemaversion)）、本要件の規則で報告する。必須・任意のフィールドと型は[Manifest Schema](../../schemas/v1alpha4/manifest.schema.json)で定める。schemaの検査では、日付の`format`の検査を有効にしなければならない（MUST）。
- 必須のフィールドは、`schemaVersion`、`law`（`id`、`title`、`type`、`number`、`promulgatedAt`、`language`）、`documents`である。
  - `number`と`promulgatedAt`は、表示用の値である。その扱いは[CORE-02](../common/v1alpha3/01-overview.md#core-02-ファイルの種類とschemaversion)による。
  - `number`は、法令番号の原表記の文字列、または`null`（表示する値を持たない）とする。番号がないのか、不明なのかは、`law.yaml`では区別せず、登録台帳の番号主張の`state`で表す。判読できない字は〓（U+3013）とする（GLYPH-03と同じ）。
  - `promulgatedAt`は実在するグレゴリオ暦の`YYYY-MM-DD`、または`null`（表示する値を持たない）とする。空文字列で表してはならない（MUST NOT）。
  - `number`と登録台帳の採用中の番号主張との食い違いは、L4の表示の整合で警告とする（[XREF-05](../common/v1alpha3/10-cross-record.md)）。`promulgatedAt`と関係の`promulgated`の整合は検査しない。
  - `language`は`ja`とする。
  - `type`は`constitution`／`act`／`cabinetOrder`／`imperialOrder`／`ministerialOrdinance`／`rule`／`ordinance`／`other`のいずれかとする。
  - `id`は、英数字で始まるASCIIの英数字とハイフンで、大小文字を区別し、永続的な登録キーとする。法令リポジトリの版パッケージの`id`とRecord IDの一致は、履歴マニフェストの[HIST-02](../loj-history/v1alpha2/01-history.md)の規則であり、そこで検査する（組11では`loj-history/v1alpha1`、組13では`loj-history/v1alpha2`のHIST-02）。`id`から種別・日付を導いてはならない（MUST NOT）。
- 任意のフィールドは、`sourceUris`（出典のURIの文字列の配列）、`unsupportedFeatures`（1つ以上の、空でない文字列の配列。空の配列は使えない）、`supplements`（`key`と`title`）、`appendices`（`key`と`title`）である。
  - `supplements[].title`は、附則を区別するための表示用の名前（例: 「制定附則」「平成十一年法律第百六十号附則」）である。附則の見出し（HEAD-03）とも意味ASTとも比べず、検査しない。意味ASTを変えないので、値の変更は変更の種類の`format`に当たる。
  - `appendices[].title`は、附属資料の最初の見出しと完全に一致する。一致はMarkdownを読んで確かめるので、L1の[HEAD-03](04-headings.md)の規則とする。
- 各`documents`の項目は、`path`と`parent`だけを持つ。`parent`は`main`、`supplement/<key>`、`appendix/<key>`のいずれかでなければならない（MUST）。
- `key`は小文字のASCII英字で始まり、小文字の英数字とハイフンからなる。定義したkeyだけを参照でき、各keyは同じ種類の配列の中で一意でなければならない（MUST）。`original`は制定時の附則の推奨のkeyである。位置による自動の採番を禁止する。

## MAN-02 パス

- `path`は、`law.yaml`のあるディレクトリからの相対のPOSIXパスでなければならない（MUST）。
- セグメントはASCIIの英数字、ハイフン、アンダースコア、ピリオドからなり、`/`で区切る。拡張子は`.md`とする。
- 次を禁止する（MUST NOT）。絶対パス、空のセグメント、`.`・`..`のセグメント、バックスラッシュ、ドライブ、URL、末尾のドット、Windowsの予約名（CON、PRN、AUX、NUL、COM1〜9、LPT1〜9。拡張子付きを含む）。
- symlink・junctionを経由するもの、ルートの外に解決するもの、通常のファイルでないものを禁止する。
- パスはASCIIの小文字にして比べ、重複やハードリンクによる同じ実体の二重の指定を禁止する（MUST NOT）。
- ファイルは実在し、読めなければならない（MUST）。列挙していないファイルは、法令の入力に含めない。

## MAN-03 読み込みの順序とファイルの分割

- `documents`の順に読み込まなければならない（MUST）。
- `main`を最初の連続した区間とし、その後に`supplements`の宣言の順、`appendices`の宣言の順に、それぞれ連続した区間を置く。`main`と宣言した各scopeには、1つ以上のファイルが必要である。別のscopeから戻ってはならない（MUST NOT）。
- scopeを切り替えるときに見出しの文脈を初期化する。同じscopeの次のファイルには、編〜目の文脈だけを引き継ぐ。
- 条、明示のマーカー、Markdownのブロック、参照リンクの定義を、ファイルの境界で継続してはならない（MUST NOT）。各ファイルは、独立したCommonMarkの文書として解析する。
- 条の形式の本則と条形式の附則の分割は、完結した条の間でだけ許す。後続のファイルは、区切りの空行を除き、新しい条または分類の見出しから始める。分類の見出しの再掲は、継続の宣言ではなく重複である。見出しのないファイルを、前の条の続きと推測してはならない（MUST NOT）。
- 次のscopeは、分割せず一つのファイルで書かなければならない（MUST）。そのscopeに二つ以上のファイルを置いた違反は、本要件の規則で報告する。
  - 項の形式の本則（[PARA-03](09-structures.md#para-03-項の形式の本則)）
  - 直接の項の形式の附則（[HEAD-03](04-headings.md#head-03-附則と附属資料のscope)）
- 分割を変えても、同じscope・出現順・分類の文脈・原文の本文を保つ場合は、意味ASTとIDは変わってはならない（MUST NOT）。
- 附属資料の分割は、Markdownのブロックの間で許す。
  - 後続のファイルには、条・分類の見出しを求めない。段落、リスト、引用、コード、HTML、任意の見出し等で始めてよい（MAY）。各後続のファイルには、空白以外の本文が必要である（MUST）。空白の字は[MD-04](03-markdown.md)による。先頭の空行も本文として保存する。
  - HEAD-03の最初の見出しの条件は、scopeの最初のファイルにだけ適用する。追加の見出しは本文とする。表の有無は分割前のscope全体で判定する。表はファイルをまたがない（[DIR-02](05-directives.md)）。後続のファイルが表だけ、または図のマーカーだけであっても空白以外の本文があると数える。
  - 最後でないファイルでは、ファイルの中のすべてのフェンスのコードブロックに、CommonMarkの文字種・長さ・インデントの条件に合う明示の閉じフェンスが必要である（MUST）。HTMLブロックの種類1〜5にはCommonMarkで定める終了の文字列が、種類6〜7にはそのブロックを終える空行が、ファイルの中に必要である（MUST）。引用・リストの中のブロックにも適用し、囲むコンテナの終端やEOFを明示の終端の代わりにしてはならない（MUST NOT）。
  - 最後のファイル（ファイルが一つの場合を含む）には、前の項目の閉鎖の条件を課さず、CommonMarkの終端の規則を使う。空白以外の本文の条件は、最後のファイルにも課す。
  - 閉鎖の不足と、空白だけの後続のファイルの診断の位置は、[SRC-01](06-semantic-model.md)による。
- ファイルごとの独立した解析・原文・意味AST・IDの不変性と、ファイルを区切りなしに連結したMarkdownの表示結果は区別する。後者の同一性は保証しない。
