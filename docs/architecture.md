# 実装構成

## RustネイティブGUI（工程5）

Toolsディレクトリから次のコマンドで起動できます。

```powershell
cargo run --locked --manifest-path desktop/Cargo.toml
```

起動時にアプリケーションの配置先を特定し、固定の `assets/` と `out/` を使用します。必要なディレクトリは自動作成します。ソースから起動した場合はToolsのルートを使用します。Scene素材は実ディレクトリを移動して選択でき、plistのSprite名・ExportJsonのMotion名も素材から取得します。

`launch.bat` と `launch.sh` はネイティブ版を起動します。旧GUIは比較検証用に `launch.py` から起動できます。
ネイティブGUIは旧GUIの操作構成に合わせ、ツールナビゲーション、検索付きファイル一覧、常時表示の保存・検証・Undo/Redo、独立した作業ペインを使用します。ソース編集は専用画面から開きます。

- Sceneは編集キャンバスと表示順のレイヤー一覧、独立した操作プレビュー、詳細設定を同時表示します。テキスト・素材・UV・シーン遷移・イベントには専用編集画面を設けています。
- Masterは検索可能な行一覧と詳細フォームを分割し、属性・速度・効果・レベルを選択できます。Characterの素材は選択時に解決します。
- Questは配置・共通ステータス・アイテム報酬・Drop一括編集の入力画面を使用します。ランダム生成の条件はフォームから設定できます。
- 編成はグリッドのクリックで配置を追加し、ドラッグで移動します。ガチャは候補数・固定確率・候補ごとの確率を表示します。モーションは共通Tickタイムラインから選択・再生・編集します。

- `desktop/src/scene_view/`：素材の登録、レイヤー選択、位置・倍率・回転・UV・スライス編集、スクロールグループ、トグル設定、入力プレビュー。
  - commands は選択・複製・貼り付けとショートカット、canvas は座標変換とドラッグ操作を扱います。
  - properties は素材と各種プロパティの編集、rendering は描画資源と再生時刻、preview は入力判定・遷移・重ね合わせと音声を扱います。
- `desktop/src/scene_view/preview/audio.rs`：Rustの音声取得・デコードとrodioによるOS音声出力。BGMのループ、SEの同時再生、音量調整、停止に対応します。HCAの変換には利用者の許可と外部デコーダーが必要です。
- `desktop/src/scenes/scene.rs` と `desktop/src/asset_views/animation_view.rs`：画像・plist・フォント・アニメーションを解決し、SceneLogic のフレーム計画を描画します。特殊なBlendは `platform/src/render/gpu.rs` のGPU描画を使用します。
- `desktop/src/documents/formats/master.rs`、`desktop/src/editors/master_view.rs`、`desktop/src/editors/effects_view.rs`：各Master CSVと効果辞書の編集・参照検証。
- `desktop/src/quests/`、`desktop/src/editors/formation_view.rs`、`desktop/src/editors/gacha.rs`、`desktop/src/motion/`：Questの編集・再採番・一括生成、編成、ガチャ、Quest遷移辞書、モーション編集。
- `desktop/src/asset_views/atlas_view.rs`、`desktop/src/publishing/dictionary_view.rs`：plistスプライト閲覧・PNG出力、辞書生成。
- `desktop/src/distribution/publication.rs`、`desktop/src/publishing/publication_view.rs`：共通Rustロジックによる公開データの検証・圧縮・Hash照合、新規ZIPの確定保存。旧GUIの公開出力も同じ実行ファイルを呼び出します。
- `desktop/src/documents/`：保存、競合検出、Undo/Redo、Scene・Quest・Motionの復旧用下書き管理。

ネイティブ版の画面・保存・GPU描画・BGM/SEのOS音声出力は合成データで検証しています。実素材を含む全既存画面の操作・描画の比較と、HCA実音源の再生確認は未実施です。

ネイティブ版の配布ZIPは `python -B package_release.py --native` で作成できます。ビルド環境のCargoとPython標準ライブラリを使用し、配布先にはRust実行ファイルと関連文書を収録します。展開後は `tools-desktop.exe`（Windows）または `tools-desktop` を起動すると同じディレクトリの素材と編集データを使用します。PythonやWebViewのセットアップは不要です。公開データは上部の「公開データ出力」から必要な範囲を選択し、`exports/` 配下の新規ZIPへ出力できます（初期ファイル名は `game_data.zip`）。コマンドラインからは `tools-desktop --export-public <作業フォルダー> <新規ZIP> [--include-quests] [--include-gacha] [--include-dictionaries]` で同じ処理を実行します。

## Rust の機能境界

- `desktop/src/widgets/` は JSON ツリーや一覧などの共通部品を提供します。素材ビューアー、Scene、Motion が利用する再生画面は `desktop/src/asset_views/motion_preview.rs` にあります。
- `desktop/src/shell/` は画面選択と共通操作を担当し、各編集画面から `rust_core/src/` のドメイン処理を呼びます。データの読書きは `platform/src/storage/`、画像処理と GPU 描画は `platform/src/render/` が担当します。
- `rust_core/src/quests/quest/` は編集、配置検証、報酬、参照、保存形式を扱い、`quest_random/` は生成条件、抽選、個別生成、一括生成の計画を分担します。
- `rust_core/src/animation/motion/` は時間と座標の計算を行い、`motion_edit/` は入力変更、検証、書出しを担当します。各マスターの説明文は `rust_core/src/master_data/description/` で解釈し、固定パターンと編集可能なルールの準備を分けています。
- `web/runtime/wasm.js` は Atlas の矩形をシートごとに初回だけ転送します。シートが切り替わると WASM の配列を再利用し、クリック時には表示範囲と座標を渡して元の配列の添字を受け取ります。選択後の表示と DOM イベントは WebView が担当します。
- `rust/cli/` は Scene コマンドと読込上限を管理します。`rust/authoring/` は編集、`rust/documents/` は文書検証、`rust/resources/` はアトラス、`rust/motion/` はアニメーションを担当します。`rust/presentation/` はネイティブと WASM の双方から使います。
- `rust/preview/` は Scene 専用の WASM 接続です。authoring はレイヤーや UV 編集、canvas は座標とスクロール、interaction は入力と遷移、playback は時刻と音声、render はテキストとスライス画像を扱います。入力バッファーは input_buffer.rs に集約しています。`rust_core/src/bin/tools-preview.rs` は他の編集操作を `rust_core/src/dispatch/` の機能別ハンドラーに渡します。

## WebView版の実装構成

- `web/runtime/start.js` が両方の WASM を読み込んでから画面を初期化します。`web/runtime/wasm.js` は操作ごとの JSON 交換と、検索結果を行ごとに1バイトで受け取る処理を担当します。メモリーの参照は次の呼出し前に読み切ります。
- `web/workspace/` は文書と一覧、`web/quest/` はステータス・報酬・生成・配置・遷移辞書、`web/formation/` は iframe と親画面の接続を担当します。
- `server/operations/` は許可済みの操作を機能単位で処理します。Scene の保存は `engines/json_encoding.py`、数値変換は `server/scene_uv_coordinates.py` を介して描画処理と分離しています。
- `server/scene_render.py` は WebView 向けの描画入口です。`server/scene_rendering/` が画像読込、スライス合成、アニメーションのキャッシュとフレーム生成を担当します。UV の検証は素材の読込だけを参照します。

- `launch.py`：起動時に`server.native_html.build_html()`でHTML・CSS・JavaScriptをメモリ内に結合し、`pywebview.create_window(html=..., js_api=NativeBridge(...))`へ渡します。HTTPサーバーは起動しません。
- `server/native_bridge.py`：固定操作だけを公開するJS–Python直接ブリッジ。ファイルパス、入力サイズ、保存先を検証します。
- `server/storage.py`、`server/paths.py`：アセット参照を`./assets/`、書き出しを`./out/`に制限。出力リポジトリは `./out/` 自体で、旧 `./out/assets/` は作成しません。Quest／Sceneは `out/quest/`・`out/scene/` に固定。原子的保存・SHA-256・バックアップ。
- `platform/src/storage/quest_store.rs`：Questの一覧・表示名・再採番・一括生成の保存をRustで処理。複数ファイルの更新は共通排他、先行バックアップ、競合確認、失敗時の巻き戻しを伴います。
- `server/bridge.py`／`engines/motion/`：ゲーム素材の読み込み、Preset評価、Cocos 1.x Motion姿勢計算、plist画像抽出。
- `server/scene_validation/` は素材・スクロール・イベントの診断を分担します。呼び出し元は従来の `server.bridge.validate_scene` と `server.scene_features.validate_interactions` を利用できます。
- `server/scene_buttons.py`：通常ボタンの可変長・押下縮小の追加契約、端画像の片側反転・旧横並び切り出し・別UV／独立右端の解決、反復寸法検証、原寸RGBA合成、イベント追加ボタンの走査。`server/scene_render.py`でプレビュー画像を生成し、`web/scene/editor.js`で押下縮小を一時描画変換として適用します。`server/bridge.py`・`server/scene_uv.py`で構造と実素材を保存前に検証します。
- `server/scene_render.py`、`server/scene_uv.py`、`server/scene_features.py`：Sceneの画像・直接編集用UV数値変換・スライス画像・Cocos UIアニメーション、イベント・スクロール定義の検証。
- `server/viewer/` で姿勢を解決し、GPU と CPU の描画先を選択します。`server/viewer_export.py` からの PNG 出力は `server/viewer/png.py` が検証し、既存のファイルを保護します。
- `server/viewer_diagnostics.py`：Bone・Spriteの位置と色・Blend診断、UV/Y／髪表示補正。すべてプレビュー専用。
- `server/gpu_preview.py`：Rust `platform` のwgpuレンダラーへ描画要求を送信。GPUデバイスとテクスチャを再利用し、失敗時はRustのCPU画像処理に切り替えます。
- `engines/quest/`：Questの構造検証・敵定義と配置に統合した分類/表示フィールドの検証・正確なDecimal Drop一括編集。独立した分類/表示JSONの読込・書込・結合APIは廃止。Quest全項目でnullを拒否し、表示値の未解決は0とする。
- `server/asset_dictionary.py`：拡張子別辞書生成とファイル保護。
- `server/quest_routes.py` / `web/quest/routes.js`：Quest遷移辞書の編集・分類候補・実Scene/Quest参照検証。`/api/quest-routes/open`（読込）、`import`（JSON/CSV/TSV解析）、`validate`、`save`（明示確認・固定パス・SHA-256）。`server/public_data.py` のQuest出力に連携し、`server/quest_index.py` で参照保護の再採番禁止を行います。
- `web/scene/runtime/wasm.js` がプレビュー用 WASM を初回利用時に初期化し、入出力バッファーを管理します。`web/scene/canvas/` が座標入力とスライス画像の描画を、`web/scene/forms/transition.js` が遷移先の入力とエラー表示を担当します。
- `web/scene/audio/playback.js` はプレイヤーとデコード結果のキャッシュ、再生許可待ち、Scene 遷移時の再生継続を管理します。音声選択と再生枠の判定は Rust が行います。`audio/dialog.js` は登録・試聴の画面と編集結果の適用を担当します。
- `rust/documents/scene_files.rs` で比較用 WebView のファイル名と候補を判定します。候補には直下の保存済み Scene を列挙し、手入力では階層付きの名前も受け付けます。`rust/preview/interaction/candidates.rs` に候補をまとめて渡し、最後の取得か中断で収集中の状態を破棄します。
- `web/scene/editor.js`：素材・UV編集は新規配置と同じフォルダーUIと`/api/scene/folder`を利用し、現在のディレクトリだけを列挙します。設定中の素材・UVは状態／部品ごとのdraftで管理し、閲覧先や検索条件と分離します。
- `web/scene/editor.js`、`web/motion/stage.js`、`web/viewer/atlas_viewer.js`、`web/app.js`：各エディタの表示・操作。
- `server/extra_masters.py`、`server/master_paths.py`、`web/masters/additional.js`：Skill・Ability・Tactics・Offline ItemのCSV編集共通処理。Offline Itemは固定パスで、効果辞書に依存しません。
- `web/formation/studio.html`：提供されたHTMLエディタの共通UIへの埋め込み。

旧GUIの同梱・起動API、旧解像度変換、Skill計算用補助JSONの生成機能は廃止。

## GPUの範囲

Rust `platform` (`image`, `wgpu`) でPNG/JPEG/WebP/TIFFのデコード、PNG出力、補間、RGBA合成、GPU描画を処理します。画像はWebViewへ転送します。GPU描画とCPU画像処理はRustのテストで検証しました。

FreeTypeとrustybuzzを使用し、Sceneの付属テキスト、UIラベル、診断ラベルの文字幅計測・組版・文字のRGBA描画をRustで行います。TTF・OTF・TTCのフォントデータを使用し、ホストはUI用の既存デフォルトフォント選択と描画結果の転送を担当します。

WebView2のHTML読み込み上限に合わせ、SceneとToolsのWASMは起動時にネイティブブリッジ経由で192 KiBずつ取得します。HTTPサーバーは使用しません。

音声試聴はRustで音声データを取得し、WebView2のHTML Audioを再生に使用します。合成WAVによるBGM・SEの実再生は実WebView2とChromiumで検証済みです。HCAの実素材による再生検証は未実施です。

## セキュリティ

WebViewの画面はメモリ内のHTMLで、`connect-src 'none'`のCSPによりネットワークへの要求を抑止します。外部コードの実行、任意のパス参照、未知の保存先を許可しません。共通ストレージは `.git` 管理領域への直接アクセスを拒否します。画像と音声はローカルのRust処理で読み込み、データURIで転送します。

## 共通UIの作業支援

`web/app.js` の `TOOL_GROUPS` をホーム・ツール検索で共用し、機能説明と検索用語を一元管理します。画面遷移は既存の `route()` を使用し、公開データ出力もホームへ移動できた場合のみ既存ダイアログを開きます。未保存の作業状態は既存の `state.dirty` を参照する表示専用の連動処理であり、保存状態を別管理しません。通知履歴は `notice()` の入力を最大50件のメモリ内配列へ記録し、表示時にエスケープします。外部通信や新しい保存ファイルは使用しません。編成iframeからの共通ショートカットは既存の送信元検証後に許可済みの2操作だけを処理します。

クエストの候補選択では共通のページ描画処理を利用し、既存の候補取得・ID検証・編集処理と分離しています。ファイル一覧の件数・読込状態、Sprite選択状態はUI内で管理し、保存フォーマットやNativeBridgeのAPIは変更しません。
