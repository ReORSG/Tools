# Tools 固有ロジック Rustクレート（工程2-B補完版）

既存の Tools/rust_core/ を差し替えるためのRustソース一式です。クレート名は前回と同じ tools_core です。SceneLogicやClientへの直接依存はありません。SceneLogicの一般処理と重複するScene解析・描画・入力処理は所有しません。

**実装ソース及び比較テストを追加しましたが、コンパイル・テスト合格は未確認です。工程2-Bの受入条件を満たした完成版ではありません。** Rust実行環境におけるビルドと回帰テストが必要です。詳細は docs/migration_status.md を参照してください。

## 配置

ZIPのルートには Tools/rust_core/ が含まれています。現在のリポジトリに同じディレクトリ構造で取り込みます。

    Client/
    SceneLogic/
    Tools/
      rust_core/
        Cargo.toml
        src/
        adapters/
        scripts/
        tests/
        docs/

SceneLogicのサブモジュール設定や既存GUIの差し替えは工程3の作業です。本クレートにはSceneLogicの複製を含めていません。

## 受入テスト

Rust 1.89以上を使用します。正式Masterの読込・検証はGameLogicのmaster-source機能を使用するため、ToolsのGameLogicサブモジュールを初期化してください。

    cd Tools/rust_core
    cargo fmt --all
    cargo check --all-targets
    cargo test --all-targets
    cargo clippy --all-targets
    cargo build --release

比較fixtureには既存Python版及びJavaScript版から直接生成した結果を使用しています。scripts/generate_phase2b_fixtures.py は元Toolsのルートを引数に取り、Python標準ライブラリとNode.jsで工程2-Bのfixtureを再生成します。既存のユーザーデータには書き込みません。

    python scripts/generate_phase2b_fixtures.py /path/to/original/Tools

## 接続

Rust版ToolsのCargo.tomlで以下を参照します。

    [dependencies]
    tools_core = { path = "rust_core" }

既存Pythonからは adapters/tools_core_bridge.py により標準入出力のJSON CLIを呼び出せます。CLIは入力 {"operation":"…","input":{…}} を受け、成功時に {"ok":true,"data":…}、検証エラー時に {"ok":false,"error":"…"} を返します。

例：

    {"operation":"motion.new_project","input":{"new_ids":["stage_1","stage_2","stage_3","stage_4","stage_5","stage_6"]}}

新規ID、時刻、素材の実ファイル情報、元ファイルのSHA-256、SceneLogicによる検証結果をホストから渡します。編集結果は、新しいデータまたは保存計画として返します。ファイルの実書込みや原本の削除は行いません。公開計画の input_bytes と outputs はパスからバイト配列への辞書です（UTF-8、BOM、CP932、未変更原本を扱うため）。サイズの大きいデータはRustのライブラリAPIを直接利用してください。

## 新規追加モジュール

- decimal.rs: 正確なJSON十進数、f32境界、Quest出力。
- description.rs: Skill、Ability、Tacticsの説明文分類及び辞書適用。
- motion_edit.rs: 作成・編集・Preset・承認・検証・書出し。
- quest_presets.rs: 生成条件Presetの読み込み、追加、変更、削除計画。
- tool_catalog.rs: マスターパス、敵素材名、アイテム、ガチャのカタログ処理。
- public_data.rs: 公開データの検証、変換、manifest、原本revision。
- drafts.rs: Draft名、内容の生成・検証・Quest再採番への追随計画。
- quest_routes.rs: Quest固有の遷移辞書CSV/TSV/JSON、分類、QuestID照合。Sceneのボタン探索・一般照合はSceneLogicのS24を参照。

以前のRustコードも同梱しています。工程3では docs/api_operations.md をAPI接続の入口とし、元の各Python/JS操作と同じデータ契約を照合してください。
