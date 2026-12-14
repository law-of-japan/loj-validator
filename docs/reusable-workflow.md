# 法令リポジトリの共通CI

`validate-law.yml` は次期仕様の法令リポジトリ向けの再利用ワークフローです。
法令側のコードは実行せず、固定した検査器でルートの `history.yaml` を持つ
リポジトリを検査します。v1alpha1・legacy形式は対象外です。

## 呼び出し

法令側の `.github/workflows/validate.yml` に次の設定を置きます。
`VALIDATOR_COMMIT_SHA` の2箇所を、このワークフローとスクリプトを含む
`law-of-japan/loj-validator` の同じ完全コミットSHA（40桁）へ置き換えてください。
`uses` 内は式で共通化できないため、両方を更新します。
この2箇所のSHAの不一致は自動検出しません。片方だけ更新しないでください。

```yaml
name: Validate
on:
  pull_request:
  push:
    branches: [main]
  workflow_dispatch:
permissions:
  contents: read
jobs:
  law:
    uses: law-of-japan/loj-validator/.github/workflows/validate-law.yml@VALIDATOR_COMMIT_SHA
    with:
      validator-ref: VALIDATOR_COMMIT_SHA
```

Secretsの引継ぎは不要です。検査器は公開リポジトリから取得し、既定ではRust 1.88.0で
`cargo build --release --locked` を実行します（ビルド済みのバイナリを使う方法は次の節）。PRでは合成マージコミットではなく
PRのhead、pushと手動実行ではイベントのSHAを検査します。
`pull_request_target` からは呼び出さないでください。
`GITHUB_TOKEN` の権限は `contents: read` のみです。fork由来のPRも、baseリポジトリから
イベントのhead SHAを取得します。固定したcheckoutは、全履歴の取得でそのSHAを得られない場合に
SHAを指定して追加取得するため、移動し得る `refs/pull/N/head` へは切り替えません。

## リリースのバイナリを使う

既定では、呼び出しのたびに検査器をソースからビルドします。`validator-version` と
`validator-sha256` を指定すると、ビルドの代わりに
[GitHub Releases](https://github.com/law-of-japan/loj-validator/releases) の
ビルド済みバイナリ（Linux x86_64、`loj-validator-<版>-x86_64-unknown-linux-musl`）を取得して使います。
両方を空にすると（既定）、従来どおりソースからビルドします。

| 入力 | 既定 | 内容 |
|---|---|---|
| `validator-version` | 空 | 使うリリースの版。`MAJOR.MINOR.PATCH`の形で、先頭に`v`を付けない。 |
| `validator-sha256` | 空 | そのバイナリのSHA-256（小文字の16進64桁）。`validator-version`と一緒に指定する。 |

```yaml
jobs:
  law:
    uses: law-of-japan/loj-validator/.github/workflows/validate-law.yml@VALIDATOR_COMMIT_SHA
    with:
      validator-ref: VALIDATOR_COMMIT_SHA
      validator-version: VALIDATOR_VERSION
      validator-sha256: VALIDATOR_BINARY_SHA256
```

版とハッシュは次のように固定します。

1. 使う版のリリースを選び、`VALIDATOR_COMMIT_SHA` の2箇所に、そのタグ `v<版>` が指す
   コミットの完全SHAを書きます（`git ls-remote https://github.com/law-of-japan/loj-validator refs/tags/v<版>`）。
2. リリースの `SHA256SUMS` にある `loj-validator-<版>-x86_64-unknown-linux-musl` の値を
   `validator-sha256` に書きます。この値は、呼び出し側のファイルに固定した時点のものとして扱われます。

取得したバイナリは、次をすべて満たす場合だけ使います。

- `validator-ref` のチェックアウトの版（`Cargo.toml` の `version`）が `validator-version` と一致する。
- タグ `v<版>` が `validator-ref` のコミットを指す。検査を実行するスクリプトは `validator-ref` の
  チェックアウトから実行するため、スクリプトとバイナリの版がずれないようにします。
- バイナリのSHA-256が `validator-sha256` と一致する。リリースに添付された `SHA256SUMS` だけを
  根拠にはしません。リリースが差し替えられた場合、`SHA256SUMS` も一緒に差し替えられるためです。
- バイナリの `--version` が `loj-validator <版>` を返す。

入力の形の誤り、片方だけの指定、版・タグ・ハッシュの不一致は設定エラー（終了コード2）、
タグ一覧の取得・ダウンロード・実行の失敗は未完了（終了コード3）としてジョブを失敗させます。
どちらも法令データについての所見ではありません。理由は artifact の `summary.json` に
`check: fetch-validator` の項目として保存し、検査は実行しません。
実行したバイナリのSHA-256は、ソースからビルドした場合と同じく `provenance.json` の `binarySha256` に記録します。
版を上げるときは、`VALIDATOR_COMMIT_SHA` の2箇所・`validator-version`・`validator-sha256` を同時に更新してください。

## 検査と出力

- L0・L1：履歴に列挙された各版のパッケージ。
- L3：履歴構造と根拠。
- rebuild：再構築報告。
- change：`change-base` を指定した場合だけ、baseから検査対象headまでの変更。

各検査を独立に実行し、先行検査が失敗しても後続の結果を保存します。
終了コード1（違反）、2（設定・実行エラー）、3（未完了）はすべてジョブを失敗させ、
元の終了コードは `summary.json` に残します。JSON出力が壊れている場合も失敗します。

ただし、検査の対象がないことはジョブの失敗にしません。`rebuild.yaml` を置かない
リポジトリの rebuild や、本文のない版だけのリポジトリの L0・L1 がこれに当たります。
検査器は対象なしにも未完了と同じ終了コード3を返すため、レポートのJSONで区別します。
終了コードが3で、JSONにトップレベルの `error` がなく、`results` が空でなく
すべて `notApplicable` で、`diagnostics` が `class: warning` のものだけ（または空）の場合だけを
対象なしとします。タイムアウト、読込上限の超過、検査器の起動の失敗、`incomplete` を
含む結果、壊れたJSONは、従来どおり未完了としてジョブを失敗させます。
合格した検査が一つもない場合も、ジョブは失敗します。
`summary.json` の各項目の `outcome` に、`pass`・`notApplicable`・`fail`・`error`・
`incomplete` のいずれかを記録します。
空の結果やオブジェクトでないJSONも合格にはしません。検査前の入力設定の誤りは
`configuration`（終了コード2）、Git・ファイル・ツールの実行障害は `incomplete`（3）として
`summary.json` に理由を保存します。出力先自体に書き込めない場合は標準エラーに理由を表示します。
個別の検査器起動が失敗しても、後続の検査を試み、元の未完了状態をsummaryに残します。
各検査は120秒でタイムアウトし、未完了として記録します。標準出力・標準エラーは
ファイルへ直接保存します。JSONの読込上限は16 MiBで、超過時は検査器の終了コードも保存しつつ
runner側は未完了とします（保存ファイルのサイズ上限ではありません）。ジョブ全体の20分制限や
強制停止ではsummaryやartifactの保存を保証できません。
`law-validation` artifactには各JSON、標準エラー、実行コマンド、対象commit・
検査器commit・仕様commit・実行ファイルのSHA-256を保存します。
取得やビルド前に失敗した場合、検査レポートは生成されません。
複数回呼ぶ場合は `artifact-name` に異なる値を指定してください。

ディレクトリ検査の `target.commit` は空のままです。付随する対象SHAの記録は
正本commitへの適合認証を意味しません。L2（原典照合）・L4・台帳検査・固定参照検査は
実行しません。L4は台帳と参照先法令を別途固定・取得するジョブで行ってください。

## 変更検査

`change-base` は検査対象headの祖先である完全SHAを指定します（head自身は不可）。
PRでは必要に応じて `${{ github.event.pull_request.base.sha }}`、mainへのpushでは
`${{ github.event.before }}` を渡せます。ただし、PRのbaseが先に進んだ場合は
headへ取り込むか、適切な共通祖先を別途決めてください。新規ブランチのpushに含まれる
ゼロSHAは使用できません。未指定時は変更検査を実行しません。

旧履歴の上で正本を開始した場合は、呼び出し側で `change-base` とともに
`legacy-boundary` に正本の最初のコミットの親の完全SHAを指定できます。
境界は検査対象headの祖先である必要があります。境界だけを指定すると設定エラーになります。
境界と `change-base` の前後関係は問いません。旧履歴内のコミットをbaseにしても、
境界とその祖先は検査対象から除かれます。共有ワークフローは `fetch-depth: 0` で
履歴全体を取得します。スクリプトを直接実行する場合も、完全な履歴を用意してください。
指定した境界は `provenance.json` の `legacyBoundary` に記録します。

変更検査は各コミットを検査します。Squash後のコミットメッセージはPR時点では
検査できないため、mainへのpush後にも検査してください。検査用bundleは一時ブランチ参照を
使って作り、artifactには含めません。再構築導入前の履歴を含む範囲を指定すると、
旧形式の入力で不合格・未完了になることがあります。

法令側での導入と必須チェックへの設定は、このワークフローの追加だけでは行われません。

## 登録台帳の共通CI

`validate-registry.yml` は登録台帳（`records/` を持つリポジトリ）向けの再利用ワークフローです。
取得・ビルド・artifactの保存、終了コードと `summary.json` の扱いは `validate-law.yml` と同じです。
`validator-version` と `validator-sha256` によるリリースのバイナリの利用も同じです。
artifactの既定名は `registry-validation` です。

```yaml
name: Validate
on:
  pull_request:
  push:
    branches: [main]
  workflow_dispatch:
permissions:
  contents: read
jobs:
  registry:
    uses: law-of-japan/loj-validator/.github/workflows/validate-registry.yml@VALIDATOR_COMMIT_SHA
    with:
      validator-ref: VALIDATOR_COMMIT_SHA
      registration-space: law-of-japan
```

- registry：台帳の各Recordの検査（`--check registry`）。登録空間は `registration-space` で必ず
  指定します。`space.yaml` からは推測しません。
- change：`change-base` を指定した場合だけ、`--repository-kind registry` で各コミットの
  `LoJ-Change: metadata` を含む変更を検査します。

`legacy-boundary` は台帳では使えません（検査器が台帳への境界指定をCHG-03の違反とするため）。
`LoJ-Change` を宣言しない初期のコミットがある台帳では、`change-base` にそのコミット以降の
完全SHAを指定してください。Recordが指す法令リポジトリとの突き合わせ（参照検査）は行いません。
