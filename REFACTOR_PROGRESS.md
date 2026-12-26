# リファクタリング作業記録

- T51 COMPLETED、優先度中、依存T50。7ff1210 の tests/scene_artifacts.cjs がSceneの3スイートのWASMとCLIを解決。ホスト指定のReleaseと単独実行のdevで各71件成功。開発用成果物641.1 MiBを整理した直後にも、指定バイナリーでPythonの2試験（Node 53件と11件）が7.112秒で成功。再度のdev整理は削除0件。20秒の制限を維持。単独実行時の初回ビルドには別途時間と容量が必要。

- T50 COMPLETED、優先度高、依存T49の検出結果。aeacb72 でScene、Tools、編成HTMLのBase64デコード先を事前確保。実WASMとタイムアウトを維持し、test_editor_logic は20秒超過から10.683秒で成功。Nodeで合成100万バイトの7回中央値301.148→139.445 ms。0〜256バイトの境界と不正入力を照合。統合再試験でも成功。WebView2は別実行で起動・合成PCM再生成功（一時ディレクトリの暗黙解放警告あり）。

- T49 COMPLETED、優先度高、依存T48、T50、T51。全体照合と既存失敗の切り分けを実施。最終梱包はWebViewの37スクリプトがHTML宣言と一致し、初期設定を含む38個のインラインスクリプトの構文と804,843バイトのHTMLを確認。結果と対象外の既存問題は以下に記録。

## 横断検証の結果

Tools の基準 9e09677 から、web のJSは7,051→7,411行、Rustは53,239→54,207行。製品側のTSは0行。実行系の分割と橋渡しの追加を含む。Releaseの tools-preview は4,010,817→4,151,725バイト。scene-preview-clock はT41直前の1,028,135→1,031,015バイト。端末全体の起動時間と常駐メモリは未計測。合成試験の時間を実機全体の高速化率に使わない。

- Questの入力・配置を web/quest/placement、Rustの編集を quests/quest/editor、ルートを quests/quest_routes に分離。formation、gacha、public_data で入出力・編集・公開検査を分離。Sceneは web/scene/animation、canvas、forms、text が各UIを担当。Rustが時刻・矩形・順序を計算し、JSがイベント・表示・応答世代・画像寿命を管理。公開関数の経路を維持し、RustからWebViewを要求しない。ブラウザー内の検索はT04の計測、DOMの選択状態とロケール依存の照合に基づき維持。Sceneの初期化・クリップボード用合成入力の修正は aba8b13 と 4f8deec。
- Rustはブリッジ2件、rust_core 33件、platform 20件、desktop 54件と個別GPU・合成WAVの2件を各変更に対応する検証で確認。Nodeは11+53+7+17件。標準unittest 5スイートの再試験は46件中43成功、2失敗、1件は明示起動で別途成功。EdgeとWebView2を使用。T51後は変更に関係するNodeとPythonの起動試験を再実行。pytest専用試験・実ゲーム素材・実HCAは使用していない。
- SceneLogic 6835df4→fd4c24e はRust 20,188→20,315行。document/assemblyで組立順と描画準備を分け、resourcesの依存伝播を検証。GameLogic f3d19e5→32c93ce は14,412→14,467行。各ライブラリの試験、WASMとClippyの結果は各 REFACTOR_PROGRESS.md に記録。サブモジュール参照は変更していない。
- Client API01（999eab33）はAPIの変換とストリームを web/api/protobuf へ移動、JS行数は同じ。並行開発の作業差分は検証・コミット対象に含めていない。PublicAPI 6c63533 はJS 74行を認可画面の責務別に分け、配信バイト列を維持。Rustは2,365→2,369行。サーバー群の検証は GameServer/REFACTOR_PROGRESS.md も参照。サイトは配布判定が既にWASM、JSがDOM・取得・起動失敗時の案内を担当する。外部サービスと本番公開は検証していない。

### 既存不具合（挙動変更を伴うため今回の修正対象外）

test_native_roundtrip_preserves_normal_asset_settings と test_native_save_reopen_validation_and_missing_font はWebViewの保存境界で失敗。9e09677と同一の server/operations/documents.py、server/scene_documents.py と rust/documents/scene_preview.rs で、正式出力側が素材パスを拒否し、編集側は逆に name と sha256 の組を拒否する。合成素材で両方を再現。単発CLIと常駐ワーカーでエラーが一致し、素材なしSceneの保存・再読込、両方の不正入力で上書き拒否後も元ファイルがバイト一致することを確認。テストの期待値と公開時の検査は変更していない。解消には編集用の解決済みデータと公開用表現を相互に変換する仕様対応が別途必要。

- T48 COMPLETED、優先度中、依存T46。824424b でSceneのフォルダーUIを web/scene/forms/folders.js へ移し、ディレクトリ表示・フィルター・設定保存を共有。Edgeで新規追加の先頭選択、既存UV素材を保持した絞り込み、親階層への移動、切替前の遅延応答破棄を確認。Node 88件、Rustブリッジ2件、Clippy、fmt成功。

- T47 COMPLETED、優先度中、依存T46。5680ecf でUV座標の逆変換を一度で行い、WASMでドラッグ矩形を一括返却。ポインター移動中の描画前の呼び出しは8回から2回。従来の数値APIで移動・リサイズ・強制描画・範囲外を照合。Scene 53件、Edgeでドラッグとキャンセル復元、wasm32 Clippy・fmt成功。

- T46 COMPLETED、優先度中、依存T42。ff02a11 で web/scene/canvas/uv.js に描画と入力を分離。通常矩形の投影・操作点取得は投影設定後の21回を1回に集約。無効な矩形は従来の外枠表示を維持。Node Scene 53件、Edgeで合成120×60画像の150%拡大・フィット・ドラッグ・リセット、wasm32 Clippy・fmt成功。

- T45 COMPLETED、優先度中、依存T44。25741cc で web/motion/stage.js の被弾モーション最終フレームをRustへ移し、描画時の区間一覧を再利用。Rust 33件、WebView 17件、両ターゲットのClippy、Release WASM、fmt成功。要求URLを照合。Edgeの試験用文字列評価がCSPで拒否されたため、ポリシーを維持してテストの待機を変更。合成素材2体の再生とシーク・停止・終端復帰に成功。

- T44 COMPLETED、優先度高、依存T43。f859d4e で web/motion/editor.js の60fps積算、終端停止、シーク範囲、トラック座標の丸めを rust_core/src/animation/motion に移した。Rust 33件・WebView 16件で時刻の後退、端数、ゼロ幅、終端の旧式と照合。Release WASM、両ターゲットのClippy、fmt成功。Edgeで合成素材を選択しトラック移動・キー停止・終端復帰を確認。

- T43 COMPLETED、優先度高、依存T42。全リポジトリの追跡ソース種別・変更状況と既存記録を照合。Tools 9e09677→59cb0c5 はweb JS 7,051→7,308行、Rust 53,239→54,044行。計算が残るモーション時計をT44へ追加。Clientの並行変更32件、サイトの未確定3文書、Toolsの既存2件は対象差分に含めない。サイトは配布APIと型変換、PublicAPIはCSP下の認証フォーム、SceneLogicは試験用JS、その他のサーバーとGameLogicにJS/TSなし。GameAssetsは追跡ファイル名の検査のみ。

- T42 COMPLETED、優先度中、依存T41。59cb0c5 で web/scene/animation/playback.js に再生時計と配置別の再生管理を分離。rust/preview/playback/clock.rs の新旧APIで最終フレーム、同一フレームへの周回、低FPSを照合。時計を進める際の配置ごとのWASM比較は最大2回から1回、再描画決定後は0回。Node全4スイート（86件）で停止・再開、改名、画面離脱、Edgeで初回描画を確認。wasm32 Clippy、fmt成功。検証後にTools開発用819ファイルを整理し、Releaseを維持。

- T41 COMPLETED、優先度高、依存T40。4e01d37 で rust/preview/playback/sheet.rs と web/scene/runtime/wasm.js の範囲・先読みとページ別の切り抜きを一括化。準備済み11フレームのシート処理は1ページで88→11回、11ページで143→11回。合成Node試験11,000フレーム7回の中央値は順に69.744→54.834 ms、58.250→46.003 ms。時計・DOM・GPUは計測外。Release WASMは1,028,135→1,028,866バイト。Node 86件、既存APIとの照合、メモリ拡張、Edge初回描画、wasm32 Clippy、fmt成功。

- T40 COMPLETED、依存T37、優先度中。1867c62 で web/scene/animation/sheets.js に取得・画像寿命を分離し、先読みの停止条件を rust/preview/playback/sheet.rs へ集約。実WASMで1・2・12・13フレームの境界と複数ページを確認。Node全86件、Edge初回要求順、リセット時の遅延応答と再取得、HTML組み込み順、wasm32 Clippyとfmt成功。検証後はTools本体とrust_coreの開発用成果物を整理しReleaseを維持。

- T39 COMPLETED、優先度高、依存T33。53b8a25 で web/quest/generator.js の確認・確定時の編集件数制限、未保存文書の競合、保存後に開く条件を rust_core の Generation に集約。JSはフォームのスナップショット照合と確認ダイアログを担当。失効優先・破棄確認・保存終了時に編集済みの場合の保持を実WASMで検証。Rust 32件、WebView 15件、Release WASMビルド、Clippy、fmt、JS構文成功。

- T38 COMPLETED、依存T37、優先度高。bf4c367 で tools-storage の hash・hash_batch のみプロセスを再利用。合成ファイル10回の照合は単発起動1.023秒、再利用0.055秒。内容変更・欠落・並列実行・終了後の再起動・タイムアウトを確認。別ルート同名ファイルを含むストレージ回帰2件成功。Edgeを含むRelease統合32件が63.384秒で全件成功。platformはGPU・フォント込み20件、Clippy、fmt成功。破損した開発用キャッシュを再生成し、検証後にdesktop・platform・PublicAPIの開発用成果物を整理。今後も検証の区切りで容量を確認して整理する。

- T37 COMPLETED、依存T36、優先度高。e31a705 で読み取り専用のScene CLIを再利用。20要求で単発起動1.029秒から0.055秒。異常系・並列160要求・終了後の復帰を照合。Scene単独変更でEdgeの初回シートから後続要求まで3.78秒から2.78秒。統合時の5秒超過はT38で解消し、制限を維持して要求順を検証。

- T36 COMPLETED、依存T31、優先度高。b0bf9cc で現行辞書の索引とハッシュを検証し、7aa0eb4 で内部Scene診断の入力を解決済みパスに統一。保存形式の検証は変更なし。外部・内蔵アトラスと公開ZIPの既存試験、Rustブリッジ2件、Clippy、fmt成功。

- T35 COMPLETED、依存T34、優先度中。web/quest/rewards.js の報酬一覧をDocumentFragmentで一括配置。合成DOMで100明細を表示したときのID参照は5,150回から100回に減少。初期表示・手動追加・検索結果追加・全消去・再配置のHTML、表示名、フォーカス、変更通知が変更前と一致。Node全4スイート85件とJS構文確認成功。実ブラウザーの描画時間は未測定。コミット f8d244c。

- T34 COMPLETED、依存T33、優先度中。報酬画面から配置分類を web/quest/placement/metadata.js へ分離。server/native_html.py の出力に全33スクリプトがHTML宣言順で含まれ、分類画面が一度だけ定義されることを確認。実WASMのWebView 14件成功。コミット 8989afa。

- T33 COMPLETED、優先度高、依存T32。Quest分類・表示設定のWave名と配置先をRustで判定。5項目の確定時は5呼び出しから1回に集約し、表示時には配置先の問い合わせが1回増える。下書きと文書順、最初のエラー位置、文書変更による失効、部分更新の防止を実WASMで検証。Rust 32件、WebView 14件、Release WASMビルド、Clippy、fmt、JS構文確認成功。コミット 00230a1。

- T32 COMPLETED、優先度高、依存T03。web/quest/status.js の敵編集確定で10項目と重複判定を一括化。rust_core の既存パーサーを使用し、通常時のWASM呼び出しは11回から1回。転送失敗時のみ項目単位でエラー位置を特定。実WASMで未変更の文字列ID、最初のエラーとフォーカス、重複判定、壊れた入力の訂正を確認。Rust 32件、WebView 13件、Clippy、fmt、JS構文確認成功。コミット 52f2f68。

ワークスペースの `REFACTOR_GOAL.md` に基づく今回の作業を記録する。前回の横断検証は `../GameServer/REFACTOR_PROGRESS.md` を参照する。

| ID | 優先度・依存 | 状態 | 対象と完了条件 |
|---|---|---|---|
| T01 | 高・なし | COMPLETED | WebViewのQuest編集を `web/quest/placement/`（Wave・敵配置・プレビュー）と `web/quest/items.js`（マスター取込）に分離。スクリプト断片の連結内容、登録順、断片を再連結した梱包HTMLの非空行が変更前と一致。コミット `992c315`。 |
| T02 | 高・T01 | COMPLETED | 初回報酬のID照合を `quest.editor_rewards` に統合し、未読込・空・有効・不明IDとエラー優先順を実WASMで検証。Node対象8件、WASM Clippy、整形・構文検査成功。コミット `9ee59c8`。 |
| T03 | 高・T02 | COMPLETED | Questの敵ステータス未入力判定をRustへ移し、一覧の参照済みIDと未入力数を1回のWASM呼び出しで取得。ECMAScript空白・フィールド順・0値と不完全な行を前後比較。Rust 31件、Node実WASM 9件、WASM Clippy成功。コミット `9ba2a08`。 |
| T04 | 通常・T03 | COMPLETED | 報酬候補を先頭50件で打ち切り、並び順と連続部分一致を維持。20,000件・5入力の照合と構文検査成功。WASM試作は結果が少ない場合の転送コストにより採用せず。コミット `414db87`。 |
| T05 | 通常・T03 | COMPLETED | ガチャ候補の部分一致と抽出キャッシュを `web/gacha/filter.js` に分離。条件不変のページ送り・選択では再検索を省く。Nodeで旧実装との結果・順序比較と、同一条件10回の再取得でマスターを再参照しないことを確認。梱包HTML・構文検査成功。コミット `41fc482`。 |
| T06 | 高・T05 | COMPLETED | Scene WebViewの画像デコード・待ち行列・キャッシュを `web/scene/text/raster_cache.js` に分離。並列上限、無効化、予算超過の回帰試験と梱包順検査に成功。Scene全体試験は変更前後とも添付テキストと既存Sceneのスイートに失敗あり。添付テキストの失敗は旧形式の素材参照を変換CLIが拒否する既存事象。コミット `024d9d3`。 |
| T07 | 通常・T06 | COMPLETED | 編成盤面の効果判定・ラベルを既存Rust型に統合。盤面だけで最大10回だったWASM呼び出しを1回に削減。実WASMの順序、符号、0、無効値の回帰試験、Rust 31件、wasm32 Clippy、fmt、埋め込みJSの構文検査に成功。コミット `cb01dd8`。 |

今回の開始時点でToolsは `9e09677`。既存変更の `.gitignore` と `server/quest_random.py` は作業差分から除外する。

- T01〜T05時点の成果は `41fc482`。以降の検証結果を含む集計は冒頭を参照。
- `C:\Program Files\nodejs\node.exe`（v18.14.0）の変更前のWebView WASM試験は8件成功、1件失敗。既存の `validEditorId` は `String.prototype.isWellFormed` がない環境で単独サロゲートをRustに渡す。今回のID参照照合とは独立した環境差として記録し、テストの定義は維持した。変更後は影響対象の8件を再実行した。
- Tools previewのWASMは変更前4,010,817 bytes、T02後3,998,689 bytes。起動時間は未計測。DOM読み取りとマスターのキー取得はJSに残し、許可の判断はRustに移した。WASMへ送るマスターキーは入力行に対応するものに限定した。
- 報酬候補の比較にはNode 18、合成20,000件、各30回の中央値を使用。WASM試作は0件で3.180→8.099 ms、希少一致で3.575→9.031 ms。転送・パースを含む遅化があったためJSを維持した。採用案の別測定は多一致で9.871→3.631 ms、0件で11.281→10.930 ms。実WebViewの時間は未計測。
- 共有ライブラリの現行基準として GameLogic `f3d19e5` の47件と SceneLogic `6835df4` の126件が `cargo test --locked --offline --all-features --quiet` で成功。両方の整形検査も成功。Client側の進捗は `../Client/REFACTOR_PROGRESS.md` に記録した。

- Scene WebView全体の既存試験はNode 18で追試。添付テキスト11件中2件、既存Scene 53件中8件が失敗。素材参照形式の差に加え、プレビュー音声・遷移の試験が失敗。名前とSHA-256だけを付ける試行では添付テキスト変換の試験は直らず、試行差分を除去した。次の調査ではCLI変換とプレビューの入力契約をそれぞれ確認する。

- 既存Sceneの試験を修正。遷移元Scene IDを設定して音声・遷移6件の検証を復旧（`aba8b13`）。複製・貼り付け2件はCLIへ現行の素材識別子を渡して復旧。既存Scene全53件が成功。添付テキストの変換2件は未解消。SceneDocumentは素材識別子のオブジェクトを要求し、一方で変換が呼ぶ image_source は解決済みパス文字列を要求する。変換境界の既存不整合を確認した。

| T08 | 通常・T06 | COMPLETED | Scene CLIのクリップボードと変換を専用モジュールに分離。Scene名の検証を共通化し、入力JSONの再生成と再解析を除去。Rustテスト2件、Clippy、fmt、既存Scene 53件成功。添付テキストは既知の変換2件が引き続き失敗。コミット db3b9de。 |

- T09 COMPLETED。T06、T08に続き、Sceneプレビューの編集中Sceneからの履歴初期化・遷移発行をRustで一括実行。WASM呼び出しは入力バッファ確保を含め6回から2回。要求ID照合と終了時キャンセルをRustで一体化。JSは非同期のAPI、文書世代照合、音声再生、表示更新を管理。実WASM使用の既存Scene 53件、専用Rustテスト2件、Clippy、fmt、JS構文検査が成功。コミット 5406e6e。

- T10 COMPLETED、依存T07。編成エディターの効果量の符号決定を既存Rustの入力経路と共有し、JSの重複テーブルと符号計算を除去。DOM変更の受付、ゼロで履歴を作らない判断、描画は既存の順で適用。Rust 31件、実WASM対象テスト、wasm32 Clippy、fmt、埋め込みJS構文検査が成功。コミット b6c2c34。

- T11 COMPLETED、依存T05。ガチャ候補の貼り付け文字列をRustで分割し、ピッカーと候補検証を共有。入力順、区切り文字、BOM、重複と空入力を実WASMで検証。Rust 31件、wasm32 Clippy、fmt、JS構文検査に成功。コミット dd2327f。

- T12 COMPLETED、依存T01。Quest配置画面のWave選択、順序変更可否、敵一覧、占有位置をRustで一括投影。描画あたりWASM操作3回から1回、固定配置では敵一覧を1回抽出して占有判定にも再利用。旧エンドポイントを維持。Rust 31件、固定・自動・空の実WASM回帰試験、wasm32 Clippy、fmt、JS構文検査が成功。コミット 645d314。

- T13 COMPLETED。Questルート辞書の一括取込で既存行との一致・競合と新規参照の有無をRustで判定。取込順とエラーメッセージを維持し、失敗時は編集行へ反映しない。Rust 31件、実WASMの一致・競合・欠落参照試験、Clippy、fmt、JS構文検査成功。コミット 2a3f3a4。

- T14 COMPLETED、依存T13。Questルート辞書の単件編集で、ボタン存在、正規10進ID・参照先存在、別行との重複を以前の順番でRustが検証。JSはフォーム取得と判定成功後の行更新を実行。Rust 31件、実WASMの編集元除外・不正入力・優先順位の検証、Clippy、fmt、JS構文検査が成功。コミット 9b9e106。

- T15 COMPLETED、依存T13・T14。Questルート一覧の参照状態と未登録ボタン数をRustで集計。検索・ページ送りではキャッシュを使い、編集・読込時に無効化。分類の表示・フィルターは既存の画面処理を維持。Rust 31件、実WASMの状態判定、JSのキャッシュ再利用・無効化を合成DOMで確認。Clippy、fmt、JS構文検査成功。コミット cff2770。

- T16 COMPLETED、依存T13〜T15。Questルートの座標・辞書入出力・編集判断を専用モジュールに分離し、従来の公開関数を同じパスに再公開。既存テスト31件、全ターゲットClippy、wasm32チェック、fmtが成功。コミット 9a6e753。

- T17 COMPLETED、依存T07・T10。編成のCSV入出力と効果コードの実装を専用モジュールに分離し、CSVの数式保護判定を共有。公開パスと入出力を維持。Rust 31件、全ターゲットClippy、wasm32チェック、fmtが成功。コミット ec8621a。

- T18 COMPLETED、依存T05・T11。ガチャ候補編集とマスター参照CSVの読込を分離。公開テーブルの妥当性・エンコードおよび既存公開パスを維持。Rust 31件（公開ガチャの候補検証を含む）、全ターゲットClippy、wasm32チェック、fmtが成功。コミット 0c963ce。

- T19 COMPLETED、依存T18。ガチャ参照Masterの各行で検証済み数値を固定配列に保持し、一時Vecのヒープ確保を除去。全列の構文検査を先に実施し、次に既存7列の範囲を従来順で検査。Rust 31件、全ターゲットClippy、wasm32チェック、fmtが成功。コミット a04285a。

- T20 COMPLETED、依存T16。公開データのQuest・ルート検証とManifestの構築を専用モジュールに分離。従来の入力ハッシュ記録、処理順、SceneLogic照合条件、公開パスを維持。Rust 31件、全ターゲットClippy、wasm32チェック、fmtが成功。コミット 4681f11。

- T21 COMPLETED、依存T20。公開物のバイト列とManifest種別を同一の出力型に集約し、パスの二重保持と索引による再取得を削除。公開済みQuest IDを組立中に保持し、ルート検証のパス再走査を除去。Rust 31件（公開バイト列照合を含む）、全ターゲットClippy、wasm32チェック、fmtが成功。コミット ae6433b。

- T22 COMPLETED、依存T20・T21。公開Masterの変換・相互参照検証を専用モジュールに分離し、後続Quest／ガチャに必要なID集合だけを型付きで返す。公開バイト列・ハッシュ取得順を維持。Rust 31件、全ターゲットClippy、wasm32チェック、fmtが成功。コミット cd477d0。

- T23 COMPLETED、依存T20〜T22。公開原本の列挙・読込・変更検知用SHA-256記録を同一型から提供。読込ごとにサイズ上限を検証し、同一入力のハッシュ再計算を避ける。単なる存在確認や列挙は変更検知対象に加えない。Rust 31件（公開バイト列と原本記録の照合を含む）、全ターゲットClippy、wasm32チェック、fmtが成功。コミット 8446cb3。

- T24 COMPLETED、依存T20。Quest公開の敵Skill検証で、診断ラベルをエラーの場合だけ作成。先に失敗したスキル欄と原入力の引用表記を回帰試験で確認。Rust 32件、全ターゲットClippy、wasm32チェック、fmtが成功。コミット 132442a。

- T25 COMPLETED、依存T24。Quest JSONの各オブジェクト・候補配列を単一出力バッファへ書き、階層ごとの文字列配列とjoinを削除。キー順、数値出力、サイズ制限と出力後の再検証を維持。既存バイト列比較を含むRust 32件、全ターゲットClippy、wasm32チェック、fmt成功。実行時間は未計測。コミット 5d3d4d4。

- T26 COMPLETED、依存T25。共通十進JSONエンコーダーが配列・辞書を既存バッファへ直接追記。Quest出力も同じ経路を使用。小数・負ゼロ・改行エスケープ・空配列のバイト比較を既存試験へ追加。Rust 32件、全ターゲットClippy、wasm32チェック、fmt成功。実行時間は未計測。コミット e87b120。

- T27 COMPLETED、依存T25・T26。変更前のシリアライザー（4540ac4）と現行を同一WindowsのReleaseテストプロセスで照合。合成Questは固定配置のみ。1 Wave・303 bytesと200 Wave・27,062 bytesで出力がバイト一致。順序を交互にした9試行の中央値は1 Waveを2,000回で127.476→108.973 ms、200 Waveを20回で161.760→102.765 ms。実データやブラウザーの測定値には外挿しない。計測用一時ソースは削除。

- T28 COMPLETED、依存T03・T12。QuestエディターをWave選択・編集、敵ステータス、Drop入力へ分離。TSVの行一覧・列一覧の一時確保を除去し、先に全行数、次に各行の列数と値を検査する順序を維持。Rust 32件、全ターゲットClippy、wasm32チェック、fmt成功。コミット 49c6e4a。

- T29 COMPLETED。Node 18の全WebView試験で、孤立サロゲートがWASM JSON解析例外となる既存環境差を確認。Unicodeモードの判定に置換し、新旧エンジンでWASMへ渡す前に拒否する既存意図を満たした（49624b0）。全4スイートを再試験し、既存Scene 53件、トグル7件、WebView 13件が成功。添付テキストは既存の変換契約不整合2件が残る。JS構文と差分チェック成功。

- T30 COMPLETED、依存T08・T29。素材変換CLIは寸法確認と同じ解決済み編集ビューを受け取り、保存用の識別子の検証と分離。既存コードの不整合で失敗していた種別変換とスライス変換が既存の試験データ・アサーションのまま復旧。Node 18で4スイート全84件、SceneブリッジRust 2件、Clippy、fmtが成功。保存処理の参照検証は従来どおり。コミット a375be0。

- T31 COMPLETED（ネイティブ統合試験）。24411c8 時点の freetype-sys のアクセス拒否は許可されたオフラインビルドで解消。desktop通常54件、個別のGPUと合成WAV再生2件成功。Pythonホスト13件・Scene起動19件の問題はT36〜T38で対処し、Edgeを含め全件成功。
