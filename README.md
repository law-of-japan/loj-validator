# loj-validator

適合レベルは検証対象ごとに独立しています。L1等の合格は、番号の小さいレベルの合格を保証しません。
L0〜L4の定義と現行仕様との対応は[適合レベル定義](docs/conformance-levels.md)を参照してください。

日本の法令Markdown（law-of-japan形式）を、**構造**と**意味**の2層で検証するRust製CLIとライブラリ。

- 構造層: 上流の [schematter](https://github.com/iwe-org/schematter)（`schematter-lib` 0.2.0）でdocument-schemaに照らし、正規化した見出し木とブロックを検査する。
- 意味層: 本リポジトリの `law-semantic` が、Markdownを宣言的プロファイルで意味AST（Law / Chapter / Article / Paragraph / Item / Supplement）へ写像し、JSON Schema・関係制約・同一ファイル内参照を検査する。

状態: 初期実装。crates.ioへは公開しない（全crateが `publish = false`）。

法令リポジトリのPR・pushで検査する場合は、[再利用ワークフロー](docs/reusable-workflow.md)を利用できます。
既定では検査器をソースからビルドします。`validator-version`と`validator-sha256`で版とハッシュを固定すると、リリースのビルド済みバイナリを使います（[リリースのバイナリを使う](docs/reusable-workflow.md#リリースのバイナリを使う)）。

## loj-spec v1alpha1（Manifest形式）

`law.yaml`と列挙されたMarkdownを、固定仕様commit
`b704631b6501a0a01c1eb6faf99cfe16a4bccfa9`のL0/L1で検証します。

```sh
loj-validator check . --profile v1alpha1
loj-validator check law.yaml --profile v1alpha1 --level L0
loj-validator check . --profile v1alpha1 --level L1 --format json --strict
loj-validator check legacy.md --profile legacy --structure-schema schemas/law-of-japan.structure.yaml
```

**互換性のない変更:** ディレクトリと`law.yaml`の既定は、次期仕様（`loj/v1alpha2`）になりました。
v1alpha1のデータは`--profile v1alpha1`を付けて検査します。付けずに検査すると、
`schemaVersion`が`loj/v1alpha1`なので、知らない版として「未完了」（終了コード3）になります。
v1alpha1の既定のレベルはL1です。v1alpha1では法令IDと構造をManifestから取得するため、
`--law-id`と`--structure-schema`は併用できません。既存のプロファイルJSON指定と旧APIは維持しています。
以下の従来の「使い方」はlegacy形式の説明です。

| 新形式の状態 | 終了コード | 意味 |
|---|---:|---|
| Passed | 0 | 指定レベルの検査に違反なし |
| Failed | 1 | 仕様違反を検出 |
| Error | 2 | 読込不能・未対応version等 |
| Incomplete | 3 | 入力サイズ等の実装上限により検査未完了 |

`--strict`の有無によらずIncompleteは非ゼロです。引数エラーは従来のエラー形式・終了コード2です。
JSONの`ast`はL1合格時のみ完全な規範ASTを返し、L0または不合格時はnullです。
`diagnostics[].rule`は規範要件ID、`code`は実装の診断コードです。例えば`DISP-01`は表示番号の不整合です。
`file`と`span.start/end`は元ファイルのUTF-8バイト半開区間で、日本語・絵文字・CRLFを含めて数えます。
`sources`は元入力、`sourceMap`はIDごとのノード位置列、`positions`はノード位置と本文片の対応です。
失敗時の位置は回復過程の情報であり、完全ASTの存在を示しません。

複数ファイル附属資料はMAN-03に対応しています。後続ファイルは空白以外のMarkdown本文で開始でき、条見出しは不要です。
非最終ファイルのフェンスコードとHTMLブロックには明示終端が必要です（HTML種類6〜7は空行）。
最終ファイルは通常のCommonMark EOF終端を許します。違反はL1でMAN-03/Failedとなり、L0ではこの意味検査を行いません。

入力は正常・不正の別なく16 MiB/ファイル、law.yamlを含む128 MiB総量で制限します。
読込前にサイズを確認し、ストリーム読込にも残量上限を適用します。
ファイル伸長の検出には最大1バイトの先読みを許し、超過入力を保持せず読込を停止します。
保持する元入力バイト量の上限であり、JSONやASTを含むプロセスメモリの上限ではありません。

v1alpha1の正式適合データはライセンス・commit・SHA-256一覧とともに`vendor/loj-spec-v1alpha1`へ、
次期仕様（`loj/v1alpha2`ほか）の`spec`・`schemas`・`conformance`は`vendor/loj-spec`へ固定し、
`cargo test --workspace --locked`で全正式ケースを検査します。
個別実行は`cargo test -p law-semantic --test v1alpha1_conformance --locked`です。
`LOJ_CONFORMANCE_REPORT`に絶対パスを設定すると、ケース別JSON結果を保存します。

[設計と制限](docs/v1alpha1-implementation.md)を参照してください。
次期仕様（`loj/v1alpha2`・`loj/v1alpha3`、履歴マニフェスト、字体注記、登録台帳、再構築報告、L3・L4、変更・参照の検査）は
[次期仕様の実装](docs/next-spec-implementation.md)を参照してください。
`--format json`の出力の形と互換性の方針は[出力JSONの契約](docs/output-contract.md)に定めています。
`law.yaml`とディレクトリの既定は次期仕様で、v1alpha1は`--profile v1alpha1`で選びます。
次期仕様の適合ケースは`cargo test -p law-semantic --test next_conformance --locked`で実行し、
`LOJ_CONFORMANCE_REPORT_DIR`にディレクトリを設定すると、suiteごとのJSON結果を保存します。
固定テストの成功は、未知の全入力への完全適合や法的正確性の証明ではありません。

## 次期仕様の使い方

固定仕様は `08be65d3149579dc759adcec4cdea94bf5794782`、対応済みの版の規範適合ケースは845件です。
版パッケージは`loj/v1alpha2`・`loj/v1alpha3`と草案の`loj/v1alpha4`を読みます。`loj/v1alpha3`は、号の表示番号に
「第一」のような順位表示（「第」と漢数字一成分）を認めます（DISP-01）。本文と別表で`role=header`を持つ行を扱い、別表の表と行をL2で参照できます。リンク先の`lojxref:`は予約され、L1の違反になります（REF-08）。
登録台帳のRecordは`loj-registry/v1alpha1`と`loj-registry/v1alpha2`を読み、Recordごとに宣言した版で検査します。
`loj-registry/v1alpha2`では、名称（`names`）をREG-06で検査し、名称を参照の解決に使いません。
字体注記は`loj-glyphs/v1alpha1`・`loj-glyphs/v1alpha2`と草案の`loj-glyphs/v1alpha3`を読み、ファイルごとに宣言した版で検査します。
`loj-glyphs/v1alpha2`では、Unicode 15.1のUnihanでIRG出典がK0だけの互換漢字を`selected`とした注記を、
L3根拠のGLYPH-06の違反にします。

一緒に読むファイルの版は、仕様の対応表（CORE-05、組1〜7、草案の組8〜13）の組に当たらなければなりません。
当たらないときは、その検査を不合格にせず未完了（終了コード3）にし、CORE-05の診断を一つ出します。
法令リポジトリのL3と再構築報告の検査は、履歴・版パッケージ・字体注記・再構築報告の版で判断します。
たとえば、再構築報告`loj-rebuild/v1alpha1`を持つリポジトリで`loj/v1alpha3`の版パッケージを読むと未完了になります。
再構築報告は`loj-rebuild/v1alpha1`と草案の`loj-rebuild/v1alpha2`を読みます。`loj-rebuild/v1alpha2`は、版パッケージが`loj/v1alpha3`（組8〜10）か`loj/v1alpha4`（組12）のときに検査します（REB-01）。
組に当たらないときは、CORE-05の代わりに`loj-rebuild/v1alpha2`のREBR-01の診断で理由を示し、未完了にします。
L0・L1は版パッケージごとの検査なので、組み合わせによらず実行します。
登録台帳の検査はRecordの版がそろっていること、L4は登録台帳とリポジトリを合わせた版で判断します。

```text
loj-validator check PATH [--level L0|L1|L2|L3|L4]... [--category NAME]... [--check NAME]...
                         [--format json|text] [--ast FILE] [--registration-space SPACE] [--record ID]
loj-validator check --registry DIR --repository DIR... --registration-space SPACE
loj-validator check BUNDLE [--repository-kind law|registry] [--base COMMIT] --head COMMIT
                           [--legacy-boundary COMMIT]
loj-validator check BUNDLE --registry DIR --reference REF --registration-space SPACE
```

`PATH`は版パッケージ、法令リポジトリ、登録台帳です。検査を指定しなければ入力に適用する検査を実行します。
変更検査は、`--base`の後から`--head`までの各commitを、その親と比べて検査します。`--base`を省くと、`--head`から辿れるすべてのcommitを、最初のcommit（親のないcommit）から検査します。最初のcommitは変更前の版がないものとして検査します。法令（`--repository-kind law`、既定）では `revisionAdd`、登録台帳（`--repository-kind registry`）では `metadata` を宣言します。READMEだけを置く初回にも同じ規則を適用します。親のないcommitが二つ以上ある履歴では、それらを合わせるmergeのcommitがCHG-03の違反になります。検査するcommitが10,000を超えるときは、どのcommitも検査せずに未完了（終了コード3）とします。検査が1時間を超えたときも、次のcommitに進まずに未完了とします。ただし、それまでに違反を見つけていれば、結果は違反（終了コード1）です。
旧リポジトリのcommitの上に始めた法令リポジトリでは、`--legacy-boundary`に旧履歴の境界（正本ブランチの最初のcommitの親）を与えます。境界とその祖先は旧履歴のcommitとして検査せず、境界を親とするcommitを最初のcommitとして、境界の木と比べずに検査します。`--base`が旧履歴のcommitのときも、最初のcommitから検査します。mergeの別の親から入る枝は、境界から辿れなければ検査します。境界はファイルやcommitメッセージから推定しません。省くと従来どおりです。境界がbundleにない、`--head`そのもの、`--head`から辿れない、または登録台帳の検査に与えたときは、どのcommitも検査せずにCHG-03の違反（終了コード1）とします。
`LoJ-Change: migration`のcommitは、草案の`common/v1alpha3`で検査し、診断もこの版で出します。すべての版パッケージを`loj/v1alpha2`または`loj/v1alpha3`から`loj/v1alpha4`へ一度に移し、`loj/v1alpha4`のASTの対応表（`schemaVersion`だけを置き換える）で変換した旧ASTが新ASTと一致することを確かめます。`loj/v1alpha2`から移す版は、`lojref:`・`lojxref:`で始まるリンク（大文字・小文字を区別しない）を持ってはなりません。
変えてよいのは版パッケージのファイルと、再構築報告の`schemaVersion`（`loj-rebuild/v1alpha1`から`v1alpha2`）だけです。字体注記は値を、履歴マニフェストはファイルを保ちます。移した後のファイルの版は対応表の組に当たらなければなりません。移す前か後の版のASTを作れないときは、その版をCHG-04の判定不能（終了コード3）とします。
L3の区分は `historyStructure`・`evidence`、L4は `relationResolution`・`relationConsistency`・`timeConsistency`・`displayConsistency`です。
`displayConsistency`は採用中の番号主張と表示の不一致を警告します。
適合レベルとは別に `registry`・`rebuild`・`change`・`reference`を選べます。
版パッケージの既定はL0・L1です。`loj-validator check DIR --level L2 --format json`で
`loj/v1alpha3`と`loj/v1alpha4`の版内参照を検査します。たとえば`[第二条](lojref:main/article/2)`は、同じ版の別ファイルにある第二条も指せます。
通常のリンク、固定参照（`loj:`）、印のない他法令の語句は対象外です。インラインの印はL1の意味ASTでは表示語句だけになります。
報告はこの版では`common/v1alpha2`、従来の版では`common/v1alpha1`に従います。
`nodeReferences`に印ごとの`target`と`result`を出し、L1合格時には表示語句の`from`（ノードIDとコードポイント単位の開始位置・長さ）も出します。
版全体で`lojref:`リンクが2万件、または展開後のリンク先の合計が16 MiBを超えると、L1・L2は未完了になります。
空の表示語句は位置を診断に示します。印がない場合は`notApplicable`、`loj/v1alpha2`でのL2は`incomplete`です。

草案の組11では、`loj/v1alpha4` の `[第四条](lojxref:7qx2m4d9ab#main/article/4)` などの構文と配置をL1で検査します。L2の印には数えません。
`loj-validator check --registry REG --repository SOURCE --repository TARGET --registration-space loj --check L4/clauseReference --format json` で条項参照を解決します。
`--category clauseReference` でも選べます。既定と `--level L4` だけの区分は従来どおりです。
`clauseReferences` に印ごとの位置、リンク先、結果、Record、候補版を返します。ディレクトリ入力では記録版を特定できないため `snapshots` は空です。
版を省略した場合は施行日と基礎状態から候補を求めます。期間中の消失や削除条は警告、未取得や候補の結果の分岐は未完了です。

### 原典照合（草案の組13）

`loj-validator check REPO --check L3/sourceMatch --format json` で明示的に選びます。`--category sourceMatch` も使えます。
`loj-history/v1alpha2` の各版について、`loj/v1alpha4` の本文と `versions/<revision_id>/collation.yaml`（`loj-collation/v1alpha1`）を照合します。
字体注記は `loj-glyphs/v1alpha3` を使います。本文があるのに照合記録がない場合は未完了です。

資料は既定でリポジトリ内の `artifacts/<SHA-256の小文字16進64桁>.bin` だけを読みます。
`--artifact-base https://example.org/store` を付けた場合に限り、手元にない資料を `curl` で指定先の `<小文字16進64桁>.bin` から取得します。
入力中のURL、リダイレクト、curl設定ファイル、環境変数によるプロキシ設定は使いません。HTTPの2xx以外は取得失敗とします。1ファイル16 MiB、版パッケージ・照合記録・字体注記・資料の合計128 MiBまでです。
取得失敗やハッシュ不一致は未完了（終了コード3）です。ハッシュの一致は資料の真正性を証明しません。

`sourceMatch.nodes` は版とノードごとの結果、`matched` は翻字と一致した数、`confirmed` は人の確認だけの数、`networkUsed` は外部取得の有無です。
比較はCRLFだけをLFと同じとみなします。確定した不一致は違反（終了コード1）で、診断の `difference` に位置、両側の文字列、差の種類、出典を返します。


`--registration-space`は登録台帳の登録空間を明示する任意の入力で、書式は `[a-z][a-z0-9-]*`、既定値はありません。
`space.yaml`から推定しません。未入力でもspaceを省略したRecordRefは同じ台帳で解決しますが、
明示spaceの解決と文字列表記への変換は判定不能です。別空間の参照は未取得となります。
登録台帳の `replacedBy` は同じ台帳で解決する必要があるため、別空間を明示した場合は違反です。

JSONは必ず `target.repository`・`target.commit`、`results`、`diagnostics`を含みます。
ディレクトリ入力の `target.commit` は空文字であり、特定の記録版への適合の主張には使えません。
bundle入力では特定できたcommitを返します。L3/L4のRecord別結果は `--record ID` で選択します。
省略時は全体の集計です。選択時はそのRecordの判定だけを返すため、照合に不要な別Recordの読込失敗は含みません。
`--record`は法令リポジトリ/L4入力、`--registration-space`は登録台帳を伴う入力、`--ast`は版パッケージ入力でだけ使えます。
Rust APIでは `Report.records` からRecord別報告を取得できます。
参照結果は `references`・`resolution` で返します。診断の元UTF-8バイト位置は `location.path/start/end`、
バイト位置のないYAMLの意味診断は `location.file/pointer` です。位置を推測して埋めません。

終了コードは0が合格、1が違反、2が引数・設定・出力エラー、3が未完了（または合格した対象なし）です。
違反があれば1を優先し、違反がなく判定不能なら3になります。警告・保留は合否を変えません。
HIST-06/12の警告専用の順序比較は、判定不能でも合否を変えません。
`--format json`ではエラーの場合もJSONを一つだけ標準出力に返します。
報告を出さずに終わったとき（引数の誤り、`--ast`の書き込みの失敗、中断等）は `{"error":{"kind","message"}}` を返します。
`kind`の値と、終了コード3で「対象なし」と「未完了」を見分ける規則は、[出力JSONの契約](docs/output-contract.md)にあります。

Unixの次期仕様CLIは、検査中のSIGINT/SIGTERMを中断要求として扱います。実行中のgitプロセスグループを停止してから一時ディレクトリを回収し、終了コード3を返します。JSON出力は `{"error":{"kind":"incomplete","message":"validation interrupted"}}` です。git以外の検査も、ファイル・Revision・Record・法令リポジトリ・commit・参照ごとと、Markdownのトークン・ノードごとに中断を確認して打ち切ります。1回のYAML解析、1ファイルのCommonMark解析やハッシュ計算、ブロック中のファイル操作は中断できず、完了まで待ちます。

検査・出力文字列の生成から戻った直後に中断フラグを1回確認し、その時点で結果を確定します。フラグが立っていれば、生成済みの違反結果も中断結果へ置き換えます。確定後のシグナルは出力を変更せず、繰り返しのシグナルも強制終了にはなりません。SIGKILL・abort・ホスト障害での回収は保証しません。Windows・v1alpha1・legacyの中断動作は従来どおりです。

Rust APIでは `law_semantic::cancellation::with_flag` で中断フラグのスコープを与えられます（ライブラリはシグナルハンドラを登録しません）。スコープ内でフラグが立つと、次期仕様の公開検査関数（`checks::run`・`run_with_space`、`v1alpha2::check`、`fixref`の検査）は、選択したすべての結果を未完了にし、部分的な診断・参照結果・ASTを捨てて、VAL-04の判定不能の診断を1件返します。スコープの外では結果は変わりません。

## 使い方

```powershell
cargo build --locked --release
target/release/loj-validator check examples/chaptered-law.md --structure-schema schemas/law-of-japan.structure.yaml
target/release/loj-validator check examples/simple-law.md --structure-schema schemas/law-of-japan.structure.yaml --format json
```

ビルドせずに実行する場合：

```powershell
cargo run --locked -p loj-validator -- check INPUT.md --structure-schema schemas/law-of-japan.structure.yaml
```

書式：

```text
loj-validator check INPUT.md --structure-schema PATH [--profile PATH] [--law-id ID] [--format json|text]
```

| オプション | 既定値 | 説明 |
|---|---|---|
| `--structure-schema PATH` | なし（必須） | schematterのdocument-schema（YAML/JSON） |
| `--profile PATH` | 組込み `law-of-japan` | 意味層のマッピングプロファイル（JSON） |
| `--law-id ID` | `law` | 意味ASTの法令識別子。ノードIDは `law/article/1` のようになる |
| `--format json\|text` | `text` | 出力形式 |

`--law-id` の既定値はファイル名などから推測せず、固定値 `law` とする。結果を複数ファイルで比較・統合するときは明示的に指定する。

### 終了コード

| コード | 意味 |
|---|---|
| 0 | 両層とも合格 |
| 1 | 検証違反（どちらかの層が不合格） |
| 2 | ツール・設定エラー（引数誤り、入力が読めない・UTF-8でない、構造スキーマや プロファイルが壊れている等） |

入力が読める限り、**両層を常に実行する**。構造層が不合格でも、構造スキーマが壊れていても、意味層は実行され報告される（逆も同様）。設定エラーが一方にあれば全体は2になる。

### 出力

`--format json` では標準出力にJSONを1つだけ出す（ログは出さない）。引数誤り・入力読込失敗・設定エラーでもJSONとして解析できる。主なフィールド：

- `status`（`passed` / `failed` / `error`）、`exit_code`、`input`、`law_id`、`errors`（実行前エラー）、`summary`（error/warning件数）
- `layers.structure`: `status`、`engine`、`schema`、`diagnostics`、`errors`
  - 診断は `layer: "structure"`、`code: "STRUCTURE_VIOLATION"`、`keyword`、`message`、`hint`、`breadcrumb`、`schema_pointer`。schematterは原文位置を返さないため、原文範囲は付けない。
- `layers.semantic`: `status`、`profile`、`ast_version`、`mapping_complete`、`nodes`（種別ごとのノード数）、`reference_coverage`、`diagnostics`、`errors`
  - 診断はプロトタイプの形式（`code`、`severity`、`message`、`rule_id`、`node_id`、`primary_span`、`related_spans`、スキーマ違反では `instance_path`）をそのまま保ち、`layer: "semantic"` と `stage`（`mapping` / `schema` / `relational` / `reference`、`rule_id` から導出）を加える。
  - `primary_span` はUTF-8バイト範囲。text出力では行:列（文字単位）も表示する。

### 参照の扱い

対象は同一ファイル内のフラグメントリンク（`[第二条](#第二条)`）のみ。アンカー名はGitHubの基本的な見出しスラグ規則で生成する。参照先の存在・一意性・型（既定はArticle）・ラベルの条番号と参照先番号の一致を検査する。

外部URL・別ファイルへのリンクは検証しない。`REF_OUT_OF_SCOPE` 警告として診断に出し、`reference_coverage` の `out_of_scope` に数え、`complete: false` とする。この場合も終了コードは0になり得るが、「全参照の検証に合格した」ことは意味しない。text出力にも `INCOMPLETE` と表示する。意味ASTがスキーマ不適合の場合、`reference_coverage` は `null`（未評価）。

## 構成

```text
Cargo.toml                         ワークスペース（Cargo.lockで依存を固定）
crates/law-semantic/               意味層ライブラリ
  schema.json                      意味ASTのJSON Schema（2020-12、version 0.1）
  profiles/*.json                  マッピングプロファイル（law-of-japan、paragraph-headings、egov-derived-bare）
  src/mapping.rs, number.rs        Markdown→意味AST、番号正規化（マッピング）
  src/validation.rs, references.rs スキーマ・関係制約・参照解決（検証）
  tests/                           意味AST 28例、マッピング境界、参照、API
crates/loj-validator/              2層の実行とCLI
  src/lib.rs                       check / check_structure / check_semantic / 報告生成
  src/main.rs                      引数解析と出力のみ
  tests/cli.rs                     CLI統合試験
schemas/law-of-japan.structure.yaml  組込みプロファイルに合わせた既定の構造スキーマ
schemas/check-error.schema.json    次期仕様のCLIのエラー出力のJSON Schema
examples/                          架空法令の合成例
docs/                              適合レベル・実装設計と制限
```

`law-semantic` の主な公開API：

- `map_markdown(source, path, law_id, profile)` — Markdown→意味AST。`Err` はプロファイル設定エラー。Markdown側の問題はASTの `diagnostics` に入る。
- `validate(schema, data)` / `validate_document(data)` — スキーマ検査と関係検査。違反の一覧を返す。
- `resolve_references(&mut data)` — 参照解決状態を再計算してASTに書き込む。
- `reference_coverage(data)` — 参照カバレッジ。
- `normalize_number(s)`、`mapping::merge(parts)`（同一法令の複数ファイル統合）、`references::slug`。
- 定数 `SEMANTIC_SCHEMA`、`LAW_OF_JAPAN_PROFILE` ほか。

AST全体を走査する関数は入力がスキーマに適合しない場合 `Err` を返し、パニックしない。

## 既定の構造スキーマ

`schemas/law-of-japan.structure.yaml` は組込みプロファイルに対応する最小限のスキーマ：

- 法令題名（`#`）が1つ。題名より前の本文は不可。
- 題名の下に、任意の章（`第N章`）、章のない場合の条（`第N条`、`第N条のM`、`（見出し）` 付き可）、任意の附則（`附則`）。
- 章の下は条のみ。条は本文ブロック（段落、`1.` 形式の項リスト、`- 一　` 形式の号リスト、引用、表、コード）を1つ以上持ち、下位見出しを持たない。
- 附則は直接の本文、または条を持つ。

schematterは見出しレベルを正規化する（`#` の直後の `#####` は子扱い）。生の見出しレベル（プロファイルの `levels`）は意味層が検査するため、`#####` の条は構造層で合格し意味層で `UNMAPPED` となる。

## テスト

```powershell
cargo fmt --all --check
cargo test --workspace --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
```

CIの独立したジョブで、両方の`vendor/loj-spec*`のファイル集合と生バイトのSHA-256を
`SHA256SUMS.json`に照合します。欠落・一覧外のファイル・改変・シンボリックリンクを
検出します（空ディレクトリは対象外）。生成メタデータの`COMMIT`と`SHA256SUMS.json`だけは一覧比較から除外し、
通常ファイルとしての存在を確認します。`COMMIT`と実装中の固定値の一致は適合テストが確認します。
ローカルではPython 3.9以上の標準ライブラリだけで実行できます。

```powershell
python -B -m unittest discover -s scripts -p test_verify_vendor.py
python -B scripts/verify_vendor.py
```

- `law-semantic`: プロトタイプの単体試験4件（番号正規化の表形式試験2件、スラグ、フラグメント）、意味AST 28例（期待診断コード集合の完全一致）、マッピング境界17例と2表現の同等性、参照12仕様×2表現と対の同等性・アンカー重複・ソース分離、API・不正設定の試験。
- `loj-validator`: 例の両層合格、構造のみ不合格でも意味層を実行、構造を緩めた場合の意味層の項欠落・重複・リンク切れ検出、両層不合格、見出しレベル正規化の不一致、範囲外参照のカバレッジ表示、壊れたYAML/JSON/プロファイル/ファイルでの終了コード2とJSON出力、引数誤り。

試験の入力はすべて合成例。公的な法令XML/HTML、取得済みアーカイブ、評価結果の全文は含めていない。

## 対応範囲と制限

- 1回の実行で1ファイル。複数ファイルの統合は `mapping::merge` をライブラリとして提供するが、CLIにはない。
- 参照は同一ファイルのフラグメントリンクのみ。「前条」「同項」等の暗黙・相対参照、他法令・別ファイル・改正時点をまたぐ参照は対象外。
- 意味層はFront Matterを扱わない（構造層のschematterはFront Matterを分離して検査する）。
- 表のセル構造、号の入れ子（細分）の意味型付けは未対応。入れ子の号リストは `INCOMPLETE` として保持・診断する。未対応のHTML・見出し等は黙って捨てず、診断する。
- 漢数字は位取り式・数字列式と全角/半角数字のみ。大字（壱など）や曖昧な表記は拒否する。
- アンカー生成はGitHubの基本規則の実装であり、実際のレンダラーとの照合はこのリポジトリでは再実行しない。
- 合格は、このプロファイルとスキーマで表現した規則に適合することを意味し、法令としての妥当性や全法令への適合を意味しない。

## 上流と帰属

- 構造検証は [iwe-org/schematter](https://github.com/iwe-org/schematter) の `schematter-lib` 0.2.0（crates.ioの公開版、Cargo.tomlで `=0.2.0` に固定、公開APIのみ使用）。上流のライセンスはApache-2.0。上流のソースは本リポジトリに複製（vendor）していない。依存として取得される上流・推移的依存のライセンスはそれぞれの配布物に従う。
- `law-semantic` の実装・スキーマ・プロファイル・試験ケースは、所有者のプロトタイプ（評価リポジトリ `markdown-schema-evaluation` の `evaluations/semantic-layer`）から移行した。実行時・ビルド時にそのリポジトリへは依存しない。

## ライセンス

本リポジトリは [MIT License](LICENSE) で公開する。依存ライブラリにはそれぞれのライセンスが適用される。

### ビルド環境とマッピング状態

依存関係の宣言に合わせ、必要なRust版は1.88以上とする。Cargo.lockを使用する。mapping_completeはマッピング診断にerrorがないことを表し、意味ASTのスキーマ適合や参照検証完了とは別の状態である。スキーマ不適合でも、既に得られたマッピング診断を消さずに返す。

## CI

GitHub Actionsはpush・pull request・手動実行で起動する。

- Linux / Windows / macOSのstable Rustでビルド・全試験。
- LinuxのRust 1.88.0で最小対応版のビルド・全試験。
- Linuxのstable Rustで整形とClippy（警告をエラー扱い）。

すべてCargo.lockを使う。Actionは`.github/workflows/actions.lock`でコミットに固定し、権限はcontents: readのみ。公開・配布は、次の「リリースと配布」のワークフローだけが行う。

### リリースと配布

ビルド済みのCLIを[GitHub Releases](https://github.com/law-of-japan/loj-validator/releases)で配布する。crates.ioへは公開しない。

- 配布物：Linux x86_64（`x86_64-unknown-linux-musl`、静的リンク）、macOS arm64（`aarch64-apple-darwin`）、Windows x86_64（`x86_64-pc-windows-msvc`）の実行ファイルと、それらのSHA-256を並べた`SHA256SUMS`。ファイル名は`loj-validator-<版>-<target>`（Windowsは`.exe`付き）。
- 利用者は、版とSHA-256を固定して取得し、`SHA256SUMS`と照合してから実行する。再利用ワークフローでは、`validator-version`と`validator-sha256`で固定する（[再利用ワークフロー](docs/reusable-workflow.md#リリースのバイナリを使う)）。
- リリースノートには、固定しているloj-specのコミット（`SPEC_COMMIT`）と、適合ケースを通している仕様の版を書く（`scripts/release.py`が生成する）。

版は`MAJOR.MINOR.PATCH`で、ワークスペースの`Cargo.toml`の`version`に書く。1.0.0までは次のとおり上げる。

- [出力JSONの契約](docs/output-contract.md)の破壊的な変更、終了コードの意味の変更、CLIの引数の削除：MINORを上げる。
- 固定する仕様の更新、検査の追加・修正、そのほかの変更：PATCHを上げる。

手順：

1. `version`を上げるPRを`main`にマージする。
2. そのコミットに`v<版>`のタグを打ってpushする（例：`git tag v0.2.0 <commit>`、`git push origin v0.2.0`）。
3. `release`ワークフローが、タグと`version`の一致と、コミットが`main`にあることを確かめる。各対象でRust 1.88.0により全テストを実行してから`--release --locked`でビルドし、リリースを作る。同じ版のリリースがあれば失敗し、置き換えない。

ビルドのジョブは読み取りの権限だけで動き、`contents: write`はリリースを作るジョブだけが持つ。`release.yml`か`scripts/release.py`を変えるPRと手動実行では、リリースを作らずにビルドとテストだけを行う。

### GitHub Actions の依存の固定

ワークフローが使う Actions は、`.github/workflows/actions.lock` に記録したコミットで実行される（[Workflow dependency lockfiles](https://docs.github.com/en/actions/concepts/security/workflow-dependency-lockfiles)、[loj-spec#249](https://github.com/law-of-japan/loj-spec/issues/249)）。このファイルは `gh actions-lock` が生成するもので、手で編集しない。

- 準備：`gh extension install github/gh-actions-lock`
- ワークフローを加えたとき、`uses:` を変えたとき：リポジトリの根で `gh actions-lock` を実行し、ワークフローと `actions.lock` の変更を同じPRに含める。`@v4` のような参照は、`@v4.4.0` のような完全なタグに書き換わる。
- 記録したコミットを上流の新しいコミットへ進めるとき：`gh actions-lock --relock` を実行する。
- `--accept-moved` は、記録したコミットが上流から消えた理由を確かめるまで使わない。
- PRでは、`verify-lockfile` ワークフローが `gh actions-lock --verify` で食い違いを検査する。手元では、`gh actions-lock --verify-local` でネットワークを使わずに確かめられる。
- レビューでは、`actions.lock` の差分で、加わった・変わった依存の `commit` と出所（`owner_id`・`repo_id`）が意図したものかを確かめる。lockfile は意図しない変更を防ぐもので、依存が安全であることを保証するものではない。
