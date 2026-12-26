# リファクタリング作業記録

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

- 分類は PROGRESS、停滞0回。直近の成果は `41fc482`。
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
