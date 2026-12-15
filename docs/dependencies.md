# 依存関係

## 実行時

| ライブラリ | 用途 | ライセンス |
|---|---|---|
| pywebview | HTML/JS WebViewとPythonブリッジ | BSD-3-Clause（配布元メタデータに基づく） |
| Pillow | テクスチャ解析、PNG生成、画像描画 | MIT-CMU（配布元メタデータに基づく） |

WindowsはMicrosoft Edge WebView2 Runtimeを使用します。実行時にFastAPI、Pydantic、HTTPX、Uvicornは必要ありません。HTML/CSS/JavaScriptは同梱し、Node.jsやCDNの読み込みも不要です。

## テストのみ

開発用Python依存関係は `requirements-dev.txt` に分離しています。`pytest`、`playwright`、Chromium、JavaScriptロジック・構文検証用のNode.jsを使用します。これらは通常起動には不要です。導入方法・分類・厳密実行は [`quality_assurance.md`](quality_assurance.md) を参照してください。

提供された既存ツールのコードを解析エンジンとして再利用しています。ゲーム由来素材と既存ソースの再配布権については別途確認が必要です。実ゲーム素材は配布物へ含めません。
