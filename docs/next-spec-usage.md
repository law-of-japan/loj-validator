# 次期仕様の使い方

ディレクトリと`law.yaml`の既定の経路です。固定している仕様のcommit、検査と適合ケースの一覧、設計と制限は[次期仕様の実装](next-spec-implementation.md)（英語）にあります。
`--format json`の出力の形と互換性の方針は[出力JSONの契約](output-contract.md)に定めています。

## 書式

```text
loj-validator check PATH [--level L0|L1|L2|L3|L4]... [--category NAME]... [--check NAME]...
                         [--format json|text] [--ast FILE] [--registration-space SPACE] [--record ID]
loj-validator check --registry DIR --repository DIR... --registration-space SPACE
loj-validator check BUNDLE [--repository-kind law|registry] [--base COMMIT] --head COMMIT
                           [--legacy-boundary COMMIT]
loj-validator check BUNDLE --registry DIR --reference REF --registration-space SPACE
```

`PATH`は版パッケージ、法令リポジトリ、登録台帳です。検査を指定しなければ入力に適用する検査を実行します。
L3の区分は `historyStructure`・`evidence`、L4は `relationResolution`・`relationConsistency`・`timeConsistency`・`displayConsistency`です。
`displayConsistency`は採用中の番号主張と表示の不一致を警告します。
適合レベルとは別に `registry`・`rebuild`・`change`・`reference`を選べます。

## 読む版と組み合わせ

版パッケージは`loj/v1alpha2`・`loj/v1alpha3`・`loj/v1alpha4`と`loj/v1alpha5`を読みます。`loj/v1alpha3`は、号の表示番号に
「第一」のような順位表示（「第」と漢数字一成分）を認めます（DISP-01）。本文と別表で`role=header`を持つ行を扱い、別表の表と行をL2で参照できます。リンク先の`lojxref:`は予約され、L1の違反になります（REF-08）。
登録台帳のRecordは`loj-registry/v1alpha1`・`loj-registry/v1alpha2`と`loj-registry/v1alpha3`を読み、Recordごとに宣言した版で検査します。
`loj-registry/v1alpha3`では、Recordのファイル名が`id`と一致することをREG-01で検査し、一致しないRecordはファイル名と`id`の両方をIDの衝突（RID-01）の確認に使います。
`loj-registry/v1alpha2`では、名称（`names`）をREG-06で検査し、名称を参照の解決に使いません。
字体注記は`loj-glyphs/v1alpha1`・`loj-glyphs/v1alpha2`と`loj-glyphs/v1alpha3`を読み、ファイルごとに宣言した版で検査します。
`loj-glyphs/v1alpha2`では、Unicode 15.1のUnihanでIRG出典がK0だけの互換漢字を`selected`とした注記を、
L3根拠のGLYPH-06の違反にします。

履歴マニフェストは`loj-history/v1alpha1`・`loj-history/v1alpha2`と`loj-history/v1alpha3`を読みます。
`loj-history/v1alpha2`以降では、適用の条件（`applicability.conditions`）の`scope`と`provisions`（条件が関わる規定）の`nodes`も、その条件を持つ版のノードと照合します（L3根拠のTYPE-07）。`provisions`が空ならHIST-07の違反です。`common/v1alpha3`以降の組では、欠落範囲（`text.gaps`）と文言の食い違い（`text.variances`）の`scope`の`nodes`も同じように照合します。`gaps`では、図のある箇所の番号（「第一条第一項」等）で、その中の図のノードを指せます。

`loj-history/v1alpha3`では、次の二つも検査します。

- 法令で変えられた前の定め（時点値の`previousTerms`）の形をTIME-08で、その中の時点値をほかの時点値と同じ規則（TIME-02〜04）で検査します。前の定めは、施行の順序や時点の一致の検査には使いません。改正によるRevision（`basis`が関係の内訳を参照するもの）の`effective`に`previousTerms`を書くと、HIST-05の違反です。前の定めは内訳の側に書きます。前の定めを変えた法令（`changedBy`）が登録台帳にあるかは、L4のXREF-01で示します。
- 適用の条件の`afterTermination: true`は、履歴マニフェストに`termination`（効力の終了）がなければHIST-07の違反です。`false`はいつでも書けます。最後のRevisionに書き忘れたことや、最後でないRevisionに`true`を書いたことは報告しません。

一緒に読むファイルの版は、仕様の対応表（CORE-05、組1・3・4・5、組11・13・14・15）の組に当たらなければなりません。
当たらないときは、その検査を不合格にせず未完了（終了コード3）にし、CORE-05の診断を一つ出します。
法令リポジトリのL3と再構築報告の検査は、履歴・版パッケージ・字体注記・再構築報告の版で判断します。
たとえば、再構築報告`loj-rebuild/v1alpha1`を持つリポジトリで`loj/v1alpha3`の版パッケージを読むと未完了になります。
再構築報告は`loj-rebuild/v1alpha1`と`loj-rebuild/v1alpha2`を読みます。再構築報告の版は別の表で組に対応し、`loj-rebuild/v1alpha1`は組1・4、`loj-rebuild/v1alpha2`はそれ以外の組で検査します（REB-01）。
組に当たらないときは、CORE-05の代わりに`loj-rebuild/v1alpha2`のREBR-01の診断で理由を示し、未完了にします。
L0・L1は版パッケージごとの検査なので、組み合わせによらず実行します。
バイトの規則かYAMLのデータモデル（構文エラー、重複キー、複数文書等）に反するYAMLのファイルは、`schemaVersion:`で始まる行から版を読みます。知っている版ならその版の違反とし、読めないか知らない版なら未完了にして、違反は報告しません。その行が二つ以上あるときは、値がすべて同じ場合だけ読めます。行末のコメントは値に含めるので、コメントのある行や、JSONの形で書いたファイル、空のファイルからは版を読めません。
`glyphNotes`が指す`glyphs.yaml`がない場合は、L3（根拠）を未完了とし、理由をGLYPH-01の診断で示します。履歴マニフェストの側では、これとは別に、`loj-history/v1alpha2`以降ではHIST-08の違反になります。`loj-history/v1alpha1`の仕様はこれを違反とするかを定めていないので、L3（履歴構造）をHIST-08の判定不能として未完了にします。
版パッケージの`law.yaml`がないか読めない場合は、理由をBASIC-01の診断で示し、未完了にします。
`common/v1alpha3`以降の組（組11・13・14・15）の法令リポジトリでは、履歴マニフェストの`complete`・`partial`の版をすべてL0〜L2の対象とします。`law.yaml`がない版があると、ほかの版に違反があれば不合格、なければ未完了です。対象かどうかや場所を決められない版（mappingでない、`text.status`がないか知らない値、本文があるのにrevision_idがないか書式を誤っている）も、版パッケージを開かずに同じ扱いとし、理由をHIST-01の診断で示します。`absent`の版は数えません。撤回・統合・分割した版も、本文があれば対象です。
この組の法令リポジトリでは、版パッケージの診断に`revision`（revision_id）を付け、位置の`path`は`law.yaml`のあるディレクトリからの相対パスで示します。ほかの組では`revision`を付けず、`path`は`versions/<revision_id>/`から始まります。L3（履歴構造）のHIST-08の違反は、これとは別に報告します。
`history.yaml`がないか読めない、知らない`schemaVersion`である、CORE-03に反する、`revisions`がないか配列でないか空のときは、対象の版が分からないので、L0〜L2を未完了とし、理由をHIST-01の診断で示します。`versions/`の下から版を推し量りません。`history.yaml`も`law.yaml`も`records/`もなく`versions/`があるディレクトリは、法令リポジトリとして扱います。
公開した共通の型の組（組1・3・4・5）の仕様はこれらの扱いを定めていないので、`law.yaml`がない版は従来どおりL0・L1の集計に入りません。
登録台帳の版は組を区別しません。どの組の法令リポジトリも、`loj-registry/v1alpha1`・`v1alpha2`・`v1alpha3`のどの登録台帳とも一緒に読めます。
登録台帳のRecordの版はそろっていなければなりません。版の違うRecordが混ざる登録台帳は、登録台帳の検査でもL4でも未完了になります。登録台帳の検査では、理由を`CORE-05`の診断一件（位置なし）で示し、登録台帳の違反（Recordのファイルの違反、置き場所の違反、IDの衝突など）は報告しません。
L4は、すべてのリポジトリが一つの組に当たればその組で、当たらなければRecordごとに決めた組で判定します。Recordごとに判定するのは組11・13・14・15のRecordで、組1・3・4・5のRecordは、すべての入力が同じ組に当たるときだけ判定します。それらが混ざると、組11以降のRecordの判定は続け、組1・3・4・5のRecordの判定だけを未完了にします。

## 変更検査

変更検査は、`--base`の後から`--head`までの各commitを、その親と比べて検査します。`--base`を省くと、`--head`から辿れるすべてのcommitを、最初のcommit（親のないcommit）から検査します。最初のcommitは変更前の版がないものとして検査します。法令（`--repository-kind law`、既定）では `revisionAdd`、登録台帳（`--repository-kind registry`）では `metadata` を宣言します。READMEだけを置く初回にも同じ規則を適用します。親のないcommitが二つ以上ある履歴では、それらを合わせるmergeのcommitがCHG-03の違反になります。`--base`がbundleにない、`--head`そのもの、または`--head`から辿れないときは、どのcommitも検査せずにCHG-07の違反（終了コード1）とします。
規則は、commitのファイルを読む共通の版で決まります。`common/v1alpha3`以降の組（組11・13・14・15）に当たるcommitでは、mergeのcommitと種類の誤った最初のcommitをCHG-06、正本のデータのファイルのモードをCHG-08で報告します。それ以外では従来どおりCHG-03・CHG-02です。`--head`がbundleにないときは未完了です。本文の一部が欠けた版（`text.status: partial`）は、`common/v1alpha3`以降の組のcommitと`migration`では、L1に合格すればほかの版と同じくASTを比べます。L1に合格しない版と、それ以外の組の`partial`の版は、CHG-04の判定不能です。検査するcommitが10,000を超えるときは、どのcommitも検査せずに未完了（終了コード3）とします。検査が1時間を超えたときも、次のcommitに進まずに未完了とします。ただし、それまでに違反を見つけていれば、結果は違反（終了コード1）です。
旧リポジトリのcommitの上に始めた法令リポジトリでは、`--legacy-boundary`に旧履歴の境界（正本ブランチの最初のcommitの親）を与えます。境界とその祖先は旧履歴のcommitとして検査せず、境界を親とするcommitを最初のcommitとして、境界の木と比べずに検査します。`--base`が旧履歴のcommitのときも、最初のcommitから検査します。mergeの別の親から入る枝は、境界から辿れなければ検査します。境界はファイルやcommitメッセージから推定しません。省くと従来どおりです。境界がbundleにない、`--head`そのもの、`--head`から辿れない、または登録台帳の検査に与えたときは、どのcommitも検査せずにCHG-03の違反（終了コード1）とします。
`LoJ-Change: migration`のcommitは、`common/v1alpha3`（移す前か後のファイルが組14・15のものなら`common/v1alpha4`）で検査し、診断もこの版のCHG-09で出します（範囲の外のファイルの変更はCHG-02）。すべての版パッケージを`loj/v1alpha2`または`loj/v1alpha3`から`loj/v1alpha4`へ一度に移し、`loj/v1alpha4`のASTの対応表（`schemaVersion`だけを置き換える）で変換した旧ASTが新ASTと一致することを確かめます。`loj/v1alpha2`から移す版は、`lojref:`・`lojxref:`で始まるリンク（大文字・小文字を区別しない）を持ってはなりません。どちらの版から移す場合も、ルビのタグ（`ruby`・`rt`・`rp`）を、見出しの中も含めて持ってはなりません。
`loj/v1alpha4`から`loj/v1alpha5`へも同じように移せます。この場合、リンクとルビのタグについての前提はありません。`loj/v1alpha5`から戻すことと、`loj/v1alpha3`以前から直接移すことはできません。履歴マニフェストの版は`migration`で変えられないので、先に`metadata`のcommitで`loj-history/v1alpha3`にして組14へ移り、次に`migration`で組15へ移ります。
変えてよいのは版パッケージのファイルと、再構築報告の`schemaVersion`（`loj-rebuild/v1alpha1`から`v1alpha2`）だけです。字体注記は値を、履歴マニフェストはファイルを保ちます。移した後のファイルの版は対応表の組に当たらなければなりません。移す前か後の版のASTを作れないときは、その版をCHG-04の判定不能（終了コード3）とします。

## 版内参照（L2）

版パッケージの既定はL0・L1です。`loj-validator check DIR --level L2 --format json`で
`loj/v1alpha3`以降の版内参照を検査します。たとえば`[第二条](lojref:main/article/2)`は、同じ版の別ファイルにある第二条も指せます。
通常のリンク、固定参照（`loj:`）、印のない他法令の語句は対象外です。インラインの印はL1の意味ASTでは表示語句だけになります。
報告は、`loj/v1alpha2`では`common/v1alpha1`、`loj/v1alpha3`では`common/v1alpha2`、`loj/v1alpha4`では`common/v1alpha3`、`loj/v1alpha5`では`common/v1alpha4`に従います。
`nodeReferences`に印ごとの`target`と`result`を出し、L1合格時には表示語句の`from`（ノードIDとコードポイント単位の開始位置・長さ）も出します。
版全体で`lojref:`リンクが2万件、または展開後のリンク先の合計が16 MiBを超えると、L1・L2は未完了になります。
空の表示語句は位置を診断に示します。印がない場合は`notApplicable`、`loj/v1alpha2`でのL2は`incomplete`です。
`common/v1alpha3`以降の組の法令リポジトリに`--level L2`を指定すると、すべての版のL2をまとめて示します。印のない版は除いて決めます。`nodeReferences`の各項目の`revision`が、印のある版のrevision_idです（版パッケージを入力とするときは出しません）。ほかの組の法令リポジトリのL2は`notApplicable`です。

## ルビ（`loj/v1alpha4`以降）

`loj/v1alpha4`以降では、本文のルビを`旗<ruby>竿<rt>ざお</rt></ruby>`の形で書きます。属性のあるタグ、大文字のタグ、`<rp>`、入れ子、行をまたぐ形等、この形の一部でないルビのタグはL1のRUBY-01の違反です。
意味ASTの`text`には親字だけが残り、ノードの`rubies`に`offset`（ノード自身の本文でのコードポイント単位の位置）・`base`（親字）・`text`（ルビ）を出します。ルビのないノードには`rubies`を出しません。L2と条項参照の`from`の位置と長さも、親字に置き換えた後で数えます。
見出しと項の見出しにはルビを書けません。コードの中やエスケープした字列は、ルビのタグとして扱いません。`loj/v1alpha3`以前では、タグは本文にそのまま残ります。
組13・14・15では、ルビの字の字体注記を`field: ruby`と`ruby`（`rubies`の中の0始まりの順序）で書きます。ルビの中の〓・互換漢字・異体字セレクタにも注記が必要です。組11では、ルビの字は字体注記の検査の対象になりません。

## 図（`loj/v1alpha4`以降）

項・号・細分の本文と附属資料では、原典の図の位置に`<!-- loj:figure number=1 -->`を書きます。終了のマーカーはありません。`number`は同じ親の中の順序で、1からの連番でないものと重複はL1のFIG-01の違反です。
表のセル、列記、改正内容（中の項・号・細分を含む）等に置いた図はDIR-02の違反です。`loj/v1alpha3`以前では未知のマーカー（DIR-01）です。
意味ASTでは、本文も子もない`Figure`のノードになります。版内参照と条項参照では図を指せません。図の書き漏らしは検査しません。

## 削除した項・号・細分（`loj/v1alpha5`）

原典が番号を残して本文を「削除」とした項・号・細分は、開始のマーカーに`status=deleted`を書きます（DISP-02）。意味ASTは`status: deleted`、`content: []`になり、「削除」の字は残りません。

```markdown
<!-- loj:item number=3 status=deleted -->
三　削除
<!-- loj:end-item -->
<!-- loj:item number=19:20 status=deleted -->
十九及び二十　削除
<!-- loj:end-item -->
```

二つ以上の号をまとめた表示は、範囲の番号（`19:20`）を持つ一つの号にします。範囲に含まれる番号をほかの号に使うとDIR-02の違反です。範囲は号だけに使えます。
`status=deleted`のない`三　削除`は、「削除」という本文を持つ号として読み、違反にしません。付け忘れは検査で分かりません。
対象範囲（Scope）の`text`や条項参照が範囲の中の一つの号を指すときは、番号で照合できないので、L3根拠のTYPE-07は判定不能（未完了）、参照の印は参照先がないものとします。

## 番号のない分類の見出し（`loj/v1alpha5`）

編・章・節等の並びに置かれた番号のない見出し（「總則」等）は、直前の行に`numbering=none`の`heading`のマーカーを書きます（HEAD-06）。

```markdown
<!-- loj:heading kind=part numbering=none -->
# 總則
```

意味ASTの`number`は`null`、ノードIDは`…/part/unnumbered`になります。`kind`は、同じ親の中で次にある番号のある分類（なければ直前のもの）と同じでなければなりません。同じ親の同じ種類の二つ目はHEAD-02の違反です。マーカーのない番号のない見出しは、従来どおりHEAD-01の違反です。
本文を複数のファイルに分けるとき、二つ目以降のファイルは見出しから始まると定められているので（MAN-03）、このマーカーの直前でファイルを分けることはできません。

## 条項参照（組11・13・14・15）

`loj/v1alpha4`以降の `[第四条](lojxref:7qx2m4d9ab#main/article/4)` などの構文と配置をL1で検査します。L2の印には数えません。
`loj-validator check --registry REG --repository SOURCE --repository TARGET --registration-space loj --check L4/clauseReference --format json` で条項参照を解決します。
`--category clauseReference` でも選べます。既定と `--level L4` だけの区分は従来どおりです。
`clauseReferences` に印ごとの位置、リンク先、結果、Record、候補版を返します。ディレクトリ入力では記録版を特定できないため `snapshots` は空です。
版を省略した場合は施行日と基礎状態から候補を求めます（CLREF-01〜03）。期間中の消失や削除した条・項・号・細分は警告、未取得や候補の結果の分岐は未完了です。
期間中の後続版を再検査できないとき（本文がない、欠落に重なる、版パッケージを取得できない・処理不能・L1不合格）は、その後続版についてCLREF-03の判定不能を出しますが、区分の結果には数えません。
参照先のRecordが組に当たらないとき、その履歴マニフェストが処理不能のとき、候補の版パッケージの版が参照元の版パッケージの版と違うときは、参照先を読む印の結果を`unprocessable`とし、区分は未完了になります。
印のRecord IDは、登録台帳のRecordの`id`とだけ比べます。別名や大小文字だけが違う値は`unavailable`です。

## 原典照合（組13・14・15）

`loj-validator check REPO --check L3/sourceMatch --format json` で明示的に選びます。`--category sourceMatch` も使えます。
`loj-history/v1alpha2` 以降の各版について、`loj/v1alpha4` 以降の本文と `versions/<revision_id>/collation.yaml`（`loj-collation/v1alpha1`）を照合します。
字体注記は `loj-glyphs/v1alpha3` を使います。本文があるのに照合記録がない場合は未完了です。

資料は既定でリポジトリ内の `artifacts/<SHA-256の小文字16進64桁>.bin` だけを読みます。
`--artifact-base https://example.org/store` を付けた場合に限り、手元にない資料を `curl` で指定先の `<小文字16進64桁>.bin` から取得します。
入力中のURL、リダイレクト、curl設定ファイル、環境変数によるプロキシ設定は使いません。HTTPの2xx以外は取得失敗とします。1ファイル16 MiB、版パッケージ・照合記録・字体注記・資料の合計128 MiBまでです。
取得失敗やハッシュ不一致は未完了（終了コード3）です。ハッシュの一致は資料の真正性を証明しません。

`sourceMatch.nodes` は版とノードごとの結果、`matched` は翻字と一致した数、`confirmed` は人の確認だけの数、`networkUsed` は外部取得の有無です。
比較はCRLFだけをLFと同じとみなします。確定した不一致は違反（終了コード1）で、診断の `difference` に位置、両側の文字列、差の種類、出典を返します。
本文が一致したノードでは、翻字の `rubies` も比べます。翻字に `rubies` がなければ、ルビはないものとします。ルビの差は `field: ruby` とし、差のあるルビごとに一件を、親字の位置とルビの全体で示します。
図は字を比べず、資料の実体と `verification.state` だけで決めます。`confirmed` なら確認済み、それ以外は判定不能（`unverified`）です。図に翻字を置くとCOLL-01の違反です。`gaps` に挙げた図は対象から除きます。

## 登録空間

`--registration-space`は登録台帳の登録空間を明示する任意の入力で、書式は `[a-z][a-z0-9-]*`、既定値はありません。
`space.yaml`から推定しません。未入力でもspaceを省略したRecordRefは同じ台帳で解決しますが、
明示spaceの解決と文字列表記への変換は判定不能です。別空間の参照は未取得となります。
登録台帳の `replacedBy` は同じ台帳で解決する必要があるため、別空間を明示した場合は違反です。
`loj-registry/v1alpha3`では、`id`を読めないRecordのファイル（知らない版、YAMLの構文エラー等）が台帳にある間、どのRecordにも見つからない `replacedBy` を違反とせず判定不能とします。

## 出力

JSONは必ず `target.repository`・`target.commit`、`results`、`diagnostics`を含みます。
ディレクトリ入力の `target.commit` は空文字であり、特定の記録版への適合の主張には使えません。
bundle入力では特定できたcommitを返します。変更検査では`target.commit`が`--head`のcommitで、報告の共通の版が`common/v1alpha3`以降のときは、与えた`--base`と`--legacy-boundary`を`target.base`と`target.legacyBoundary`に記録し、人が読む出力の先頭にも`target:`の行で示します。`common/v1alpha1`・`common/v1alpha2`の報告には記録しないので、実行した引数と合わせて保存してください。L3/L4のRecord別結果は `--record ID` で選択します。
省略時は全体の集計です。選択時はそのRecordの判定だけを返すため、照合に不要な別Recordの読込失敗は含みません。
`--record`は法令リポジトリ/L4入力、`--registration-space`は登録台帳を伴う入力、`--ast`は版パッケージ入力でだけ使えます。
Rust APIでは `Report.records` からRecord別報告を取得できます。
参照結果は `references`・`resolution` で返します。診断の元UTF-8バイト位置は `location.path/start/end`、
バイト位置のないYAMLの意味診断は `location.file/pointer` です。位置を推測して埋めません。

## 終了コード

終了コードは0が合格、1が違反、2が引数・設定・出力エラー、3が未完了（または合格した対象なし）です。
違反があれば1を優先し、違反がなく判定不能なら3になります。警告・保留は合否を変えません。
HIST-06/12の警告専用の順序比較は、判定不能でも合否を変えません。
`--format json`ではエラーの場合もJSONを一つだけ標準出力に返します。
報告を出さずに終わったとき（引数の誤り、`--ast`の書き込みの失敗、中断等）は `{"error":{"kind","message"}}` を返します。
`kind`の値と、終了コード3で「対象なし」と「未完了」を見分ける規則は、[出力JSONの契約](output-contract.md)にあります。

## 中断

Unixの次期仕様CLIは、検査中のSIGINT/SIGTERMを中断要求として扱います。実行中のgitプロセスグループを停止してから一時ディレクトリを回収し、終了コード3を返します。JSON出力は `{"error":{"kind":"incomplete","message":"validation interrupted"}}` です。git以外の検査も、ファイル・Revision・Record・法令リポジトリ・commit・参照ごとと、Markdownのトークン・ノードごとに中断を確認して打ち切ります。1回のYAML解析、1ファイルのCommonMark解析やハッシュ計算、ブロック中のファイル操作は中断できず、完了まで待ちます。

検査・出力文字列の生成から戻った直後に中断フラグを1回確認し、その時点で結果を確定します。フラグが立っていれば、生成済みの違反結果も中断結果へ置き換えます。確定後のシグナルは出力を変更せず、繰り返しのシグナルも強制終了にはなりません。SIGKILL・abort・ホスト障害での回収は保証しません。Windows・v1alpha1・legacyの中断動作は従来どおりです。

Rust APIでは `law_semantic::cancellation::with_flag` で中断フラグのスコープを与えられます（ライブラリはシグナルハンドラを登録しません）。スコープ内でフラグが立つと、次期仕様の公開検査関数（`checks::run`・`run_with_space`、`v1alpha2::check`、`fixref`の検査）は、選択したすべての結果を未完了にし、部分的な診断・参照結果・ASTを捨てて、VAL-04の判定不能の診断を1件返します。スコープの外では結果は変わりません。

## 適合ケース

次期仕様の`spec`・`schemas`・`conformance`は`vendor/loj-spec`へ固定しています。
適合ケースは`cargo test -p law-semantic --test next_conformance --locked`で実行し、
`LOJ_CONFORMANCE_REPORT_DIR`にディレクトリを設定すると、suiteごとのJSON結果を保存します。
固定テストの成功は、未知の全入力への完全適合や法的正確性の証明ではありません。
