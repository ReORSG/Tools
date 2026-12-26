# 非Sceneロジック Rust移植状況

調査・実装日：2026-12-15

## 結論

SceneLogicを待たずに移植できるTools専用ロジックを `tools_core` に実装しました。独立したライブラリとJSON CLIのソースを提供します。実際のTools/Client/SceneLogicのGit作業ツリーは作業環境で確認できず、過去のTool最新版の作業コピーを参照しています。既存リポジトリへのコミット、既存UIへの接続、Rustコンパイルは行っていません。

## 出典

- Tool：直前の付属テキスト機能対応版 development_tool_suite.zip、SHA-256 `a427abf9466a672c5bd2c5e5d79b02d6aada41d62d33ee98f104d7c44908307b`。
- Client：添付 src.zip、SHA-256 `a0fe499b8cce16f13830c8b03c9c37cd59dfa44065f58cabc4cd6207137a1d0e`。JSON重複キー拒否visitorの既存Rust実装を利用。
- SceneLogic_共通化調査・移行仕様.md S01〜S25、§10の責務境界。
- 既存Toolの tests/ および docs/output_data_structures.md、docs/numeric_parity.md、character.md。

## 実装一覧と根拠

「コード作成」はRustソースの記述を指し、ビルド・動作合格を表しません。

| Rust | 既存Python/Rustの情報源 | コード作成範囲 |
|---|---|---|
| csv.rs / json.rs | server/csv_diagnostics.py、engines/json_encoding.py、Client/src/serialization/json.rs | BOM、CSVエクスポートpadding/列契約、引用符、JSON重複キー拒否 |
| formation.rs | server/formation_csv.py:1–99 | 13列、効果・GridID、連番、UTF16長、formula保護、BOM/CRLF |
| character.rs | server/character_master.py:80–182、server/gacha_tables.py:36–52 | 14列、合成ID、数値範囲、Skill/UF/Tactics参照、CSV |
| gacha.rs | server/gacha_tables.py:119–163 | Character Master ID参照、4レアリティ、重複、排出比率（ゲーム内抽選ではない） |
| master_codes.rs / masters.rs | server/extra_master_schema.py、server/extra_masters.py:30–173 | Skill/Ability/Tactics/Offline Item編集用のコードと段階 |
| tactics.rs | server/tactics_csv_codes.py:1–116 | 対象・効果分類・制限・段階・警告 |
| effect_dictionary.rs | server/master_effect_dictionary.py:21–162,199–234 | 辞書正規化、項目、変数、段階の検証、拡張コード |
| quest.rs | engines/quest/quest_core.py:66–117,173–535,611–671,837–903、engines/quest/drop_batch.py | Quest構造、固定/自動配置、占有、ステータス、初回報酬、上界、速度、Wave順、Drop変更、出力 |
| quest.rs references | server/quest_assets.py:51–122 | 供給された敵・アイテム・Skill一覧との参照比較 |
| quest_random.rs | server/quest_random.py:25–272 | 生成条件、ID候補、配置、ステータス、Drop、整数シードによる生成 |
| quest_index.rs | server/quest_index.py:64–76,115–181 | 表示名と再採番計画、遷移辞書によるロック受理 |
| motion.rs | engines/motion/core.py:43–135,247–291,455–541、engines/motion/presets.py:95–135 | 舞台座標、移動時間、timeline、相対イベント、Preset merge |
| resource.rs | server/asset_dictionary.py:82–122 | 提供済み素材メタデータからの辞書生成、SHA-256 |

## 留意事項・未移行範囲

以下は全機能を移行済みとみなさないための一覧です。

- GUI、JSの編集イベント、native bridgeの既存各エンドポイントの差し替え、起動・配布・パッケージ処理は未移行です。付属アダプターは呼び出し例であり、自動接続していません。
- ファイル検索、symlink検査、原本のバックアップ、atomic save、競合hash、ログ、復旧Draft、Questファイルの実再採番、Quest生成のファイル書込みは既存ホストの責務として残しています。
- Quest JSONのPython版はDecimalを使用します。今回のRustコードではserde_jsonの通常の数値表現（f64）を使用したため、極小値のアンダーフロー、入力数値の字面、Decimalの精度、Drop旧確率の表示文字列までの完全互換は未完了です。Quest公開データのバイト一致や丸め境界の検証が必要です。検証メッセージの文面・診断順序も完全一致ではありません。
- Questランダム生成のMT19937初期化、getrandbits、randbelow、sampleを既存Python互換を意図して実装しています。ただしRust側未実行のため乱数出力一致は未確定です。0.01%単位検証は浮動小数点許容値を持ち、Python Decimalの厳密な境界検証との完全一致は未確定です。
- Questの生成Presetファイルの管理、既存Pool revision算出、敵素材ファイル名の探索、Quest Indexのrevision・バックアップ・Draft移行は別途接続が必要です。
- CSVエンコード、空白、CP932とencoding_rsのShift_JIS実装の互換性についても実素材での比較が必要です。CSVの最大サイズは安全側の制限を追加している箇所があります。
- resource辞書はグループ化と出力計画です。ファイル走査/生成素材の除外/Sceneのパス検証はホスト側で実施します。パス順はRust側で明示的にソートされるため、旧辞書とのバイト一致は未確認です。
- モーション調整のプロジェクト全体の検証・全Preset編集コマンド・書き出し・実素材の読込は未移行です。SceneLogicと重複し得るCocos/atlas/pose解析は対象外です。
- public_data.pyの全公開データ収集・manifest生成、アセットのディレクトリ走査、音声/映像デコード、masterのプレビュー素材探索、ブラウザの実描画、OS依存処理は未移行です。
- GameLogicに属するゲーム本体の戦闘や抽選を新規実装するものではありません。SceneLogicが完成した際に相互の責務重複を防ぐ必要があります。

## 検証

Python側：既存Toolのformation_csv.normalize_formation_csv、gacha_tables.validate_table、extra_masters.validate_rows、master_effect_dictionary.validated_rules、quest_random.prepare/_generate、motion.resolve_timeline、motion.actor_world_at_tick、quest speed_entriesを実行し、比較データとしてtests/fixtures/python_baseline.jsonを生成しました。Questは固定配置とDrop付きの2件の生成結果を含みます。

Rust側：tests/parity.rsに既存Python結果の比較、境界値、重複、Quest編集・再検証のテストを記述しました。rustc/cargoが実行環境に存在しないため、cargo fmt/check/clippy/test/buildは未実行です。Rustコードがビルド可能なことを保証するものではありません。

導入時はREADMEのコマンドでcrate単体を検証し、各機能の既存Toolの回帰テストをRust呼び出しに接続してください。比較データを維持し、エラーや非互換を修正したうえで旧Pythonの純粋処理を除去する方針です。
