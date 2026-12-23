# loj/v1alpha4 — 版パッケージ

本ディレクトリは、版パッケージ（`law.yaml`と、そこに列挙したMarkdown）の要件を定める。本ディレクトリの要件、[Manifest Schema](../../schemas/v1alpha4/manifest.schema.json)、[AST Schema](../../schemas/v1alpha4/ast.schema.json)、[見出しの文法](../../grammar/v1alpha4/headings.ebnf)、[マーカーの文法](../../grammar/v1alpha4/directives.ebnf)、[参照の文法](../../grammar/v1alpha4/references.ebnf)を規範とする。種類にまたがる要件（文字、適合レベル、適合データ）は[共通の要件](../common/v1alpha3/01-overview.md)による。規範の範囲と要求レベルは[規範仕様の入口](../README.md)による。

本ディレクトリが引用するほかの種類（履歴マニフェスト、字体注記、登録台帳等）の要件IDは、組を示して引用する場合を除き、[対応表](../README.md#組み合わせて使える版)の該当する組のその種類の列の版を指す。例えば履歴マニフェストの要件は、組11では`loj-history/v1alpha1`、組13では`loj-history/v1alpha2`の要件である。登録台帳は組の列ではないので、登録台帳の要件IDは、入力の登録台帳の版（[登録台帳の版](../README.md#登録台帳の版)）の要件を指す。リンクは、そのうちの一つの版を指す。

## BASIC-01 入力とschemaVersion

- 入力は、一つの法令の一つの版の`law.yaml`と、そこに列挙したMarkdownのファイルでなければならない（MUST）。
- `law.yaml`の`schemaVersion`の値は`loj/v1alpha4`とする。値の厳密な一致は[CORE-02](../common/v1alpha3/01-overview.md)、ほかの値（知らない版を含む）の処理不能は[VAL-04](../common/v1alpha3/03-validation.md)による。本要件は、その違反と処理不能の理由を報告する規則である。
- 本版は`loj/v1alpha3`の後継であり、互換を保証しない。v1alpha3で合格するパッケージが本版で合格すること、同じ意味ASTになることを保証しない。
- 法令本文はCommonMark 0.31.2を基礎とし、本ディレクトリの制約を加える。GFM全体への適合を求めない。
- 版パッケージの正式な適合レベルはL0・L1・L2である（[VAL-01](../common/v1alpha3/03-validation.md)）。L2の規則は[REF-02〜REF-07](08-references.md)で定める。

## BASIC-02 入力のバイト

- すべての入力（`law.yaml`とMarkdown）のバイトは、[CORE-03](../common/v1alpha3/01-overview.md)の規則（BOMのない厳密なUTF-8、NULを含まないこと、単独のCRを使わないこと）による。その違反は、`law.yaml`の違反も含めて、本要件の違反として報告する。ただし、バイトの違反のある`law.yaml`の版を`schemaVersion`の行から読めないときは、処理不能とし、本要件の違反として報告しない（[VAL-04](../common/v1alpha3/03-validation.md#val-04-結果の値)）。
- 空のファイルを使ってはならない（MUST NOT）。最終行の改行を推奨する（SHOULD）。空の`law.yaml`には`schemaVersion`の行がなく、版を読めないので、処理不能とし、本要件の違反として報告しない（[VAL-04](../common/v1alpha3/03-validation.md#val-04-結果の値)）。
- 本文の文字は、コードポイント列のまま保持する。Unicode正規化、旧字体の変換、空白の除去を施さないことを含め、文字の保持は[CHAR-01〜05](../common/v1alpha3/02-characters.md)による。
- 意味ASTと診断の位置は、元のファイルのUTF-8のバイト数で数える（[SRC-01](06-semantic-model.md#src-01-ソースの位置)）。元の入力の保持は、ファイルを損失なく書き出す機能を提供する実装への要件である（[SRC-02](06-semantic-model.md#src-02-元の入力の保持)）。
- L0・L1の規則は、正規化されていない文字列、旧字体、CJK互換漢字、異体字セレクタの存在そのものを違反としてはならない（MUST NOT）。CJK互換漢字と異体字セレクタ付きの字に字体注記を求める規則は、字体注記の要件（L3根拠）に属する。

## BASIC-03 対象とする構造と収録しないもの

- 本版が型付けする構造は次のとおりである。
  - 編・章・節・款・目・条・項・号・細分（1〜10）、本則、keyを持つ附則、不透明な附属資料と表の構造を記録した附属資料（[TABLE-01](09-structures.md)）
  - 条を持たない本則（項の形式の本則。[PARA-03](09-structures.md)）
  - 改正規定（改正の指示と改正内容。[AMEND-01〜03](09-structures.md)）
  - 無番号の項（[PARA-01](09-structures.md)）
  - 項の見出し（[PARA-02](09-structures.md)）
  - 項・号・細分の本文の中の表（[TABLE-01〜03](09-structures.md)）
  - 番号のない列挙の行（列記。[LIST-01〜02](09-structures.md)）
  - 前文と制定文（[PRE-01〜02](09-structures.md)）
  - 不透明な目次（[TOC-01](09-structures.md)）
- 本版で未対応の構造は、各構造の要件で本版では未対応とした構造と、次の構造である。各構造の要件で未対応とした構造は、その要件を正とし、本要件に写さない（例: [HEAD-03](04-headings.md#head-03-附則と附属資料のscope)、[HEAD-04](04-headings.md#head-04-削除条)、[HEAD-05](04-headings.md#head-05-底本の誤りのある見出し)、[DISP-01](05-directives.md#disp-01-表示番号)、[LIST-02](09-structures.md#list-02-列記の範囲)、[TABLE-03](09-structures.md#table-03-セル)、[TABLE-04](09-structures.md#table-04-表の矩形)、[AMEND-02](09-structures.md#amend-02-改正内容の中身)、[AMEND-03](09-structures.md#amend-03-改正規定の範囲)）。
  - ルビの意味型
  - 図
  - 表のセルの中の項・号・表、入れ子の表
  - 構造を記録する表の斜線で分けた欄
- 次は版パッケージに収録しない。
  - 公布文、天皇の御名御璽、主任の国務大臣の署名・連署。これらは公布の記録であり、版の本文ではない。本文を起こした原典資料の箇所（履歴マニフェストの`text.sources`）で、位置を示してよい（MAY）。
  - 改正法の附則。改正法のRecordに属する。被改正法令の版パッケージに写してはならない（MUST NOT）。被改正法令の版パッケージは、その法令自身の本文（本則と、その法令の附則。改正で加えられた部分を含む）だけを収録する。
- 不透明な附属資料では、内部構造を記録の対象外とする。構造を記録した附属資料では、すべての表を対象とする。
- 未表現の法的構造を、単なる本文に隠して完全な適合を主張してはならない（MUST NOT）。法令の表を箇条書きで書くこと（[TABLE-01](09-structures.md)）と、表の空の欄をコメントや原典にない字で埋めること（[TABLE-03](09-structures.md)）は、その例である。
- 未対応の構造を含む入力は、`unsupportedFeatures`に記録しなければならない（MUST）。記録した入力は、L0を満たし得るが、L1は不合格とする。L1は、記録した入力にBASIC-03の診断を報告する。
- 記録した入力でも、[REF-09](08-references.md)の構文違反は通常の診断に含める。検査器は、この構文違反と申告自体を除くL1の規則の診断を、L1の結果とは別の参考の集計として報告してよい（MAY）。記録はほかの規則の違反を免除しないが、記録した入力のBASIC-03とREF-09を除くL1の規則の診断は、この参考の集計としてだけ扱う。参考の集計は、申告した構造のほかに違反が見つかったかの手がかりにすぎず、L1の結果を変えない。参考の集計を適合の主張に使ってはならない（MUST NOT）。申告した構造そのものが、ほかの規則の違反として集計に現れることもある。
- `unsupportedFeatures`の値は、未対応の構造の箇所や種類と結び付けない（値の内容は検査しない）。
- BASIC-03のL1の検査は、`unsupportedFeatures`の記録の有無だけを判定する。記録のない入力に未対応の構造があるかの検出は、この検査に含めない。機械で認識できる未対応の構造は、記録がなければ、その構造を扱う規則（[DISP-01](05-directives.md)、[PARA-01](09-structures.md)、[LIST-02](09-structures.md)等。どの規則の違反として現れるかは各要件による）の違反としてL1を不合格にする。それ以外の未記録の構造の検出は、原典照合（L3）に属する。L1は原典への忠実性を保証しない。

## BASIC-04 拡張の禁止

- 予約したマーカーと構造の見出しのうち本版で定めないものを、黙って無視してはならない（MUST NOT）。
- 未知のManifestのフィールドは、ファイルのschemaが閉じていること（[CORE-02](../common/v1alpha3/01-overview.md#core-02-ファイルの種類とschemaversion)）により拒否し、[MAN-01](02-manifest.md#man-01-lawyamlの形)の規則で報告する。
- 拡張のマーカーや意味の変更を、本版への適合として受け入れてはならない（MUST NOT）。将来の版は、別のschemaVersionで選ぶ。
- 本版に汎用の拡張フィールドは設けない。意味を持たない出典は、Manifestの`sourceUris`に書く。
