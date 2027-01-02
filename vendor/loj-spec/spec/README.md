# LoJ規範仕様

LoJ（Law of Japan）のデータの規範仕様の入口である。本書は、規範とする文書の範囲、要求レベル、要件IDの付け方、組み合わせて使える版、版の状態を定める。本仕様に固有の用語と、それを定める要件の一覧は[用語集（参考）](../docs/glossary.md)にある。

本仕様は、LoJのデータの構文、データモデル、意味と、データが仕様に合うかの判定（適合）を定める。特定の言語や検査器によらずに独立に実装でき、データが仕様に合うかを一つの実装の挙動によらずに決められるようにするためである。規範とするものは[規範とするもの](#規範とするもの)、要件を適用する対象と規範でない手順は[要件の適用対象](#要件の適用対象)で定める。

## 規範とするもの

次を規範とする。

| ディレクトリ | 対象 | schemaVersion | 状態 |
|---|---|---|---|
| [common/v1alpha1](common/v1alpha1/01-overview.md) | 種類にまたがる要件（構成、文字、適合レベル、共通の型、時点値、変更の種類、固定参照、派生ビュー、Record間の検査） | なし（共通の型の版） | 公開 |
| [common/v1alpha2](common/v1alpha2/01-overview.md) | 種類にまたがる要件。L2の正式な判定と、L2の参照の結果の報告と比べ方を加えた版 | なし（共通の型の版） | 公開 |
| [common/v1alpha3](common/v1alpha3/01-overview.md) | 種類にまたがる要件。条項参照の解決と原典照合を加えた版 | なし（共通の型の版） | 公開 |
| [common/v1alpha4](common/v1alpha4/01-overview.md) | 種類にまたがる要件。`loj/v1alpha5`・`loj-history/v1alpha3`と組む版 | なし（共通の型の版） | 草案 |
| [v1alpha2](v1alpha2/01-overview.md) | 版パッケージ（`law.yaml`と本文のMarkdown） | `loj/v1alpha2` | 公開 |
| [v1alpha3](v1alpha3/01-overview.md) | 版パッケージ。号の順位表示、L2の参照、別表の構造を加えた版 | `loj/v1alpha3` | 公開 |
| [v1alpha4](v1alpha4/01-overview.md) | 版パッケージ。条項参照の印を加えた版 | `loj/v1alpha4` | 公開 |
| [v1alpha5](v1alpha5/01-overview.md) | 版パッケージ。`loj/v1alpha4`の後継 | `loj/v1alpha5` | 草案 |
| [loj-history/v1alpha1](loj-history/v1alpha1/01-history.md) | 履歴マニフェスト（`history.yaml`） | `loj-history/v1alpha1` | 公開 |
| [loj-history/v1alpha2](loj-history/v1alpha2/01-history.md) | 資料の実体を記録できる履歴マニフェスト | `loj-history/v1alpha2` | 公開 |
| [loj-history/v1alpha3](loj-history/v1alpha3/01-history.md) | 履歴マニフェスト。`loj-history/v1alpha2`の後継 | `loj-history/v1alpha3` | 草案 |
| [loj-collation/v1alpha1](loj-collation/v1alpha1/01-collation.md) | 照合記録（`collation.yaml`） | `loj-collation/v1alpha1` | 公開 |
| [loj-glyphs/v1alpha1](loj-glyphs/v1alpha1/01-glyphs.md) | 字体注記（`glyphs.yaml`） | `loj-glyphs/v1alpha1` | 公開 |
| [loj-glyphs/v1alpha2](loj-glyphs/v1alpha2/01-glyphs.md) | 字体注記。K0単独出典の互換漢字の選択基準を加えた版 | `loj-glyphs/v1alpha2` | 公開 |
| [loj-glyphs/v1alpha3](loj-glyphs/v1alpha3/01-glyphs.md) | 出典から資料の実体を指せる字体注記 | `loj-glyphs/v1alpha3` | 公開 |
| [loj-registry/v1alpha1](loj-registry/v1alpha1/01-registry.md) | 登録台帳のRecord（`records/<Record ID>.yaml`） | `loj-registry/v1alpha1` | 公開 |
| [loj-registry/v1alpha2](loj-registry/v1alpha2/01-registry.md) | 登録台帳のRecord（`records/<Record ID>.yaml`）。v1alpha1に名称（`names`）を加えた版 | `loj-registry/v1alpha2` | 公開 |
| [loj-registry/v1alpha3](loj-registry/v1alpha3/01-registry.md) | 登録台帳のRecord（`records/<Record ID>.yaml`）。共通の型のv1alpha3の要件と型を引く版 | `loj-registry/v1alpha3` | 公開 |
| [loj-rebuild/v1alpha1](loj-rebuild/v1alpha1/01-rebuild.md) | 原典からの再構築と再構築報告（`rebuild.yaml`） | `loj-rebuild/v1alpha1` | 公開 |
| [loj-rebuild/v1alpha2](loj-rebuild/v1alpha2/01-rebuild.md) | 原典からの再構築と再構築報告（`rebuild.yaml`） | `loj-rebuild/v1alpha2` | 公開 |

- 「状態」の列の意味は、[版の状態](#版の状態)で定める。
- `spec/`の下でMarkdownを置くディレクトリは、この表と「[凍結した版](#凍結した版)」の表のディレクトリだけとする。版のディレクトリの下にディレクトリを作って、Markdownを置かない。
- 各ディレクトリに対応する`schemas/`のJSON Schemaと適合データ（`conformance/`）、版パッケージ（`loj/`）の版のディレクトリに対応する`grammar/<版>/`のEBNFも規範とする。
- `docs/`の文書、`examples/`の例、各ディレクトリの付録のうち「参考」と示したものは、参考情報である。
- 検査器等の実装の挙動と、仕様や実装の性質を検証するための形式的なモデル・証明は、規範を定めない。これらが規範と食い違う場合は、規範に従う。理由は[DDR-043](../docs/design-decisions/043-source-of-truth.md#形式的な記述と検証の資料)にある。
- 規範の間に矛盾があれば、仕様の欠陥として報告する。実装の挙動で規範を上書きしない。

## 要件の適用対象

- 要件は、次のいずれかに適用する。要件ごとの名宛人と確かめ方の一覧は、[要件との対応表（参考）](../docs/coverage.md#要件の名宛人と確かめ方)にある。
  - データ: 正本のファイルと、正本のcommit。適合レベル（[VAL-01](common/v1alpha1/03-validation.md)）と変更検査（[CHG-05](common/v1alpha1/07-changes.md)）で判定する。
  - 入力者: データを作る作業と判断。データだけから判定できない部分は、原典照合とレビューで確かめる。
  - 実装: 検査器、生成器、表示器等。特定の機能（例: 派生ビューの生成）を対象とする要件は、その機能を提供する実装にだけ適用する。機能を対象とする要件は、要件の本文の最初（章のすべての要件に及ぶときは章の冒頭）で、対象の機能と、その機能を提供する実装に適用することを示す。それを示さない実装への要件は、すべての実装に適用する。
- 実装の適合の宣言の条件は、本仕様では定めない（[CONF-02](common/v1alpha1/04-conformance.md)）。
- 次は、本仕様の規範ではない。
  - 法令リポジトリの運用の手順（例: 作業ブランチの名前、リポジトリの説明文の書き方）。[リポジトリ管理ガイドライン](https://github.com/law-of-japan/loj-repository-management-guideline)で扱う。運用の手順は、本仕様の要件を満たす範囲で定める。
  - 仕様の資料の管理（要件IDの付け方、版の状態、適合ケースの索引の管理情報、このリポジトリの検査）。本書の要件IDを持たない規則と、[CONTRIBUTING](../CONTRIBUTING.md)で扱う。法令データの検査の対象ではなく、診断の規則にならない。
- 規範に残す規則と、運用・資料の管理に移す規則の分け方は、[DDR-024](../docs/design-decisions/024-scope-of-requirements.md)にある。

## 要求レベル

- MUST（必須）、MUST NOT（禁止）、SHOULD（理由のある例外を許す推奨）、MAY（任意）で要求レベルを示す。
- 要求レベルを示さない文は、定義または説明である。
- 要件のフィールドの表は、次のとおりに読む。表で定める制約は、その表を持つ要件の要求であり、その要件を規則の正とする。
  - 「必須」の列が「必須」のフィールドは、置かなければならない（MUST）。「必須（空可）」は、空の配列でもよいが、置かなければならない（MUST）。「必須（一つ以上）」は、一つ以上の項目を持たなければならない（MUST）。
  - 「任意」のフィールドは、置いてよい（MAY）。
  - 「〜で必須」「条件付き」等の条件を付けたフィールドは、条件を満たすとき置かなければならない（MUST）。条件を満たさないときに置いてよいかは、この読み方からは導かない。禁止する場合は、その要件の本文に書く。
  - 値を「／」で区切って列挙したフィールドは、列挙した値のどれかでなければならない（MUST）。
- 各種類のschemaは、要件の表と本文の制約のうち機械で読める部分の写しである。schemaと要件が食い違う場合は、仕様の欠陥として報告する。
- `grammar/`のEBNFは構文を定め、各版の要件がそれを引いて適用する（例: `loj/v1alpha4`の[REF-02](v1alpha4/08-references.md#ref-02-印の構文)）。EBNFをどう適用し、違反をどう報告するかは、引く要件による。
- 一つの規則の要求の語は、一つの要件にだけ書く。その要件を、規則の正とする。ほかの要件や章が同じ規則に触れる文は、要求の語を使わず、正の要件へのリンクを付けた要約である（[DDR-022](../docs/design-decisions/022-spec-structure.md)）。
- 要約と正が食い違う場合は、正に従う。食い違いは仕様の欠陥として報告する。

## 要件ID

- `## <ID> <名前>`の見出しで、一つの要件に一つのIDを付ける。要件IDは、検査の診断で報告する規則（rule）でもある（[VAL-07](common/v1alpha1/03-validation.md)）。
- 一つの系列（IDの接頭辞）は、一つの種類（版パッケージ、履歴マニフェスト等。共通の型を一つの種類とみなす）に属する。同じ種類の版のディレクトリは、同じ系列を使う。系列の名前は、種類の間で重ならない。
- 番号は、系列の中で読む順に01から振る。一度公開した版（[版の状態](#版の状態)）で使った番号を、後の版で別の意味に使ってはならない（MUST NOT）。廃止した番号は欠番として残す。
- 要件IDは版ごとに意味を持つ。同じIDでも、版が違えば別の規則である。

| ディレクトリ | 系列 |
|---|---|
| common/v1alpha1 | CORE、CHAR、VAL、SRCM、CONF、TYPE、TIME、CHG、FIXREF、VIEW、XREF |
| common/v1alpha2 | CORE、CHAR、VAL、SRCM、CONF、TYPE、TIME、CHG、FIXREF、VIEW、XREF |
| common/v1alpha3 | CORE、CHAR、VAL、SRCM、CONF、TYPE、TIME、CHG、FIXREF、VIEW、XREF、CLREF |
| common/v1alpha4 | CORE、CHAR、VAL、SRCM、CONF、TYPE、TIME、CHG、FIXREF、VIEW、XREF、CLREF |
| v1alpha2 | BASIC、MAN、MD、HEAD、NUM、DIR、DISP、AST、SRC、ID、REF、PARA、LIST、TABLE、PRE、TOC、AMEND |
| v1alpha3 | BASIC、MAN、MD、HEAD、NUM、DIR、DISP、AST、SRC、ID、REF、PARA、LIST、TABLE、PRE、TOC、AMEND |
| v1alpha4 | BASIC、MAN、MD、HEAD、NUM、DIR、DISP、AST、SRC、ID、REF、PARA、LIST、TABLE、PRE、TOC、AMEND、RUBY、FIG |
| v1alpha5 | BASIC、MAN、MD、HEAD、NUM、DIR、DISP、AST、SRC、ID、REF、PARA、LIST、TABLE、PRE、TOC、AMEND、RUBY、FIG |
| loj-history/v1alpha1 | HIST、REV |
| loj-history/v1alpha2 | HIST、REV |
| loj-history/v1alpha3 | HIST、REV |
| loj-collation/v1alpha1 | COLL |
| loj-glyphs/v1alpha1 | GLYPH |
| loj-glyphs/v1alpha2 | GLYPH |
| loj-glyphs/v1alpha3 | GLYPH |
| loj-registry/v1alpha1 | REG、RID |
| loj-registry/v1alpha2 | REG、RID |
| loj-registry/v1alpha3 | REG、RID |
| loj-rebuild/v1alpha1 | REB、REBR |
| loj-rebuild/v1alpha2 | REB、REBR |

## 組み合わせて使える版

[CORE-05](common/v1alpha1/01-overview.md)の対応表である。検査器は、この表の組だけを処理すればよい。共通の型のv1alpha3では、凍結した版を処理しないことも許す（[CORE-05](common/v1alpha3/01-overview.md#core-05-種類ごとの版と対応表)、[凍結した版](#凍結した版)）。再構築報告の版と登録台帳の版は、組を区別する列にせず、[再構築報告の版](#再構築報告の版)と[登録台帳の版](#登録台帳の版)で定める。この二つの節の表も、CORE-05の対応表の一部である。

| 組 | `loj` | `loj-history` | `loj-glyphs` | 共通の型 | `loj-collation` |
|---|---|---|---|---|---|
| 1 | v1alpha2 | v1alpha1 | v1alpha1 | v1alpha1 | なし |
| 3 | v1alpha3 | v1alpha1 | v1alpha1 | v1alpha2 | なし |
| 4 | v1alpha2 | v1alpha1 | v1alpha2 | v1alpha1 | なし |
| 5 | v1alpha3 | v1alpha1 | v1alpha2 | v1alpha2 | なし |
| 11 | v1alpha4 | v1alpha1 | v1alpha2 | v1alpha3 | なし |
| 13 | v1alpha4 | v1alpha2 | v1alpha3 | v1alpha3 | v1alpha1 |
| 14 | v1alpha4 | v1alpha3 | v1alpha3 | v1alpha4 | v1alpha1 |
| 15 | v1alpha5 | v1alpha3 | v1alpha3 | v1alpha4 | v1alpha1 |

- 組2・6・7・8〜10・12は欠番である。欠番の番号を、別の組に使わない。
- 組2・6・7は、組1・5・4と登録台帳の版だけが違う組であった（登録台帳の版は、組1・4・5が`loj-registry/v1alpha1`、組2・6・7が`loj-registry/v1alpha2`）。登録台帳の版を列から外したので（[DDR-038](../docs/design-decisions/038-rebuild-versions.md#登録台帳の版を組の列から外す)）、組2に当たっていた入力は組1に、組6に当たっていた入力は組5に、組7に当たっていた入力は組4に当たる。
- 組8〜10・12は、再構築報告の版を列としていたときに、`loj-rebuild/v1alpha2`の再構築報告を持つRecordのために設けた組であった。再構築報告の版を列から外したので（[DDR-038](../docs/design-decisions/038-rebuild-versions.md#再構築報告の版を組の列から外す)）、組8に当たっていた入力は組3に、組9・10に当たっていた入力は組5に、組12に当たっていた入力は組11に当たる。
- 版を上げるときは、行を加える。公開した版だけで新しい組を作るときも行を加える。行の追加は、処理の対象とする組を増やすものであり、各版の適合の結果、診断の規則、ASTを変えない（[CORE-04・05](common/v1alpha1/01-overview.md)）。種類の列を外して行をまとめるときは、どれかの組に当たっていた入力が、共通の型の版の同じ組に当たり続けるようにする。当たる入力は増えるだけなので、行の追加と同じ扱いである。
- 組14は、組13から組15へ移る途中の記録版が当たる組である。履歴マニフェストの版は`metadata`で、版パッケージの版は`migration`で変え、一つのcommitにまとめられない（[CHG-09](common/v1alpha4/07-changes.md#chg-09-migrationの検査)）。組14に留まってもよい。組14・15の版のうち、共通の型のv1alpha4、`loj-history/v1alpha3`、`loj/v1alpha5`は草案である（[版の状態](#版の状態)）。
- 組13〜15では照合記録を使える。ほかの組では照合記録を置かない。組11・13〜15で条項参照の解決を定める。共通の型のv1alpha2は、L2を定める`loj/v1alpha3`とだけ組み合わせる。L2を定めない`loj/v1alpha2`の組（組1・4）は、共通の型のv1alpha1を使い、L2の合格を正式に宣言できない（[VAL-01](common/v1alpha1/03-validation.md)）。
- `loj/v1alpha1`の版パッケージは、どの組にも含まない。

### 再構築報告の版

再構築報告（`rebuild.yaml`）は、旧リポジトリから移したRecordだけが持つ（[REBR-01](loj-rebuild/v1alpha2/02-report.md)）。対応表の列にせず、どの組にも付けられる付属物とし、組ごとに置ける版を次の表で定める。

| 組 | 再構築報告の版 |
|---|---|
| 1・4 | `loj-rebuild/v1alpha1` |
| そのほかのすべての組 | `loj-rebuild/v1alpha2` |

- 再構築報告を持つRecordが組に当たるのは、報告を除くファイルの版がその組の列の版に当たり、かつ報告の版がこの表のその組の版であるときである。再構築報告を持たないRecordは、報告を除くファイルの版だけで組に当たる。[CORE-05](common/v1alpha3/01-overview.md)が組の列の版に当たるというときの再構築報告の版は、この表で読む。
- 組1・4の版は、[REB-01](loj-rebuild/v1alpha1/01-rebuild.md#reb-01-対象と新しい版で書くこと)が旧リポジトリからの再構築で指定する`loj/v1alpha2`の組の版である。
- 組を加えても、再構築報告の版と、報告を持つかどうかで分けた行は加えない。再構築報告の項目（[REBR-02](loj-rebuild/v1alpha2/02-report.md)）は、ほかの種類の版によらないためである。新しい組で報告が引く要件の意味が変わり、`loj-rebuild/v1alpha2`で書けなくなる場合は、再構築報告の新しい版を設けて、この表を直す。
- 再構築報告は正本のファイルであり、再構築を終えた後に取り除く規則はない。報告を持つ法令リポジトリも、報告を除くファイルを新しい組の版に移せば、その組で読める。新しく登録するRecordは報告を持たない。

### 登録台帳の版

登録台帳は、法令リポジトリとは別の一つのリポジトリに置き、その版は法令リポジトリと別に上げる。対応表の列にせず、組の共通の型の版ごとに、一緒に読める登録台帳の版を次の表で定める。

| 共通の型 | 読める登録台帳の版 |
|---|---|
| v1alpha1 | `loj-registry/v1alpha1`、`loj-registry/v1alpha2`、`loj-registry/v1alpha3` |
| v1alpha2 | `loj-registry/v1alpha1`、`loj-registry/v1alpha2`、`loj-registry/v1alpha3` |
| v1alpha3 | `loj-registry/v1alpha1`、`loj-registry/v1alpha2`、`loj-registry/v1alpha3` |
| v1alpha4 | `loj-registry/v1alpha1`、`loj-registry/v1alpha2`、`loj-registry/v1alpha3` |

- 登録台帳を入力に含む検査（L4等）でRecordが組に当たるのは、Recordのファイルの版がその組の列の版に当たり、かつ入力の登録台帳の版が、この表のその組の共通の型の行にあるときである。登録台帳を読まない検査では、Recordのファイルの版だけで組に当たる。
- 登録台帳の版とは、登録台帳のRecordのファイルに共通の`schemaVersion`の版をいう。`schemaVersion`が処理不能のファイル（知らない版等）は、版を決めるのに使わない。版を決めるのに使うファイルが一つもない登録台帳は、組を限らない。版の違うRecordのファイルが混ざる登録台帳は、どの組とも一緒に読めない組み合わせである。IDの衝突の比べ方（RID-01）等が版によって違い、一つの登録台帳をどの版の規則で読むかを決められないためである。登録台帳の版を上げるときは、すべてのRecordのファイルを一つのcommitで移せば、版の混ざる記録版はできない。
- 共通の型の版と登録台帳の版は、同じ規則を違う内容で定めることがある。いまの版で当たるのは、参照の値を登録台帳のRecordの別名（`aliases`）で解決するかである。組の共通の型の版が解決のしかたを定めていれば（v1alpha3以後。例: v1alpha3の[VAL-03](common/v1alpha3/03-validation.md#val-03-判定の入力と対象の記録版)）それにより、定めていなければ（v1alpha1・v1alpha2）登録台帳の版のRID-03による。例えば、組11・13〜15では、`loj-registry/v1alpha1`の登録台帳でも別名で解決しない。組1・3・4・5では、`loj-registry/v1alpha1`・`v1alpha2`の登録台帳は別名で解決し、`loj-registry/v1alpha3`の登録台帳は別名で解決しない。
- 登録台帳だけを対象とする検査（REG・RIDの規則の検査）は、組によらず、登録台帳の版の要件と、それが引く共通の型の版の要件で判定する。共通の型の版は、`loj-registry/v1alpha1`・`v1alpha2`では`common/v1alpha1`、`loj-registry/v1alpha3`では`common/v1alpha3`である。版の混ざる登録台帳の検査が処理不能となる理由の示し方は、common/v1alpha3の[VAL-04](common/v1alpha3/03-validation.md#val-04-結果の値)にある。公開した共通の型（v1alpha1・v1alpha2）だけを実装する検査器には及ばず、その理由の示し方は、それらの版のVAL-04（[common/v1alpha1](common/v1alpha1/03-validation.md#val-04-結果の値)、[common/v1alpha2](common/v1alpha2/03-validation.md#val-04-結果の値)）による。
- 登録台帳の新しい版を設けるときは、一緒に読める共通の型の行にだけ加える。L4が登録台帳から読む値（Recordの`id`、`status`、`replacedBy`、`numbers`）の形か意味が変わる版は、それを読めない共通の型の行に加えない。
- 公開した版の組み合わせをこの表から除かない。除くと、処理できていた入力が処理不能になるためである。

## 適合ケースが前提とする組

適合ケースのスイート（`conformance/`の索引ごとのケースの集まり。索引の`suite`で示す）ごとに、期待結果が前提とする[対応表](#組み合わせて使える版)の組を次のとおり定める。

| スイート | 前提とする組 |
|---|---|
| common/v1alpha1 | 1・4 |
| common/v1alpha3 | 11・13 |
| common/v1alpha4 | 14・15 |
| loj/v1alpha2 | 1・4 |
| loj/v1alpha3 | 3・5 |
| loj/v1alpha4 | 11・13 |
| loj/v1alpha5 | 15 |
| loj-history/v1alpha1 | 1・4 |
| loj-history/v1alpha3 | 14・15 |
| loj-collation/v1alpha1 | 13 |
| loj-glyphs/v1alpha1 | 1 |
| loj-glyphs/v1alpha2 | 4 |
| loj-glyphs/v1alpha3 | 13 |
| loj-registry/v1alpha1 | 1・4 |
| loj-registry/v1alpha2 | 1・4 |
| loj-registry/v1alpha3 | 11・13 |
| loj-rebuild/v1alpha1 | 1・4 |
| loj-rebuild/v1alpha2 | 3・5・11・13 |

- この表は、各スイートの期待結果がどの組の規則で書かれたかを示す。ケースを実行する組をこの表の組に限る規則は、[CONF-05](common/v1alpha3/04-conformance.md#conf-05-適合ケースが前提とする組)（common/v1alpha3以後）にだけある。公開した共通の型（v1alpha1・v1alpha2）のCONF-01はこの表を引かず、この表は公開した版のケースの期待結果と判定の規則を変えない。それらの版だけを実装する検査器は、表に挙げた組の規則でケースを実行すれば、期待結果と比べられる。
- 一つの入力が、共通の型の版の違う二つ以上の組に当たることがある。例えば、版パッケージを持たない履歴だけの法令リポジトリ（`loj-history/v1alpha1`）は、組1・3・4・5・11に当たる。どの組を処理する検査器かによって、そのRecordの組（[CORE-05](common/v1alpha3/01-overview.md#core-05-種類ごとの版と対応表)）が変わり、診断の規則の版と判定の規則が変わりうる。loj-history/v1alpha1のスイートの履歴だけの法令リポジトリの負例は、組1・4の規則（共通の型のv1alpha1）の診断を期待する。同じ形の入力を組11で判定するケースは、common/v1alpha3のスイートにある（common-056・057）。
- 各スイートの組は、そのスイートの版を含む組（登録台帳のスイートでは、その版の登録台帳を一緒に読める組）のうち、スイートの期待結果が書かれた共通の型の版の組である。例えば、loj-registry/v1alpha1の登録台帳はどの組とも一緒に読めるが、そのスイートの期待結果は共通の型のv1alpha1の規則で書かれている（共通の型の診断は`common/v1alpha1`である）ので、組1・4とする。loj-rebuild/v1alpha2のスイートは、組3と組13の入力と、組に当たらない入力（rebuild-008）を持つので、再構築報告v1alpha2を付けられるすべての組とする。
- 組を加えても、既存のスイートの行の組は変えない。既存のケースの期待結果は、行に挙げた組の規則で書いたものだからである。新しい組の規則による期待結果は、その組を挙げるスイートのケースとして加える。種類の列を外して行をまとめたときは、欠番にした組の番号を、まとめた先の組に替える。スイートを加えるときは、この表に行を加える。
- 表のすべてのスイートを一度ずつ挙げること、挙げた組が対応表にあり、その組のスイートの種類の列（共通の型のスイートは共通の型の列、再構築報告のスイートは[再構築報告の版](#再構築報告の版)の表、登録台帳のスイートは[登録台帳の版](#登録台帳の版)の表の、組の共通の型の行）にスイートの版があることは、`scripts/verify.py`が検査する。

## 版の状態

版は、草案・公開・凍結のいずれかの状態にある。草案と公開は「[規範とするもの](#規範とするもの)」の表の「状態」の列で、凍結は「[凍結した版](#凍結した版)」の表で示す。この二つの表を、版の状態の正とする。

| 状態 | 意味 | 変更 |
|---|---|---|
| 草案 | `main`にあるが、公開していない版 | 版番号を上げずに、意味を変えてよい（MAY）。要件IDの番号も付け直してよい（MAY） |
| 公開 | 表の状態を「公開」とした変更が、`main`に入った版 | 意味を変えない。意味を変えることは、[CORE-04](common/v1alpha1/01-overview.md)の要件が禁じている。意味を変えない修正（誤字、リンク、説明の補足）はできる |
| 凍結 | 公開した版のうち、保守を止めた版 | 内容を変えてはならない（MUST NOT） |

- 版は、表の状態を「公開」とした変更が`main`に入った時点で、公開した版になる。`main`に置いただけでは、公開にならない。
- 意味を変えるとは、いずれかの入力について、適合の結果、診断の規則、ASTのいずれかが変わることをいう。曖昧さを解く修正も、期待結果が変わるなら、意味を変える修正である。
- [対応表](#組み合わせて使える版)に組み合わせを加えることは、版の意味を変えることに当たらない。公開した版の[CORE-05](common/v1alpha1/01-overview.md#core-05-種類ごとの版と対応表)は、表にない組み合わせを検査器が処理しなくてよいとするだけで、その入力の合格・不合格を定めないためである。
- 次の変更は、適合の結果、診断の規則、ASTのいずれも変えない限り、意味を変えない: schemaの`description`と`$comment`、「参考」と示した付録、`docs/`の文書、`examples/`の例。
- 草案の版は、予告なく変わる。草案の版に依存する実装は、その変更に追随する必要がある。
- 公開した版を、草案に戻してはならない（MUST NOT）。
- 版を公開したcommitには、Gitのタグを打たなければならない（MUST）。タグの名前は、schemaVersionと同じにする（例: `loj/v1alpha2`、`loj-history/v1alpha1`）。schemaVersionを持たない共通の型は、`common/v1alpha1`のように`common/<版>`とする。打ったタグを、動かしたり削除したりしてはならない（MUST NOT）。
- 本書の要件IDを持たない規則（要件IDの付け方、版の状態、タグ）は、仕様の資料の管理の規則である。法令データの検査の対象ではなく、診断の規則にならない。表の形は`scripts/verify.py`が検査し、そのほかはレビューと公開の手順（[CONTRIBUTING](../CONTRIBUTING.md)）で確かめる。
- タグは、公開したcommitの目印である。表の状態とタグが食い違う場合は、表の状態に従い、食い違いを欠陥として報告する。

## 凍結した版

| 版 | 状態 | 後継 |
|---|---|---|
| [v1alpha1](v1alpha1/01-overview.md)（`loj/v1alpha1`） | 凍結。内容を変えない。検査器と適合データが対応し続けることを求めない | `loj/v1alpha2` |

- 共通の型のv1alpha3では、凍結した版を検査器が処理しないことを許す。処理しない版は知らないschemaVersionとして処理不能とし、対応表の組の行は除かない（[CORE-05](common/v1alpha3/01-overview.md#core-05-種類ごとの版と対応表)）。処理しない版で書いた正本のcommitと、その版から移す`migration`のcommitを変更検査で検査し直すと、その版のファイルの内容を読む判定は処理不能となり、結果は未完了となる（[CHG-04](common/v1alpha3/07-changes.md#chg-04-astを生成できない版)）。
- 版を凍結する前に、次を確かめる。これらは仕様の資料の管理の規則であり、手順は[CONTRIBUTING](../CONTRIBUTING.md#版の凍結)にある。
  - 後継の版が公開されており、凍結する版から後継の版へ移る道があること。版パッケージでは、後継の版の`migration`の対応表（[CHG-09](common/v1alpha3/07-changes.md#chg-09-migrationの検査)）または再構築（`loj/v1alpha1`から`loj/v1alpha2`へ）、ほかの種類では`metadata`による版の変更である。移る道のない版は凍結しない。
  - 知られている法令リポジトリと登録台帳の移行の状況（移行を終えたか、移行のcommitを変更検査で検査したか）を、凍結のPRに添えること。すべてのリポジトリの移行を終えることは、凍結の条件にしない。
- 移行のcommitを含む範囲を検査した当時の結果（検査器のcommit、仕様のタグ、検査の範囲、結果）を残すこと、凍結した版を処理できる検査器を使い続けるかは、運用（[リポジトリ管理ガイドライン](https://github.com/law-of-japan/loj-repository-management-guideline)）で扱う。
