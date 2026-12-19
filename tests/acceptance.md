# Tools 受入台帳

更新対象の正式出力とネイティブプレビューについて、合成Fixtureによる結果を記録する。

| Case ID | 条件と期待値 | 実装・Fixture | 判定 |
| --- | --- | --- | --- |
| TOOL-OVERLAY-01 | 重なったSceneの描画順・トグルの入力先が、順序変更と保存・再読込後に逆転する。プレビュー非表示は保存順に影響せず、下層の入力を解放する。 | `desktop/src/scene_view/preview/overlays/tests.rs` の `preview_order_and_input_follow_saved_overlay_order`、合成画像・Scene | pass |
| TOOL-OVERLAY-02 | 未解決参照を保存時に拒否し、Scene改名による参照切れも拒否する。 | 同上 | pass |
| TOOL-ITEM-01 | OfflineItemの固定3列、空欄のIconFileName、ファイル名の入力、旧ヘッダー・余分な列・Path指定の拒否を検証する。 | `rust_core/tests/parity.rs` の `offline_item_icon_column_is_exact_and_rejects_paths` | pass |
| TOOL-ITEM-02 | 公開出力がIconFileNameを維持し、公開目録のSHA-256が一致する。 | `rust_core/tests/phase2b.rs` の `public_bytes_oracle`、`phase2b_baseline.json` | pass |
| TOOL-BOSS-01 | 固定WaveにBossを2体登録する場合や、自動Waveで復元抽出によりBossが2体以上出現し得る場合を拒否する。 | `rust_core/tests/parity.rs` の `boss_waves_cannot_produce_multiple_boss_instances` | pass |
| TOOL-GACHA-01 | Character MasterのBP=0をガチャ候補から除外し、保存・公開出力を拒否する。 | `desktop/tests/document.rs` の `gacha_save_checks_character_master_revision`、`rust_core/tests/phase2b.rs` の `public_gacha_rejects_initial_distribution_characters` | pass |
| TOOL-SCENE-FORMAT-01 | 旧版Sceneを上書きせず読込拒否し、現行v2を読込可能にする。旧生成PNGの辞書収録を拒否する。 | `desktop/src/shell/editor_tests.rs` の `retired_scene_version_is_rejected_without_rewriting_the_file` | pass |
| TOOL-OVERLAY-03 | 正式素材を用いたToolsとClientの同一Sceneの描画・入力比較。 | 正式素材・Client新規結線の検証待ち。 | not_run |
| TOOL-FORMAL-01 | 背景ボタンの保存・実画像SHA-256・プレビュー遷移を確認し、付属テキストは正式保存を拒否して下書きから復元する。 | `background_button_activates_preview_scene_transition`、`scene_material_validation_and_save_use_the_same_resource_geometry` | pass |

Rust試験はオフラインで実施する。SceneLogicの固定参照更新前は検証用に同一ワークスペース内のSceneLogicをCargoのローカルパスで指定した。実素材・外部Release・実端末での受入は未実施。
