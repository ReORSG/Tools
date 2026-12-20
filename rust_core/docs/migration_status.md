# 工程2-B Tools固有ロジック Rust化補完・検証報告

作成日：2026-12-16

## 2026-12-17 工程3統合状況

| 編集機能 | Rustとの接続 |
|---|---|
| Scene | SceneLogicのネイティブ橋渡し・プレビューWASM、共通素材参照・描画計画・操作処理 |
| Quest | JSON検証、精密な数値の修復、Wave編集、占有マス、Drop一括編集・TSV、敵/Item参照、生成、Preset、一覧・再採番、遷移辞書 |
| 編成 | CSV読み込み・出力、効果コード変換、配置入替、再採番、効果量の検証 |
| Character | CSV編集・参照検証、合成ID、BP別統計、名称・プレビュー素材の解決 |
| ガチャ | CSV参照、候補追加の検証、割当率と候補別確率、保存用JSON |
| 各種マスター | CSV編集、効果辞書、説明文解析・参照検証 |
| モーション | Preset生成・編集・承認・出力、関連配列の更新、時刻・移動のプレビュー計算 |
| 素材辞書・公開データ | 素材名・ハッシュの集約、公開Questの参照変換、公開データ検証・manifest生成 |
| 復旧Draft | 名前・内容の生成、検証、Quest再採番時の復旧参照更新 |

- Tools固有処理は `tools-core` ネイティブバイナリと `tools-preview.wasm` を既存GUIから利用します。WASMは編成iframe、Questの編集操作、Character ID表示、ガチャ、モーションプレビューの即時処理に使用します。
- `package_release.py` はSceneLogicとtools_coreのネイティブバイナリ・WASMを配布アーカイブに同梱します。
- ClientとToolsのSceneLogic参照はいずれも `7585ec44efba01c6aa3a7f56fa4eecda3cd29208` です。
- Rustの回帰・境界テスト20件、標準ライブラリ unittest のホスト統合テスト12件が成功しました。モーションJSONの数値は十進値を正確に比較し、成果物のバイト一致テストも維持しています。
- SceneLogicの全ターゲットテスト、Toolsブリッジとtools_coreの全ターゲットビルド・Clippy・整形チェック、ネイティブおよびWASMのリリースビルドが成功しました。Node.jsで実際のWebView側WASM呼び出しを検証し、HTMLバンドルも生成できました。
- 実GUIの全操作回帰は未実施です。この環境にはPillow、pywebview、Playwrightがありません。代替のヘッドレスChromeも環境の暗号化・アクセス制御エラーで起動検証を完了できませんでした。Sceneの不完全な編集中データ向けの詳細診断など、ホスト側に残る処理も継続して確認が必要です。

工程4では実ファイルの探索・読み書き・排他・バックアップ、画像・フォント・音声の取得や描画実行、キャッシュ等をRust側へ移行します。主要編集機能の計算・検証APIは接続済みです。工程3の全GUI受入判定には実操作の回帰検証が必要です。

以下は現行リポジトリへの統合前の工程2-B引継ぎ時点の記録です。

## 結論

前回の Tools_non_scene_rust.zip のRustクレートに、未実装として列挙されていた非Sceneの編集・検証・計算処理を追加しました。全リポジトリの最新Git状態への適用及びRustでのビルド・回帰テストは未実施です。したがって工程2-Bは**ソース実装の補完版・受入検証未完了**です。工程2-Bを完了と判定するための「単体テスト合格」「現行成果物との互換性検証」はまだ満たしていません。

## 作業基準

- 最新として前回確認したToolsの作業コピー：development_tool_suite.zip（SHA-256 a427abf9466a672c5bd2c5e5d79b02d6aada41d62d33ee98f104d7c44908307b）。
- 前回のRust移植コード Tools_non_scene_rust.zip（同梱の docs/migration_status_previous.md が旧状態）。
- Tools_Rust移行_作業工程.md §5、工程2-Bの完了条件。
- SceneLogic_共通化調査・移行仕様.md S01〜S25（特にS24のQuest固有アダプターと一般SceneLogicの責務境界）。
- Toolsの docs/output_data_structures.md、docs/numeric_parity.md、character.md、tests/。

## ソース照合と今回の追加

|機能|移行元|Rustファイル・対応|
|---|---|---|
|精密JSON|engines/quest/quest_core.py、engines/json_encoding.py|json.rs, decimal.rs：重複キー、正確な十進数、f32範囲、固定小数出力|
|Quest編集|engines/quest/quest_core.py、drop_batch.py|quests/quest/：既存の構造検証、Drop編集に加え、配置・占有、整数フィールド、報酬count診断|
|Quest乱数・生成前確認|server/quest_random.py|quests/quest_random/：従来のMT19937、条件検証、Pool revision、Preview・Create計画|
|Quest生成Preset|server/quest_random_presets.py|quest_presets.rs：登録情報検証、追加、更新、削除、競合検出|
|Quest一覧・タイトル|server/quest_index.py|quest_index.rs：一覧、タイトル、revision、次ID、再採番・タイトル更新計画|
|Quest素材・Item|server/quest_assets.py、quest_item_master.py|tool_catalog.rs：素材名からID抽出・Itemカタログ・固定Path|
|Quest遷移辞書固有部分|server/quest_routes.py|quest_routes.rs：種別の算術分類・CSV/TSV/JSON・QuestID照合。一般Scene参照はS24へ委譲|
|モーション|engines/motion/core.py|animation/motion_edit/：プロジェクト・Actor・Sequence・Marker作成、Stage編集、wait/move、参照修復、全体検証、書出し計画|
|モーションPreset|engines/motion/presets.py|animation/motion/、animation/motion_edit/：Base、複製、Preview、差分Override、保存データ、承認検証、公開データ|
|説明文からコード|tests/fixtures/master_description_parser.js・tests/fixtures/gs_source|master_data/description/：Skill、Ability、Tactics、辞書テンプレート、段階判定、警告、変更列|
|マスター|server/extra_masters.py、master_effect_dictionary.py|masters.rs, effect_dictionary.rs：コード定数、拡張辞書の読み込み・変更、選択肢・メタデータ|
|キャラクター|web/masters/character.js・server/character_master.py|character.rs：BP別平均・中央値・最大・最小、合成ID、編集中CSV、素材パス、表示名|
|ガチャ|server/gacha_tables.py|gacha.rs, tool_catalog.rs：既存比率検証、Character Master参照、読込形式・所定パス|
|編成|server/formation_csv.py|formation.rs：既存のCSV検証・正規化を引き継ぐ|
|素材辞書|server/asset_dictionary.py|resource.rs：辞書集約、ハッシュ順、現在内容との比較・更新計画|
|公開データ|server/public_data.py|public_data.rs：マスター、表示用JSON、Quest/Gacha、辞書、SHA-256、manifest、revision照合|
|復旧下書き|server/drafts.py、quest_index.py|drafts.rs：Draft名、内容検証、生成、再採番時の参照先変更計画|
|CSV・パス|server/csv_diagnostics.py、master_paths.py|csv.rs, tool_catalog.rs：CSV/TSV、BOM・CP932読み込み、目的別パス|
|公開API|server/native_bridge.py の入出力契約を参考|src/dispatch.rs と src/dispatch/ が機能別に処理。WebView の編集操作は WASM または NativeBridge 経由で呼び出す|

## 比較・検証結果

- 旧比較fixture tests/fixtures/python_baseline.json と tests/parity.rs を継承。
- 新規 scripts/generate_phase2b_fixtures.py を元Toolsに対して実行し、既存Python/JavaScriptの結果を tests/fixtures/phase2b_baseline.json に保存しました。
- 新fixture：説明文71件（Skill・Ability・Tactics・カスタム辞書）、モーション作成・Preview・commit・reorder、BP別統計、Decimal Quest、Quest生成Preview、Preset、Index、公開出力19ファイル（manifest含む）。
- tests/phase2b.rs に新fixtureとの比較、精密数値、モーション編集、Quest遷移取込及びDraftのテストを記述しました。
- Cargo.tomlのTOMLパースと全Rustモジュールファイルの存在を確認しました。ZIPのファイル一覧・CRC・展開可能性を納品前に確認します。
- 本環境には rustc、cargo がありません。cargo check --all-targets、cargo test --all-targets はコマンド未導入のため実行できませんでした。コンパイル・Clippy・Rustの数値一致、旧テストと新テストの合格は未確認です。
- Pythonのpytestも環境にありません。上記の旧処理の個別実行によるfixture生成は成功しましたが、元Toolsのpytest一式は未実施です。
- 現在のClient、Tools、SceneLogicの実際のGit作業ツリーに対してコミット・差替えを行った成果物ではありません。

## 残る検証・設計上の判断

|区分|内容|理由|
|---|---|---|
|工程2-B受入|Rustコンパイル、Cargo.lock生成、回帰テストの合格|実行環境にCargoがないため未確認|
|工程2-B互換|Python Decimalのコンテキスト丸め（特に28桁超の百分率演算）、極端な指数、生成由来floatと読込由来DecimalのJSON字面、数値型・診断順序・日本語文面|十進数の保持、比較、通常の百分率演算を移植したが全ケースの完全同値は未確認|
|工程2-B互換|Python reprのUnicode非表示文字、CP932/Shift_JIS境界、ケースフォールド、入力サイズ・String順、JS Number表現|実装言語の標準ライブラリ差。実素材と境界fixtureで確認が必要|
|工程2-B追加安全制限|JSON深さ128、十進展開4096桁相当の上限、説明文16KiB|極端な入力によるメモリ・処理時間を制限。旧版が受理する一部の巨大入力を拒否することがある|
|工程2-B互換|元GUIでの手動操作全種の純粋ロジック分離、マスターの表示補助や診断表示を含めた全操作の照合|今回のソース確認範囲では主要な非Sceneドメインを追加したが、全UI操作の回帰確認までは行っていない|
|工程2-A/3|一般Scene遷移、Scene上のボタン参照・一意性、アトラスや姿勢サンプリング、SceneLogic API接続|S01〜S25と重複して実装しない方針。Quest固有Adapterのみ追加|
|工程3|既存GUIの各エンドポイント差替え、Undo/Redoの操作グループ、UI警告・ファイル選択・入力エラー表示|本クレートは純粋な新規状態/計画を返す。GUI接続を行っていない|
|工程4|ディレクトリ走査、symlink規則、素材の読込、Audio/PNG/動画、実保存・原本バックアップ・atomic replace・排他制御・時刻/ID発行・ZIPの実生成|実機/OSが必要な処理。メタデータや保存計画のみ受け渡し|
|工程5/6|GUI、統合テスト、旧実装削除、配布|後続工程|

旧版との安定した照合を優先し、クレート名・相対配置・JSON CLI方式を維持しました。新しいIDはホストが供給する方式、公開・下書き・Preset等の更新は非破壊な保存計画方式に統一しています。利点はSceneLogicを待たずに純粋ロジックを検証でき、既存GUIを維持できることです。欠点はホストのアダプターでID・ファイル観測値・SceneLogicの検証結果を正しく供給する必要があることです。

**工程2-B完了の判定には元Toolsの対象処理との差分確認とRustテストの合格が必要です。今回のZIPだけで完了とみなさないでください。**
