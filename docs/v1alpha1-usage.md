# loj-spec v1alpha1（Manifest形式）の使い方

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
legacy形式は[legacy形式の使い方](legacy-usage.md)を参照してください。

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

設計と制限は[v1alpha1の実装](v1alpha1-implementation.md)を参照してください。
固定テストの成功は、未知の全入力への完全適合や法的正確性の証明ではありません。
