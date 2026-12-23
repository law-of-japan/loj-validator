# loj-registry/v1alpha3 — 登録台帳

本ディレクトリは、法令を同定するRecordの集合である登録台帳と、Record IDの要件を定める。[loj-registry/v1alpha2](../v1alpha2/01-registry.md)の要件を、共通の型の版[common/v1alpha3](../../common/v1alpha3/01-overview.md)の要件と型を引く形に揃えた版である。どの共通の型の版の組と一緒に読めるかは、[登録台帳の版](../../README.md#登録台帳の版)による。v1alpha2のRecordは、`schemaVersion`を替えれば本版のRecordとして同じ意味を持つ（v1alpha3の共通の型のSourceは、資料の実体`artifacts`を任意で持てる）。本ディレクトリの要件と[Recordのファイルのschema](../../../schemas/loj-registry/v1alpha3/record.schema.json)を規範とする。共通の型は[共通の型](../../common/v1alpha3/05-types.md)による。

## REG-01 置き場所と形式

- 登録台帳は、法令リポジトリとは別の一つのリポジトリに置く。

  ```text
  <登録台帳のリポジトリ>/
    space.yaml                  # 登録空間の識別子（RID-04）
    records/
      <Record ID>.yaml          # Recordごとに一つ
  ```

- Recordごとに一つのファイルとし、ファイル名はRecord IDとしなければならない（MUST）。ファイルの`id`は、ファイル名と一致しなければならない（MUST）。
- `schemaVersion`の値は`loj-registry/v1alpha3`とする。値の厳密な一致、schemaへの適合、YAMLのデータモデルは[CORE-02・CORE-03](../../common/v1alpha3/01-overview.md)、ほかの値（知らない版を含む）の処理不能は[VAL-04](../../common/v1alpha3/03-validation.md)、schemaに合わない箇所の診断の規則は[VAL-07](../../common/v1alpha3/03-validation.md)による。schemaは閉じており、未知のフィールドを拒否する。本要件は、これらの違反と処理不能の理由を報告する規則である。
- 正本ブランチのGit履歴を、登録台帳の記録版の履歴とする（[CORE-01](../../common/v1alpha3/01-overview.md)）。
- 撤回・統合・分割したRecordのファイルを削除してはならない（MUST NOT）。
- `space.yaml`の形は本版では定めない。検査器は`space.yaml`を読まず、登録空間の識別子を入力として受け取る（[VAL-03](../../common/v1alpha3/03-validation.md)）。
- 登録台帳の検査（schema、ファイル名とID、`supersedes`・`replacedBy`の解決、採用中の番号主張の数、IDの衝突、Recordの中の名称の重複）は、L4の入力の前提として行い、適合レベルとは別に報告する。その結果を適合レベル（L0〜L4）の結果として主張しないことは、[VAL-07](../../common/v1alpha3/03-validation.md#val-07-規則と診断)による。

## REG-02 Recordのファイル

| フィールド | 必須 | 内容 |
|---|---|---|
| `schemaVersion` | 必須 | `loj-registry/v1alpha3` |
| `id` | 必須 | Record ID（ファイル名との一致は[REG-01](#reg-01-置き場所と形式)による） |
| `label` | 任意 | 表示用のラベル。表示用の値であり、扱いは[CORE-02](../../common/v1alpha3/01-overview.md#core-02-ファイルの種類とschemaversion)による |
| `aliases` | 任意 | 旧リポジトリの以前の名前の一覧。各項目は`id`、`evidence`、`verification` |
| `status` | 必須 | `provisional`（仮登録）／`active`／`merged`／`split`／`withdrawn` |
| `identity` | 必須 | 同一性の確認。対象を指す資料・調査の記録（`evidence`）と`verification` |
| `collection` | 必須 | 本文の取得状況`state`。`collected`（法令リポジトリに本文がある）／`notCollected`（取得していない）／`nonexistentConfirmed`（本文が存在しないことを確認した） |
| `repository` | 条件付き | 法令リポジトリの`location`（例: `github.com/law-of-japan/19480720-law-178`）と`canonicalBranch`（正本ブランチ。例: `main`） |
| `sources` | 必須（空可） | Sourceの一覧 |
| `numbers` | 必須（空可） | 番号主張の一覧（REG-03） |
| `externalIds` | 必須（空可） | 外部識別子の一覧（REG-05） |
| `names` | 必須（空可） | 名称（法令略称・通称）の一覧（REG-06） |
| `replacedBy` | `merged`・`split`で必須 | 統合先、または分割先の候補の一覧。各項目は`record`（RecordRef）、`evidence`、`verification` |

- 本文のパッケージのないRecordも登録できる。
- `repository`は、`collection.state`が`collected`のとき、または法令リポジトリに関係・Revisionを記録するとき、持たなければならない（MUST）。法令リポジトリを持たないRecordは`repository`を持たない。リポジトリが移転したら更新する。
- `provisional`のRecordの`identity.verification.state`を、`confirmed`にしてはならない（MUST NOT）。
- `notCollected`から、本文の不存在を推論してはならない（MUST NOT）。
- 題名と法令の種別は、登録台帳に持たない。版ごとに版パッケージ（`law.yaml`の`title`・`type`）にあり、改正で変わり得るためである。表示には`label`を使う。題名と別に法令を指す名前は、`names`に置く（REG-06）。
- `merged`・`split`でないRecordは、`replacedBy`を持ってはならない（MUST NOT）。
- 分割先が確定していない候補は、`verification.state: unverified`で残す。
- `replacedBy`の各項目の`record`は、同じ登録台帳のRecordに解決できなければならない（MUST）。`space`が登録空間の入力と異なる`record`は、他の登録空間のRecordを指すので、この要求に反する。統合・分割の先は、同じ登録空間のRecordである。
- 登録台帳に`id`を読めないRecordのファイルがあり、`id`を読めたRecordのどれにも前項の`record`を解決できないときは、前項の違反とせず、判定不能（`undetermined`）として本要件の規則で報告しなければならない（MUST）。
  - `id`を読めないRecordのファイルとは、処理不能のファイル（読めないファイル、知らないschemaVersionのファイル等。[VAL-04](../../common/v1alpha3/03-validation.md#val-04-結果の値)）と、[CORE-03](../../common/v1alpha3/01-overview.md#core-03-ファイルのバイトとyamlのデータモデル)の違反のあるファイル（`schemaVersion`の行から版を読めたものを含む）をいう。schemaに合わないだけのファイルは、これに当たらない。
  - そのファイルの名前が`record`の`id`と一致するかは問わない。解決はファイル名と比べず（[VAL-03](../../common/v1alpha3/03-validation.md#val-03-判定の入力と対象の記録版)）、ファイル名と`id`が違うファイルもありうるので、読めない`id`が`record`の指すものでないとは言えないためである。
  - `space`が登録空間の入力と異なる`record`は、登録台帳のどのRecordも指さないので、`id`を読めないファイルがあっても前項の違反である。
  - `id`を読めないファイルそのものの違反と処理不能の理由は、本項とは別に、[REG-01](#reg-01-置き場所と形式)の診断で示す。
- 効力の終了（廃止・失効）は、`status`で表さない（[HIST-12](../../loj-history/v1alpha1/01-history.md)）。
- `withdrawn`は、登録した対象が法令として存在しないこと（誤登録等）を確認して、登録を撤回したことを表す。L4では、不存在確認済みのRecordとする（[XREF-01](../../common/v1alpha3/10-cross-record.md)）。本文の不存在（`collection.state: nonexistentConfirmed`）とは別である。

## REG-03 番号主張

| フィールド | 必須 | 内容 |
|---|---|---|
| `id` | 必須 | ファイルの中で一意な識別子 |
| `state` | 必須 | `exists`（番号がある）／`nonexistent`（番号がないことを確認した）／`unknown`／`illegible`（判読不能）／`conflicting`（資料の間で食い違う） |
| `raw` | `exists`・`illegible`・`conflicting`で必須 | 出典で観測した表記（例: `法律第百七十八号`）。`conflicting`では、資料ごとの表記を`{source, raw}`の一覧（2件以上）とし、ほかの`state`では文字列とする |
| `structured` | 任意 | `system`（採番の体系。例: 法律）、`period`（採番の期間。原表記の`raw`と、明治6年以後はグレゴリオ暦の範囲`gregorian: {from, to}`）、`issuer`（発令機関。原記載の順の一覧）、`series`（`state`: `regular`／`none`／`unknown`と原表記）、`number`（番号の成分。v1alpha2のNUM-01の正規の形） |
| `evidence` | 必須 | 出典と箇所。索引の転記（Sourceの`kind: index`・`egov`）と公布の原典（`promulgation`）を区別できる |
| `verification` | 必須 | 確認状態 |
| `decision` | 必須 | `adopted`（採用）／`pending`（保留）／`retracted`（撤回）。理由を`reason`に書く |
| `supersedes` | 任意 | 訂正前の主張の`id` |
| `glyphs` | 任意 | `raw`の字体注記。形は字体注記（loj-glyphs）のGLYPH-04・05により、`node`の代わりに主張の`id`で指し、`offset`は`raw`の中の位置とする |

- 一つの欄の上書きで、番号を訂正してはならない（MUST NOT）。訂正はREG-04による。
- `raw`を正規化した値で置き換えてはならない（MUST NOT）。
- 採用中の番号主張は、法令番号の正である。版パッケージの`law.number`は表示用の写しであり、食い違いはL4の表示の整合で警告とする（[XREF-05](../../common/v1alpha3/10-cross-record.md)）。
- 採番の期間を、西暦年だけに縮めてはならない（MUST NOT）。一つの暦年が二つの元号の期間に分かれる場合（昭和64年と平成元年等）も、`gregorian`の範囲で表す。
- 発令機関は、公布・発令の時のものとする。現在の所管から逆算してはならない（MUST NOT）。
- `decision: adopted`の主張は、同時に二つ以上あってはならない（MUST NOT）。資料の間の食い違いで決められないときは、`conflicting`の主張を一つ採用するか、すべてを`pending`にする。
- `unknown`の番号を持つRecord同士を、番号の一致で同一と判断してはならない（MUST NOT）。番号の成分の完全な一致は照合の候補にとどめ、自動で統合しない。

## REG-04 訂正と履歴

- 番号主張の訂正は、新しい主張を加えて`supersedes`で訂正前の主張を指し、訂正前の主張を`decision: retracted`にする。訂正前の主張を削除してはならない（MUST NOT）。
- `supersedes`は、同じファイルの主張を指さなければならない（MUST）。
- 番号以外の値（`label`、`names`、`repository`等）の訂正と削除は、Git履歴で追う。
- 判断を記録した日時は、その主張を加えた・変えたcommitの日時とする。データに日時の欄を設けない。

## REG-05 外部識別子

- `externalIds`の各項目は、`issuer`（発行元。例: `egov`）、`kind`（対象の種別。例: `law`）、`value`、`evidence`、`verification`を持つ。
- 版を対象とする外部識別子（e-Govの法令履歴ID等）は、履歴マニフェストのRevisionの`externalIds`に置き（HIST-09）、登録台帳に置いてはならない（MUST NOT）。
- 外部の収録の単位がLoJのRecordと一致すると仮定してはならない（MUST NOT）。一つの外部IDが複数のRecordに対応する場合は、候補をすべて`unverified`で残す。
- 外部IDの変更で、Record IDを変えてはならない（MUST NOT）。

## REG-06 名称

- `names`は、題名と別に法令を指して使われる名前（名称）の一覧である。表示と検索に使う。題名は登録台帳に持たない（[REG-02](#reg-02-recordのファイル)）。

| フィールド | 必須 | 内容 |
|---|---|---|
| `id` | 必須 | 名称の識別子 |
| `kind` | 必須 | `abbreviation`（法令略称。公的な資料が、題名を略した名前として示すもの）／`commonName`（通称。題名と別に、その法令を指して使われる名前） |
| `value` | 必須 | 出典で観測した名前の表記。空でない |
| `evidence` | 必須（一つ以上） | 出典と箇所 |
| `verification` | 必須 | 確認状態 |

- `id`は、Recordの`names`の項目の中で一意でなければならない（MUST）。番号主張・Source等の`id`とは別に数える。
- 一つのRecordの`names`に、同じ`kind`と`value`の組を持つ項目を、二つ以上置いてはならない（MUST NOT）。`value`は、コードポイントの列として比べる。別のRecordの名称と同じであることは妨げない。
- `value`を、正規化した値で置き換えてはならない（MUST NOT）。表記の違う名前（例: 「国民祝日法」と「祝日法」）は、別の項目とする。
- `evidence`は、確認状態によらず一つ以上とする（表の「必須（一つ以上）」）。確認済みの名称がEvidenceを持たないことは、[TYPE-05](../../common/v1alpha3/05-types.md)の違反でもある。根拠を示せない名前は、名称として記録しない。
- 名称は、表示と検索のための値（表示用の値）である。参照の解決等に使わないことは、[CORE-02](../../common/v1alpha3/01-overview.md#core-02-ファイルの種類とschemaversion)による。
- 名称の一致から、二つのRecordを同一と判断してはならない（MUST NOT）。別の法令が同じ名前で呼ばれることがある。
- 一覧の順序は、意味を持たない。表示に使う名前の選び方は、表示する実装が決める。
- 名称が使われた期間と、名称の字体注記は、本版では記録しない。
- 名称の訂正と、誤って加えた名称の削除は、番号主張と違って主張を残さず、Git履歴で追う（[REG-04](#reg-04-訂正と履歴)）。名称の`verification.state`を`retracted`にしてはならない（MUST NOT）。撤回した名称は、項目を削除する。
- どの資料を名称の根拠とするか（例: 評価を含む呼び名を記録するか）は、運用で定める（[要件の適用対象](../../README.md#要件の適用対象)）。
