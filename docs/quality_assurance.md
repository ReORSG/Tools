# 品質検証と未検証範囲

この文書は現時点のテスト方針と、利用者から報告された不具合に対応する主要な回帰条件をまとめます。個別リリースごとの成功件数や日付付き修正履歴を蓄積せず、現行の検証内容で上書き更新します。**テストの成功は旧GUIとの全機能一致を保証しません。**

## 今回の移行確認

- Scene: 保存済み遷移先のプレビューと編集元への復帰、複数選択・複製・削除、拡大・移動・範囲選択・スナップ・変形・Undoの接続を追加しました。カメラ、スナップ、変形の計算は共通Rust実装を使用します。
- Character Masterの検索・BP統計・素材プレビュー、ガチャ候補の複数選択・並び替え、Questの配置・Drop一括編集・生成プリセット・生成結果の編集、Formationの並び替えを追加しました。
- ネイティブ版の13件のテスト、Tools・tools_core・desktopのClippyとフォーマットチェックが成功しました。通常の起動・配布はネイティブ版を使用します。
- 専用UV編集画面は元画像上の範囲指定・移動・リサイズ、ピクセル・正規化UV入力、切り出しプレビュー、状態別・反復部品別の適用とキャンセルに対応します。Scene・共通保存・Undo/Redo・ツール検索・ファイル/Master一覧・モーションの操作ショートカットを追加しました。合成データでUVの境界、状態別素材、座標上限での一括移動を検証しています。
- 通知履歴、実素材での全操作比較、HCA実音源の検証は残っています。旧GUIは比較用に保持します。
## ネイティブGUIの操作画面改善

合成素材で編集キャンバスと操作プレビューを同時に描画し、プレビュー側のトグルをクリックしても編集中のSceneが変化しないことを検証しました。埋込みイベントの追加・削除後のレイヤー順、生成フォームの初期条件、報酬個数と重みの境界も検証しています。ネイティブの22件のテスト、ビルド、Clippy、フォーマットチェックが成功しました。

実素材を使った全画面・全操作の比較および実際のウィンドウ上での見た目の照合は引き続き必要です。
## ネイティブ版の統合検証

Toolsディレクトリから実行します。GPUと音声デバイスが利用可能な環境では `--include-ignored` を指定した検証も実施します。

```sh
cargo test --offline --locked --manifest-path SceneLogic/Cargo.toml --all-targets
cargo test --offline --locked --manifest-path rust_core/Cargo.toml --all-targets
cargo test --offline --locked --manifest-path platform/Cargo.toml --all-targets
cargo test --offline --locked --manifest-path desktop/Cargo.toml --all-targets -- --include-ignored
cargo clippy --offline --locked --manifest-path desktop/Cargo.toml --all-targets -- -D warnings
cargo fmt --manifest-path desktop/Cargo.toml -- --check
```

合成データによるScene描画・全エディター画面の構築、保存と再読込、バックアップ、競合拒否、復旧Draft、ネイティブGPU描画及びOS音声出力を検証します。音声試験では合成WAVでBGMループとSEの完了を確認します。公開ZIPは原本保持、全収録ファイルのサイズ・SHA-256、同名ZIPの上書き拒否、Quest遷移辞書の参照を検証します。

工程6の検証では、SceneLogicの単体・契約テスト、tools_coreの20件、platformの18件（GPU・フォントを含む）、ネイティブGUIの11件（GPU・音声を含む）、ClientのRust回帰テスト、Toolsの既存Node回帰テスト68件が成功しました。旧GUI接続のunittestは保存・復旧・公開ZIP等の統合13件、合成データによるアニメーション・描画18件、ブラウザーとWindows WebView2の音声実再生2件がすべて成功しました。ClientのNode回帰テストはNode.js 18のWeb Crypto有効化と所定のWASM配置で確認しています。ClientとToolsの共通SceneLogic参照は `7585ec4` で一致しています。

固定参照 `7585ec4` のSceneLogicでは、消費側比較の66件中2件が旧 `source.texture` 契約の差で失敗しました。共通実装と比較データを現行の3キー契約へ更新したSceneLogic `91bacc4` を参照する一時ビルドでは66件すべて成功しました。同じ参照先でネイティブGUIの11件とClippyも成功しています。Client・Toolsが固定する参照先の更新は未反映です。

Windowsではネイティブ配布ZIPを展開し、同梱実行ファイルによる合成データの公開ZIP出力とアプリのウィンドウ起動を確認しました。HCA実音源による再生、全操作の旧GUIとの一致、未移行の旧GUI操作の検証は残っています。

## 共通の検証方針

- APIの形や特定のCSS文字列の存在だけでなく、**編集→保存→再読込、ブラウザ操作、描画画素、競合・書き込み失敗後のデータ保護**を確認します。
- 静的構文検査・配布ファイルの存在確認は補助検査であり、実機動作試験とは区別します。
- 原本にない仕様の推測や、現行仕様に反する古い期待値はテストへ固定しません。
- 性能改善の評価は同じ入力・環境・計測条件で実施します。合成素材の短時間測定は実ゲーム素材の性能保証に使用しません。

- 新規保存・生成JSONはコンパクトなUTF-8（BOM・末尾改行なし）を実ファイルで照合します。文字列内の空白・改行・エスケープ、QuestのDecimal精度、保存・再読込、バックアップの原本保持と公開目録のRaw SHA-256整合性を既存の保存・公開テストで確認します。

## 主要な回帰対象

| 領域 | 確認事項 | 関連テスト |
|---|---|---|
| 共通UI | 現在のツールの再選択で未保存内容を維持、ダイアログのキー操作・二重実行抑止・次のダイアログへの移行・失敗後の入力保持、ホーム検索、Ctrl+Kで公開操作の検索、F1、未保存表示、通知履歴50件の上限とHTMLエスケープ | `test_common_ui.py` |
| 横断UX | 狭い画面のナビゲーション、長いダイアログ、通知保持、未保存確認、非同期読込の順序・画面切替、ガチャ全候補への到達、ファイル追加表示、自動保存失敗後の再試行、ファイル検索件数・解除・キーボード・フォーカス保持、敵701件・アイテム501件のページ送り、初期モーション読込失敗からの再試行、ツール検索経由の未保存確認、保存成功後の一覧更新失敗の区別 | `test_cross_editor_ux.py` |
| ファイル一覧のレイアウト | ファイル数2件と300〜601件で行高・補足情報の表示を比較、狭幅での行高維持、最終行への到達、一覧スクロール時の検索欄・編集欄位置保持、再描画と検索時のスクロール制御、各ツールの一覧幅維持 | `test_cross_editor_ux.py`、`test_fixed_explorer_layout.py` |
| 共通選択一覧・編成のレイアウト | 通常幅・狭幅で敵・アイテム・敵ステータス各200件の行高と末尾到達、検索・閉じるボタンの位置保持、素材フォルダー150件、Sprite150件の行高とペイン利用、編成101件の縦スクロール・狭幅のカード幅と横スクロール、編成iframe内のCtrl+K・F1・Ctrl+S、ガチャ120件ページ内の行高 | `test_cross_editor_ux.py`、`test_fixed_explorer_layout.py`、`test_editor_parity.py`、`test_formation_position_edit.py`、`test_native_browser.py` |
| Scene基準解像度 | 編集・プレビュー双方の1280×720、解像度変換UI廃止 | `test_scene_studio.py` |
| Scene配置要素の編集 | F2・ダブルクリック・名前変更、同名拒否、参照更新、Undo/Redo、チェックボックス・Shift範囲選択、検索外の選択件数、全要素／検索結果の全選択、行DOM保持、右クリックでの複数選択維持、一括削除・キャンセル、イベント子と参照の整理、文字列Ctrl+C優先、クリップボード転送、保存・再読み込み | `test_scene_studio.py` |
| Scene通常ボタンの遷移登録・編集 | 保存済み候補、手入力、通常／条件付き／解除、行追加・削除・順序変更、形式・重複・件数制約、キャンセル、Undo/Redo、外観・イベント保持、共通動作／背景設定、保存・再読込、トグルの対象外 | `test_scene_transitions.py` |
| Scene通常ボタンの可変長・押下縮小 | 片側反転（左右）・旧横並び両端収録（異なる幅／中央余白）・同一アトラス上下の独立UV・独立右端のplist・反復の端数・RGBA画素一致、UV共通画像・状態切替、値域・寸法・パス・入れ子の拒否と原本保持、保存再読込、旧形式、Chromiumによる作成・均等分割・収録方式コピー／再編集・縮小時のHit Test・取消、別UVと旧幅設定の排他的表示、状態・部品ボタン、縮小時の押下中設定不要・自動同期、完成プレビュー自動更新、狭幅レイアウト | `test_scene_buttons.py` |
| トグルの既存アセット追加表示 | 排他・独立の初期状態と切替、複数登録元のOR、hide優先、入れ子・スクロール・連鎖・循環、参照追従、重複や不正対象の拒否、Questボタン識別、Native保存・再読込、UI登録・取消・Undo/Redo・Canvas表示の回帰 | `scene_show_existing.test.cjs`、`test_scene_show_existing.py`、`test_scene_show_existing_ui.py` |
| 既存トグルの排他設定 | 複数選択・右クリック・詳細欄からの設定、単独グループ拒否、初期ONの一意性、既存グループへの加入・離脱、孤立グループ解除、他の設定保持、プレビュー状態補正、Undo/Redo、保存 | `test_scene_toggle_grouping.py`、`scene_toggle_grouping.test.cjs` |
| Scene種別変換 | 旧版の画像→ボタン、ボタン↔トグル、両状態から画像への変換および画像→トグルの直接変換、PNG/UV・plistの状態別編集、右クリックと詳細欄、同名衝突、キャンセルとUndo/Redo、座標・SE・参照・レイヤー保持、イベント削除時の絶対layer補正、排他グループ修復、保存・再読込、生成PNG非作成 | `test_legacy_interaction_parity.py` |
| Scene付属テキスト | 文字列・ローカルオフセット・元フォント・サイズ・RGBAの構造検証、実フォントの描画、フォルダー列挙、保存・再読込と欠落フォント拒否、従来Sceneの互換性、位置・回転・倍率・反転・押下縮小・スライス寸法・種別変換・表示状態・スクロール範囲、ブラウザでの入力・適用・描画・移動・Undo/Redo・保存 | `test_scene_attached_text.py`、`scene_attached_text.test.cjs`、`test_scene_attached_text_ui.py` |
| シーンの保存 | 非同期保存中の再編集が未保存として残る、Undo/Redoの差分判定、名称変更で元ファイルを保全 | `test_asset_cache_and_storage.py`、`test_scene_audio_and_naming.py` |
| シーン音声 | BGM/SEの既存登録差し替え、名称・関連参照・先読みフラグ保持、1500件超・深い階層の検索、候補選択と反映の分離、WAVの実再生・停止、旧24MiB上限・共通32MiB上限を超える音源の試聴、HCAデコード後WAVの旧上限撤廃、登録追加・削除、直接SE選択、BGMループ・音量、同一Hash継続・準備失敗時の旧BGM保持、SE同時5音上限、JSON保存と元音源の保持 | `test_scene_audio_and_naming.py`、`test_editor_ux_regressions.py` |
| 画像・アニメーション | 参照PNG/plist変更でキャッシュが更新される、シート前後でRGBA画素が一致する | `test_asset_cache_and_storage.py`、`test_scene_materials_and_image_quality.py` |
| スクロール・トグル | 編集キャンバスのスクロール枠移動チェックボックス（初期OFF、OFF時のドラッグ無効化、操作中のOFFで取消、JSON非変更）とラベルのドラッグ移動（グリッド吸着、拡大時の座標変換、取消、Undo/Redo、所属座標保持）、プレビュー内容はマウスホイールのみ、スクロールグループ矩形でクリップ、状態切替後の表示復元、通常配置・OFF状態・入れ子の追加表示アセットのスクロール所属を読込・検証・保存で解決し、欠落・重複参照を拒否 | `test_scene_scroll_clip_wheel.py`、`test_scene_toggle_visibility_regression.py` |
| 素材列挙 | 多数のディレクトリや、画像がないディレクトリにも到達できる、パス逸脱を拒否。素材・UV編集の親／子フォルダー移動・フォルダー内全ファイルの列挙・検索・空フォルダーでも選択素材とUVを保持、Scene一覧への影響なし | `test_scene_materials_and_image_quality.py`、`test_data_integrity_contracts.py`、`test_scene_uv_contract.py`、`test_scene_buttons.py` |
| マスター一覧・読み込み診断 | 5種で50件単位、最終ページと満ページの行高維持、検索・表示範囲、一覧・詳細の独立スクロール、上下端での伝播防止、選択・追加・検索・ページ送り時の外側位置保持、診断の単一ボタンとEsc、原本保持 | `test_master_list_ui.py` |
| Offline Item | 固定パス、他Item CSVとの分離、3列、ID 1始まり・0無効・重複拒否、原本保持、保存競合・バックアップ、追加・編集・削除・再読込、Ctrl+S | `test_extra_master_editors.py`、`test_csv_export_padding.py` |
| Characterプレビュー | collection JSONのcharaNoによる素材解決、CharacterID直接参照・左向き素材への代替禁止、対応情報の欠落・不正時の診断、実際の静止画表示 | `test_character_master_editor.py`、`test_csv_diagnostics_and_preview.py` |
| CSVマスター | 1始まり段階・0未指定、保存と再読込、原本GASとの差分、外部更新との競合 | `test_master_level_1based.py`、`test_master_gs_description_port.py`、`test_extra_master_editors.py` |
| クエスト生成プリセット | 専用管理画面の新規作成・直接編集・複製・名称変更・削除・再読込・Ctrl+S、未保存の破棄確認・保存失敗時の入力保持、素材ID検索・Drop検索、通常幅の独立スクロール・狭幅の固定操作ボタン、管理画面への往復での入力保持、再起動後の読込、全条件／敵ID／Dropの独立適用、生成件数・シード・出力方式の保持、プレビューの無効化、重複名・不正条件・競合・破損ファイル拒否、バックアップ、生成時の素材照合 | `test_quest_random_generation.py` |
| クエスト・編成 | 保存形式・ステータス範囲・ドロップ条件、Undo/Redo、配置の編集 | `test_quest_random_drops.py`、`test_formation_position_edit.py` |
| ガチャ | コードと固定排出確率、キャラクターIDの照合、競合検出 | `test_gacha_tables.py` |
| 出力リポジトリ | `out/` をルートとする保存・一覧・再読込、旧出力階層を生成しないこと、旧編成CSVの明示読込、Git管理領域の直接アクセス拒否 | `test_native_operations.py`、`test_output_repository_paths.py`、`test_extra_master_editors.py`、`test_legacy_parity_recovery.py` |

## テストの分類と実行方法

工程6の実行にはRustのテスト、Node.js標準のテスト、Python標準のunittestを使用します。WebView版の既存pytest形式のテストは比較条件の参照として残っており、移行完了判定には未検証として扱います。

```sh
python -B -m unittest discover -s tests -p test_tools_core_integration.py -v
python -B -m unittest discover -s tests -p test_scene_animation_startup.py -v
node --test tests/scene_attached_text.test.cjs tests/scene_show_existing.test.cjs tests/scene_toggle_grouping.test.cjs tests/webview_runtime.test.cjs
node --check web/app.js
node --check web/scene/runtime/wasm.js
node --check web/scene/canvas/placement.js
node --check web/scene/canvas/window.js
node --check web/scene/forms/transition.js
node --check web/scene/audio/playback.js
node --check web/scene/audio/dialog.js
node --check web/scene/editor.js
python -B package_release.py --native
```

描画比較にはPillow、ブラウザーを使う検証にはPlaywrightとChromiumが必要です。Chromiumは `TEST_CHROMIUM_PATH` で明示した実行ファイル、PATH上のChromium、Playwright管理のChromiumの順に探索します。テスト実行時は合成データを使用し、実素材を用いる検証は個別に確認します。

## テスト追加・整理の基準

- 同じ仕様・入力・観測結果を検証するテストは、恒久的な機能別ファイルに統合します。日付・バージョン付きのコピーを作成しません。配布検査で同一内容のテストファイルを検出します。
- 同一機能でも単体・API・ブラウザの各レイヤーで異なる障害を検出するもの、異なる境界値や形式を扱うものは維持します。
- 既存ファイルを再編集する際は、重複追加ではなく既存テストの拡張を優先します。共通の合成素材・起動処理は補助モジュールに集約します。
- 原本保護は実ファイルの前後比較とバックアップで確認し、パス逸脱等は拒否理由に対応する例外型と内容を検査します。テスト内で作ったデータ同士の比較だけで本番実装の正しさを判定しません。
- 削除・統合時には変更前後の収集結果、仕様に対応するケース、実行結果を比較します。件数削減や成功率そのものを品質目標にしません。
- 配布ZIPの上書き展開では削除済みテストが残るため、旧版からの移行時は `tests/` をフォルダー単位で置き換えます。`assets/` と `out/` は利用者データのため保持します。

## エディタ横断の追加回帰項目

- ガチャ: CSVからの複数選択、名前検索、登録済み候補の追加防止、選択順の維持、既存JSONの出力互換性（`test_gacha_tables.py`）。
- 素材ビューアー: 描画が再生に追いつかない場合でも保存対象を表示済みフレームと一致させ、手動シーク時に再生を停止する（`test_user_requested_fixes.py`）。
- 編成: 現行CSV読込のキャンセルで競合判定のハッシュを更新しない。確定時のみ更新し、旧配置からの取り込みでも現行CSVの基準を維持する（`test_formation_contract.py`）。
- モーション: 未反映状態の表示保持、速度0の拒否、スライダーの矢印1/10フレーム移動、手動操作と自動再生の競合防止（`test_extended_migration.py`）。
- マスター: 5種・通常幅と狭幅の一覧でページ境界をまたぐキーボード操作、独立スクロール（`test_master_list_ui.py`）。
- シーン: 30件の診断結果を省略せずに表示し、通知専用の閉じる操作を維持する（`test_cross_editor_ux.py`）。
- シーンの矢印キー操作: 75回の連続キー入力での座標・DOM・フォーカス維持とUndo/Redo、複数選択、数値入力欄の上下調整、等角吸着、非表示要素の保護、空白での選択解除、プレビュー・ダイアログ・検索・セレクト操作中の誤移動防止、長押し中の選択変更後の繰返し入力の無効化（`test_scene_studio.py`）。
- アセット辞書: 状態確認だけではファイルを生成せず、対象を確認した後の保存結果を表示する（`test_native_browser.py`）。

## 検証範囲外・既知の制約

- Windows WebView2上での描画、音声デバイス出力、CPU/GPU転送性能やピークメモリの計測
- 実ゲーム素材全形式とのピクセル一致および旧版GUIの全操作の同等性
- 素材ビューアーの全体検索の既存件数制限（フォルダー移動は専用APIで列挙）
- ミューテーションスコア、すべての分岐と例外の網羅保証

旧ツールとの差分は [`migration_audit.md`](migration_audit.md) に記載します。

## 最新ゲーム入力契約の検証

- Tactics TP/Limit、Characterの非ゼロTactics参照、Skillの必須段階、Abilityの確率段階・戦闘不能時反撃、Offline Itemのu32・正規ID・固定名称、Formationの全5種UP/DOWNおよび1～5マス、QuestのWave連番・Drop ID・採用枠警告を確認します。
- `test_data_integrity_contracts.py` でQuest統合フィールドの未分類拒否・保存競合、旧独立JSONを公開しないこと、原本を変更しない公開用CSV・ZIPの生成、全種の表示文字列（空欄・引用符・改行・数式対策Prefixを含む）の保持、Formationの公開時文字数検証、ID参照、上書き拒否を検証します。公開用ZIPはゲームRuntime Readyの保証ではなく、最終配布集合の目録・実データ・実機の照合は別工程です。

- 最新Quest入力契約: 同一非ゼロSkill禁止、DAMAGE_X2の攻撃限定・重複禁止、非負有限f32、報酬の安全整数境界と静的上界、必須clear_rewardsと明細の完全性・ボスの正重み、Skill候補の実Master照合を既存テストで検証します。
- JSON原文の安全整数検証: JavaScript Numberへ変換前にDrop countの原文を検証します。不正な数値は読込時に編集用文字列として保持し、修正前の保存を拒否します。原本は読込時に変更しません。

- 最新版の公開境界（`specifications (1)(1).zip` OF-AUDIT-23/26）のツール側を `test_data_integrity_contracts.py` と `test_quest_status.py` で検証します。全敵定義の正規文字列変換、未使用定義の不正値・未知ID・予約値・変換後重複の拒否、0/0・UF単独、原本保持、初回報酬の重複明細・順序・欠落・型・合算上界・旧独立報酬JSONの除外、変換後の目録サイズ・SHA-256、10辞書のRaw SHA-256、収録辞書のkind・サイズ・Raw SHA-256の目録照合、公開画面の入力切替、敵ステータス編集時の未変更文字列保持を対象にします。

### 現行の出力整合性

Skill計算用補助JSONの有無に依存せず、旧ファイルは公開収録せず原本を保持する。任意のCharacter/Skill表示補助JSONは整数型・値域を検証しnullを拒否する。旧GUI・旧解像度移行の配布除外を検証する。

- Character合成IDの構成要素・BP一致・合成ID全体の重複・基礎IDの名称参照と、画面での明示合成（`test_character_master_editor.py`、`test_gacha_tables.py`）。
- Ability被攻撃時3効果のCondition/Levelの許容範囲（`test_extra_master_editors.py`）。
- Formationの公開時非連番IDおよび数式対策Prefix付与後のUTF-16上限（`test_formation_contract.py`、`test_data_integrity_contracts.py`）。
- Client用辞書の元名許容文字、大小文字表記衝突、予約Path拒否、辞書収録時のManifest種別/サイズ/Hash（`test_asset_dictionary.py`、`test_data_integrity_contracts.py`）。
- Scene名、音源登録型/Path/拡張子、イベント追加アセットのSE参照（`test_scene_studio.py`）、同一内容BGM継続・切替失敗保護・SE上限（`test_scene_audio_and_naming.py`、`test_editor_ux_regressions.py`）。

これらは `specifications(5)_revised_v8(1).zip` の入力・配布契約を基準とします。最終Releaseの全ファイル照合、実素材の登録・Decode・Client Runtime・Windows WebView2の検証とは区別します。

- 現行Sceneの検証はSceneLogicおよびネイティブエディターのRust試験で確認する。旧形式・旧生成PNG参照を拒否する。

- Sceneのplist直接配置（`test_scene_studio.py`、`test_scene_materials_and_image_quality.py`）：新規・UV・等角画像、ボタン/トグルの状態、排他トグル、追加表示イベントでplistとSpriteを選択して保存する。素材形式・キー検索、既存素材編集、背景/9スライスの通常画像限定、1,500件超・深階層のplist検索、生成PNGの非作成を検証する。

### Quest分類・表示値の統合

`test_quest_status.py` と `test_data_integrity_contracts.py` で、必須10項目、固定4項目・auto候補3項目、整数型・nullの拒否・未解決値0、i32境界、同一EnemyIDの候補別bosstype、宝箱制約、公開目録を確認する。ランダム生成とプリセットは明示分類を保持し、既存乱数呼出順を変更しない。元ゲームデータの実値・uniqueid対応は提供された原本に基づく別工程。

- 利用者の最新指示に基づき復元した速度の33段階（SS9=0〜F-=32）、CharacterとQuestの選択表示、BP別統計、ランダム生成・数値の無変換往復、全10種辞書の元名・大小文字衝突・半角ピリオド保持を既存テストで検証する。

- 9スライス再構成（`test_scene_studio.py`、`test_scene_uv_contract.py`）：基本サイズと倍率の変更後も四隅のRGBA・枠の厚さ・repeatの原寸パターンを保持する。非対称な枠、stretch、倍率適用後の中央領域の検証、Canvasの実画素、分割線ドラッグと寸法入力、保存往復を確認する。 通常画像からの変換（`test_legacy_interaction_parity.py`）では右クリック・詳細設定、UV切り出し後の初期寸法、分割幅の検証、取消・Undo/Redo、参照更新、等角設定解除、同名衝突・plist・小さすぎるUVの拒否、保存と元画像の保持を確認する。

### Quest遷移辞書

`test_quest_routes.py` では採番範囲・欠番・0話候補・6桁sid、JSONの重複/型/値域、CSV/TSV、Sceneの同名・ネストボタン、完全一致参照、Quest構造、確認必須、原本競合・バックアップ、一括再採番禁止、10,001件のScene候補・Questファイル・辞書対応、Chromiumでの編集・一括取込・50件ページ・保存・ID指定新規を検証します。`test_data_integrity_contracts.py` は公開ZIPの辞書kind・パス・Raw Hash・既存10辞書の独立性・未解決参照の拒否を検証します。合成Fixtureであり、実SceneのRuntimeキー、実在話、同一Active Buildでの到達性、Windows WebView2は別途検証が必要です。
