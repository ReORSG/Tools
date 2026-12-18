# 各ツールの出力データ構造

**文書の目的：** 主要6ツールが生成・更新するファイルの配置場所、データ型、キー名、意味、参照方法、検証規則を説明します。  
**対象範囲：** 本文の主要6ツール部分は旧統合ツールの出力形式をもとにした互換性資料です。追加されたCharacter・Skill・Ability・Tactics・Offline Item・ガチャのCSV/JSON編集仕様は [`master_data.md`](master_data.md) と [`README.md`](../README.md) を参照してください。本文中で現行実装と差がある場合は現在の保存APIとそのテストを優先し、未照合の旧形式を現行仕様と断定しません。

> **読み方：** 「必須」「標準出力」は本文が参照する保存時バリデーターとシリアライザーに基づく要件です。Sceneの未知フィールドは保持されることがあるため、掲載したキーだけがあらゆるSceneで使えるという意味ではありません。サンプルの数値・ID・素材名は説明用であり、実ゲームの確定値ではありません。

## 1. 出力先の一覧

すべての相対パスは**アプリ配置ディレクトリ**を基準にします。出力リポジトリのルートは `./out/` 自体です。入力素材用の `./assets/` と区別します。

| ツール | 主な正式成果物 | 形式 | 用途 |
|---|---|---|---|
| 編成編集 | `./out/data/formation/formation.csv` | UTF-8 BOM付きCSV | 編成ID・名称・配置マス・効果 |
| クエスト編集 | `./out/quest/<ID>.json` | JSON | Wave別の敵配置・ドロップ。IDは数値ファイル名で管理 |
| ストーリー・Quest遷移辞書 | `./out/data/quest/quest_routes.json` | JSON Object | 正式Sceneボタンキー → QuestID（u32） |
| シーン編集 | `./out/scene/<ファイル名>.json` | JSON | Scene v2のUI・背景・イベント・素材 |
| モーション調整（編集用） | `./out/battle_motion_project.bmtproj.json`（既定） | JSON | 共通Preset、個別差分、編集・プレビュー情報 |
| モーション調整（Client向け） | `./out/battle_motion_timing.json`（既定） | JSON | 採用済みの共通Preset・個別Override |
| アセット辞書 | `./out/dict/<extension>/assets_dict.json` | JSON ×10種類 | 同名素材のパス・SHA-256分類 |
| plist / ExportJson素材ビューアー | `./out/viewer/<名前>.png`（明示的な書き出し） | PNG | Sprite・モーション静止画。ゲームデータの正式成果物ではない |
| Characterマスター編集 | `out/data/character/character_master.csv`（既定） | 14列CSV | キャラクターステータス |
| Skillマスター編集 | `out/data/skill/skill_master.csv`（既定） | 8列CSV | スキル編集用マスター |
| Abilityマスター編集 | `out/data/ability/ability_master.csv`（既定） | 7列CSV | Ability編集用マスター |
| Tacticsマスター編集 | `out/data/tactics/tactics_master.csv`（既定） | 10列CSV | Tactics編集用マスター |
| オフラインアイテムマスター編集 | `out/data/item/offline_item_master.csv`（固定） | 3列CSV | ID・Name・IconFileName |
| ガチャ排出編集 | `assets/gacha/gacha_rare_0.json` / `assets/gacha/gacha_normal_0.json` | JSON | レアリティ別候補ID |
| 効果コード辞書 | `out/config/master_effect_dictionary.json` | JSON | 説明文と編集用コードの対応 |

**固定パスと可変パス：** マスターCSVは種類別ディレクトリ内の既定名を表示しますが、同フォルダーの別CSVも選択できます（Offline Itemはファイル名まで固定）。編成CSVは名前まで固定されています。Questの新規IDは自動採番または明示指定で、辞書未登録時の並べ替えでは数値ファイル名も更新されます。非空辞書の保存後は再採番不可です。Sceneは専用フォルダー内でファイル名を選択します。モーションの2ファイルは上記が既定名で、`out/`内の許可された名前へ保存できます。辞書は生成時に10種類すべてのファイルを用意します（対象素材が0件でも空オブジェクトを生成）。

### JSON共通の物理出力形式

新規生成・保存するJSONはUTF-8（BOMなし）、構造上の空白・インデント・改行なし（末尾改行なし）のコンパクト形式です。文字列内の空白や改行、必要なJSONエスケープは保持し、非ASCII文字は原則UTF-8のまま出力します。Questは従来のDecimalによる数値出力精度を維持します。スキーマ・配列順・値域は変更しません。下書き・設定・辞書・公開目録も同じ形式です。説明用サンプルと画面の直接編集欄は整形表示します。既存原本のバイト列を保持する公開収録・Quest再採番・バックアップでは再整形しません。

## 2. 編成編集：`formation.csv`

### 2.1 文字コード・列順

- **CSV形式**：13列固定、UTF-8 **BOM付き**、行末は **CRLF**。
- **1行目**：次のヘッダーを厳密に使用します。`Effect`という列名は5回繰り返されます。
- **2行目以降**：1行が1編成。少なくとも1編成必要です。

```csv
ID,Name,Description,GridID1,Effect,GridID2,Effect,GridID3,Effect,GridID4,Effect,GridID5,Effect
1,Example,Sample,1,NONE,3,BATTLE_ALL_ATKUP5,,,,,,
2,Second,,5,CB_SLASH_DEFUP10,,,,,,,,
```

実ファイルでは上記の改行がCRLFになり、先頭にBOMが付きます。

| 列 | 型・範囲 | 内容 |
|---|---|---|
| `ID` | 10進整数文字列。保存時は**行順に1,2,…** | 編成ID。GUIの並べ替え・削除・複製後に再採番します。公開前は一意なuint32（0・欠番可）を検証し、原本値を保持します |
| `Name` | 非空文字列、UTF-16コード単位で最大20 | 編成名 |
| `Description` | 文字列、UTF-16コード単位で最大256 | 説明（空文字可） |
| `GridID1`～`GridID5` | `1`～`9`、または空 | 配置マスの番号。1行につき1～5個、重複不可、昇順 |
| 各`Effect` | 効果文字列、または未使用枠で空 | 直前の`GridIDn`に対応する効果。使用するマスと対で指定 |

`GridIDn`に値がある場合、対応する`Effect`も必要です。未使用のペアは両方を空にします。

### 2.2 Effectの構造

`NONE`、または次の形式です。

```text
<対象>_<属性>_<補正1>[|<補正2>...]
```

- 対象：`BATTLE` / `CB` / `BOTH`
- 属性：`ALL` / `SLASH` / `PIERCE` / `STRIKE` / `RANGED`
- 補正：`ATKUPn`、`ATKDOWNn`、`DEFUPn`、`DEFDOWNn`、`SPDUPn`、`SPDDOWNn`、`SKILLRATEUPn`、`SKILLRATEDOWNn`、`SKILLPOWERUPn`、`SKILLPOWERDOWNn`
- `n`：0～10の整数（先頭ゼロなし）。補正は1～5個で、同じ補正種類の重複は不可。
- 例：`BATTLE_ALL_ATKUP5`、`BOTH_RANGED_ATKUP3|DEFUP2`。

**注意：** `Name` / `Description`が`=`, `+`, `-`, `@`で始まる場合、CSV式としての解釈を避けるため、出力処理が先頭に`'`を付けます。出力された文字列と入力値がこの点で異なる可能性があります。先頭の空白に続く数式開始文字も対象とし、Prefix付与後のUTF-16コード単位数を保存前に検証します。

**実装根拠：** `server/formation_csv.py`の`HEADERS`、`validate_effect()`、`normalize_formation_csv()`、`web/formation_studio.html`のID再採番処理。

## 3. クエスト編集：Quest JSON

### 3.0 クエストID・表示名（ツール専用）

QuestのIDは**`out/quest/<ID>.json`の数値ファイル名**に対応します。たとえば`101.json`はID 101です。既定の新規作成は既存IDの最大値+1を使い、ID指定の新規作成も可能です。辞書登録前の一覧ドラッグ／上下移動では1から連番に付け直します。非空のQuest遷移辞書の登録後または辞書検証不能時は一括再採番を拒否します。**Quest JSON本文のWave・敵・Drop情報は再採番によって変更しません。**

ツール画面上の任意の表示名は、ゲーム用Quest JSONとは別の以下のファイルに保存します。

`./out/.development_tool_suite/quest_titles.json`

```json
{
  "schema_version": 1,
  "titles": {
    "1": "はじまりのクエスト",
    "2": "山道のクエスト"
  }
}
```

| キー | 型 | 内容 |
|---|---|---|
| `schema_version` | 整数（`1`） | 表示名管理データの形式 |
| `titles` | オブジェクト | Quest ID（十進文字列）を表示名へ対応付ける辞書 |
| `titles.<ID>` | 文字列（最大80文字） | ツール内だけの表示名。空欄の場合は登録を削除 |

並べ替え時は表示名と復旧用下書きも新しいIDに追従します。数値ファイル名以外のJSONは再採番の対象外です。操作時には元のQuest JSONを別フォルダーへバックアップします。クエストIDの外部参照は自動変換しません。

**Quest JSONに`name`や`title`等の表示名を埋め込むことは禁止です。** トップレベルで許可されるのは`enemy_status`と`waveN`のみです。


### 3.1 トップレベルと`enemy_status`

```json
{
  "clear_rewards": [{"item_id": 301, "count": 2}],
  "enemy_status": {
    "9001": {"attribute": 0, "hp": 1200, "attack": 320, "defense": 180,
             "speed": 10, "skill1": 11, "skill2": 12, "gold": 150, "objecttype": 0, "animationeffect": 5},
    "9002": {"attribute": 1, "hp": 600, "attack": 200, "defense": 110,
             "speed": 18, "skill1": 13, "skill2": 14, "gold": 90, "objecttype": 0, "animationeffect": 0}
  },
  "wave1": {
    "placement": {
      "mode": "fixed",
      "slots": {
        "1": {
          "id": 9001,
          "multi": [2],
          "bosstype": 0,
          "drop": {
            "301": {"probability": 0.5, "count": 1}
          }
        }
      }
    }
  },
  "wave2": {
    "placement": {
      "mode": "auto",
      "min_count": 2,
      "max_count": 3,
      "candidates": [
        {"id": 9002, "drop": {"301": {"probability": 1, "count": 1}}, "bosstype": 2}
      ]
    }
  }
}
```

- `clear_rewards` は必須配列です。明細は `item_id`（1～4294967295、Offline Item Masterに実在）と `count`（1～9007199254740991）の整数2キーのみ。報酬なしは `[]`。重複Item IDと配列順を保持し、初回クリア時のみ付与します。クリア履歴は出力しません。
- `enemy_status`は**必須**のオブジェクトです。キーは敵IDを表す正規の10進文字列（`"9001"`など）です。
- `enemy_status.<敵ID>`はステータスの辞書で、**属性・HP・攻撃・防御・速度・スキル1・スキル2・Gold・objecttype・animationeffectの10項目がすべて必須**です。Goldは敵1体あたりの数で、0～4,294,967,295の整数に制限しています（ツールの検証規則）。
- `attribute`・`hp`・`attack`・`defense`・`speed`・`skill1`・`skill2`・`gold`・`objecttype`・`animationeffect`のみ許可します。欠落・余剰キーは保存エラーです。objecttypeは0～2の整数、animationeffectはi32整数です。Quest JSONの全項目でnullを拒否します。属性は`斬=0`、`突=1`、`打=2`、`遠=3`の整数で保存します。スキルは非空文字列または非負整数を許可し、HP・攻撃・防御は有限・非負の数値を要求します。速度は`SS9=0`～`F-=32`までの整数レベルのみ許可します。UIでは同梱`character.md`の33段階を表示します（数値0～8はSS9～SS1、9～32はSS/S/A/B/C/D/E/F各ランクの+、無印、-の順）。対応表はアプリ内蔵です。 取込・保存・公開時に値を反転しません。
- 同じ敵IDが複数Wave・複数マスに出現しても、ステータスとGoldは`enemy_status`の同じ1件を参照します。Wave内の各敵にはステータスやGoldを複製しません。
- `wave1`が必須で、最低1つのWaveが必要です。Waveキーは`wave1`、`wave2`…の形式です。
- 各Waveの直下には`placement`のみを持ちます。Wave番号の欠番はエラーです。
- 配置した敵のIDに対応する`enemy_status`がない場合、保存を拒否します。
- Questの表示名は`enemy_status`にも入れません。ツール専用`quest_titles.json`で管理します。

**GUI操作：** 敵を選択すると1体あたりGoldを直接変更できます。「ステータス編集」で固定10項目をすべて入力し、「敵ステータス」で全敵IDを一覧管理します。新しく敵を配置したときは未入力の定義を作成し、固定10項目を入力するまで保存できません。

### 3.2 `placement.mode = "fixed"`

| JSONパス | 型 | 内容 |
|---|---|---|
| `waveN.placement.mode` | 文字列`"fixed"` | マスを明示指定する方式 |
| `waveN.placement.slots` | オブジェクト | キーは`"1"`～`"9"`、1～9エントリ |
| `slots[slot].id` | 整数 0～4,294,967,295 | `enemy_status`の敵IDへの参照 |
| `slots[slot].multi` | 整数配列（最大8要素） | 同じ敵が追加占有するマス番号。基本マス・他の敵との重複不可 |
| `slots[slot].drop` | オブジェクト | ドロップ候補。bosstype=0では空も可 |
| `slots[slot].bosstype` | 整数0～3 | 必須。主配置個体の表示種別・ドロップ枠 |

`slots`のマス番号・`multi`のマス番号は1～9です。マスの配置と占有判定には重複が認められません。

### 3.3 `placement.mode = "auto"`

| JSONパス | 型 | 内容 |
|---|---|---|
| `waveN.placement.mode` | 文字列`"auto"` | 自動配置方式 |
| `min_count` | 整数 1～9 | 最小出現数 |
| `max_count` | 整数 1～9 | 最大出現数。`min_count <= max_count` |
| `candidates` | 空でない配列 | 敵候補（`{"id": <整数>, "drop": {...}, "bosstype": <整数0～3>}`）。`id`は`enemy_status`を参照 |

各候補にはbosstypeが必須です。同一IDでも候補Index単位で異なる値を保持し、配列順・重複候補は維持します。`auto`の候補には`multi`や固定マス番号を付けません。自動配置の抽選方式・座標決定を、このJSONが確定するわけではありません。

### 3.4 Dropオブジェクト

```json
"drop": {
  "301": {"probability": 0.25, "count": 2},
  "302": {"probability": 1, "count": 1}
}
```

| キー | 型・制約 | 意味 |
|---|---|---|
| `"301"` | Item IDを表す10進文字列（1～4294967295、先頭ゼロ不可） | ドロップ対象アイテム |
| `probability` | JSON数値、0～1、有限のfloat32へ変換可能 | 抽選重み（`1`は重み1、通常敵では合計1未満の不足分がドロップなし） |
| `count` | 1～9007199254740991の正確なJSON整数 | ドロップ数 |

保存時はWave、`slots`、DropのItem IDを数値順に整列し、`multi`も昇順にします。確率にはDecimalを用いたシリアライズ処理があり、整数パーセント表示への丸めは行いません。

**検証補足：** Waveは1から欠番なしです。各bosstype>=1の固定配置・自動候補は正の重みが必須です。通常敵は空・全0可です。候補明細4件超・同一EnemyIDの自動候補重複を許容します。実際の敵1体につき最大1件の重み付き抽選と全Waveで確定したボス数Bに基づくボス枠min(4,B)・通常枠4-min(4,B)はRuntimeの処理です。初回クリア報酬は4枠に含めません。

**実装根拠：** `engines/quest/quest_core.py`の`_validate_enemy_status()`、`validate_quest()`、`_validate_fixed()`、`_validate_auto()`、`_validate_drops()`、`serialize_quest()`、`tests/fixtures/quest/101.json`。

## 4. シーン編集：Scene v2 JSON

### 4.1 トップレベルと配置

```json
{
  "version": 2,
  "scene": "example_scene",
  "assets": {
    "background": {},
    "bgm": {},
    "se": {},
    "ui": {
      "image": {
        "logo": {
          "file": "./assets/ui/logo.png",
          "px": -250,
          "py": 100,
          "sx": 1,
          "sy": 1,
          "rotate": 0,
          "uv": {"u0": 0, "v0": 0, "u1": 1, "v1": 1}
        }
      },
      "button": {},
      "toggle button": {},
      "window": {}
    },
    "animation": {}
  },
  "asset_order": ["ui.image.logo"],
  "critical": ["ui.image.logo"],
  "prefetch": []
}
```

| キー | 型 | 内容 |
|---|---|---|
| `version` | 整数、必ず`2` | Sceneデータのバージョン |
| `scene` | 半角英小文字で始まる英小文字・数字・`_`、最大128文字、`scene_index`不可 | ファイル名と一致するシーン名 |
| `assets.background` | オブジェクト | 背景。通常は`main`要素で画像を参照 |
| `assets.bgm` | オブジェクト | BGMの登録データ |
| `assets.se` | オブジェクト | SEの登録データ。ボタンなどからキーで参照 |
| `assets.ui.image` | オブジェクト | 通常画像。キーは要素名 |
| `assets.ui.button` | オブジェクト | 通常ボタン。状態別画像を持つ |
| `assets.ui["toggle button"]` | オブジェクト | トグルボタン。状態別画像・初期状態などを持つ |
| `assets.ui.window` | オブジェクト | スライス画像（9スライス / 左右3スライス / 上下3スライス） |
| `assets.animation` | オブジェクト | ExportJson由来のUIアニメーション |
| `asset_order` | 文字列配列（任意） | 要素の描画順・編集順。全要素の参照名と一致する必要あり |
| `critical` / `prefetch` | 文字列配列（任意） | 必須読み込み・先読み対象の参照名 |
| `scroll_groups` | オブジェクト（任意） | クリップ領域とスクロール対象 |

音声は `assets.bgm.<登録名>` / `assets.se.<登録名>` に `{ "file": "./assets/..." }` として保存します。音源の差し替えでは登録名・SE参照・`critical` / `prefetch` を保持し、名称変更時は関連参照を更新します。音源ファイル自体は変更しません。登録値はfileのみのObject、素材Pathは正規 `./assets/` 配下（予約領域不可）、形式はWAV/MP3/OGG/HCAです。イベントで追加したアセットもSE参照を照合します。BGMの登録数は制限せず同時再生1、SEは最大5です。BGMの試聴対象、BGM/SEの試聴音量、検索・ページ送り状態はJSON出力対象外です。試聴用音声の固定サイズ上限は設けません（HCAのデコード後WAVを含む）。試聴は全体をBase64でWebViewに転送するためメモリ等の実行環境に依存し、HCAデコードの45秒の時間制限は維持します。

`assets.ui.image`と`assets.ui.button`は現在のバリデーターでオブジェクトとして必須です。`assets.ui`は必須です。`assets`にはさらに未対応フィールドを含められる場合がありますが、全Widget形式の完全検証を保証するものではありません。

### 4.2 共通の座標・見た目フィールド

| キー | 型 | 意味 |
|---|---|---|
| `px`, `py` | 有限の数値 | Cocos UI座標。**画面中心(0,0)、X右正・Y上正**。基準解像度は1280×720（左上 -640,360／右下 640,-360） |
| `sx`, `sy` | 有限の数値、0.02～32 | X/Y倍率 |
| `rotate` | 有限の数値 | 回転角。**JSONはラジアン**（度ではない） |
| `flip_x`, `flip_y` | 真偽値（任意） | 表示上の左右／上下反転 |
| `file` | `"./assets/…"`形式の文字列 | 直接参照する画像またはアニメーション素材 |
| `source` | オブジェクト（任意） | plist Sprite参照。`file`の代わりに使用可能 |
| `uv` | オブジェクト（任意） | 元画像の切り出し範囲（正規化UV） |

`source`を使う場合の形式：

```json
{"source": {"type": "plist_sprite", "plist": "./assets/atlas/sprites.plist", "sprite": "head.png"}}
```

**UV数値：** `uv = {u0,v0,u1,v1}`、各値は0～1、`u0 < u1`かつ`v0 < v1`。画像左上を原点とした整数ピクセル矩形`(x,y,w,h)`から、次の式で**小数10桁に丸めて**保存します。

```text
u0 = round(x / image_width, 10)
v0 = round(y / image_height, 10)
u1 = round((x + w) / image_width, 10)
v1 = round((y + h) / image_height, 10)
```

復元時は正規化値×元画像寸法をPythonの`round()`で整数へ変換します。元画像の外側・幅や高さが0になる矩形は拒否します。


Scene編集で画像／ボタン／トグルを相互変換できる。変換は対応するWidget形式を使用する。通常ボタンの可変長は単一画像方式に戻してから種別を変換し、通常ボタンから他種別への変換では押下縮小設定を解除する。画像→ボタン／トグルは元 `file/uv` または `source` から両状態を初期化し、確定前の素材編集を許容する。ボタン↔トグルは `idle`↔`off`、`on push`↔`on` とし、SEを保持。ボタン→トグルは初期OFF・`show_scroll_group` のみ保持し遷移を解除、逆変換ではトグルのgroup/default/eventsを解除する。画像化は選択状態の素材参照を直下へ移しstate/SE/イベント/遷移等を解除する。名前・座標・倍率・回転・反転を保持、`asset_order`、`critical`、`prefetch`、`scroll_groups.members`、他のhide.targetを新しい完全修飾参照へ更新する。追加表示子の削除に伴う参照・絶対layerの修復と排他グループの修復は同じUndo/Redo操作に含まれる。等角画像を変換する際はX/Yを保持し等角設定を解除する。解除前に確認し、同名衝突時は変換を拒否する。


#### 4.2.1 アセットに紐づくテキスト（追加出力契約）

通常配置の `assets.ui.image`、`assets.ui.button`、`assets.ui["toggle button"]`、`assets.ui.window`、`assets.animation` の各要素に、任意の `texts` 配列を追加できます。埋込み `show` イベントの対応する `asset.data` にも同じ契約を適用します。ツールの専用編集画面からは通常配置に登録します。`texts` を持たない既存Sceneの構造・表示は変更しません。Sceneのversionは2のままです。

例えば、親画像またはボタンの定義に次のプロパティを追加します。

```json
{
  "texts": [
    {
      "text": "開始",
      "offset_x": 0,
      "offset_y": 0,
      "font": "./assets/fonts/ui.ttf",
      "font_size": 24,
      "color": "#FFFFFFFF"
    }
  ]
}
```

| キー | 型・制約 | 意味 |
|---|---|---|
| `text` | 文字列、2048 Unicodeコードポイント・32行以下 | 表示文字列。改行（LF）可。空白のみ、制御文字（LFを除く）および不正なサロゲートは不可 |
| `offset_x` | 有限数、±1,000,000 | 親アセットのローカル原点からのXオフセット（右正） |
| `offset_y` | 有限数、±1,000,000 | 親アセットのローカル原点からのYオフセット（上正） |
| `font` | `./assets/…` 形式の文字列 | TTF・OTF・TTCの元ファイルへの参照。TTCはindex 0。OSの代替フォントは使用しない |
| `font_size` | 整数、1～512 | 変形前のフォントサイズ（px） |
| `color` | `#RRGGBBAA` | RGBとアルファの16進表現。AA=00は透明、FFは不透明 |

各レコードは上記6項目で構成します。最大32件/親、最大4096件/Sceneです。フォントは実ファイルを選択し、読込上限は32MiBです。読込・検証・保存でフォントの実在、形式と文字描画範囲を検証します。個々の文字列の描画範囲は一辺8192px、16,777,216画素以下、文字列・フォント・サイズ・色の異なるラスタのScene合計は67,108,864画素以下です。

描画・座標規則：

- 基準点は親の `px,py`（シーン座標）です。オフセットは変形前のローカル座標で、文字の描画矩形中心を基準とします。複数行は中央揃えで、Pillowの `multiline_textbbox` に基づく矩形、行間指定は `max(1, floor(font_size / 5))` pxです。文字列は親の上に配列順で描画し、次のアセットへのレイヤー割込みは行いません。
- 親の移動、回転、X/Y倍率、通常ボタンの `press_scale` を継承します。親の左右/上下反転はオフセット方向に適用しますが、文字の字形は反転させません。スライス画像の `sx,sy` は画像の表示寸法を変えるための値なので、文字とオフセットには適用しません。
- 親の表示状態に追従します。`show_existing`・`show`、排他/独立トグル、`hide`、スクロールグループの移動とクリップを継承します。テキストの描画矩形はスクロール可能範囲にも含まれます。独立したヒット領域・レイヤー・参照IDは作らず、プレビューのボタン操作領域は従来どおりです。編集画面ではテキスト部分の選択で親を選択できます。
- 親の複製・名称変更・種別変換・削除はテキストを含めて処理します。空配列は専用編集画面の適用時に省略します。キャンセルでは保存データを変更しません。

フォントはゲーム側でも利用可能なように元のファイルを参照し、プレビュー用PNGはメモリ上だけに生成します。フォント素材は既存の10種の素材辞書への追加対象にしていません。Clientでは追加の `texts` フィールドの読込、フォント素材の配布・読込、文字組み・描画、親の変形・クリップへの追従を実装する必要があります。ツールはPillow/FreeTypeによるプレビューです。Rust側のフォント処理との字形・画素単位の一致は未検証です。提供Client Scene Schemaを変更したものではなく、ツールの追加契約です。

### 4.3 要素種類ごとの構造

**ボタン** `assets.ui.button.<name>`：

```json
{
  "px": 100, "py": -50, "sx": 1, "sy": 1, "rotate": 0,
  "state": {
    "idle": {"file": "./assets/ui/button.png", "uv": {"u0": 0, "v0": 0, "u1": 0.5, "v1": 1}},
    "on push": {"file": "./assets/ui/button.png", "uv": {"u0": 0.5, "v0": 0, "u1": 1, "v1": 1}}
  }
}
```

`state.idle`と`state["on push"]`が必須です。SEを使う場合は`se`で`assets.se`内の登録名を参照し、遷移を使う場合は`transition`を付けます。

#### 通常ボタンのシーン遷移（既存Scene v2契約）

通常遷移は `"transition":{"mode":"normal","scene":"home"}`、条件付き遷移は `"transition":{"mode":"conditional","routes":[{"condition":"ready","scene":"home"}]}` とします。遷移なしは `transition` 自体を省略します。通常遷移のキーは `mode`/`scene`、条件付き遷移は `mode`/`routes` のみです。`scene` は有効なシーン名（小文字英字で始まる英小文字・数字・`_`、1〜128文字、予約名を除く）で、パスや拡張子は含めません。`routes` は1〜64件、条件名は英字と `_` のみ1〜128文字、重複不可、配列順を維持します。条件評価式は出力しません。

詳細設定の専用編集、右クリック、動作とイベント、既存背景ボタンの設定から編集できます。候補は既存ファイル一覧の `out/scene/<name>.json` の正規名から取得し、未作成Scene名も手入力できます。候補一覧は既存のファイル一覧上限に従い、参照先ファイルの実在は保存の必須条件ではありません。Client側の条件登録と遷移先の存在は別工程で確認します。専用編集は `transition` のみ更新し、他のボタン属性を維持します。既存のSchemaに変更はありません。契約の根拠は提供Client仕様 `design/client/scene_json_schema.md` §6 および `design/client/scene_transition.md` です。

#### 通常ボタンの追加外観契約（Scene v2）

この節は開発ツールの新規出力契約です。提供されたClient正本 `design/client/scene_json_schema.md` §3.2、`design/client/scene_json_schema.json` の `buttonAsset` は従来の状態画像のみを許容しており、`additionalProperties: false` のため本拡張にはClient側更新が必要です。旧形式のボタンには新キーを付けず、他のWidgetのスキーマも変更しません。

```json
{
  "px": 100, "py": -50, "sx": 1, "sy": 1, "rotate": 0,
  "repeat_width": 240,
  "press_scale": 0.9,
  "state": {
    "idle": {
      "file": "./assets/ui/edge.png", "uv": {"u0": 0, "v0": 0, "u1": 1, "v1": 1},
      "repeat": {"file": "./assets/ui/tile.png", "uv": {"u0": 0, "v0": 0, "u1": 1, "v1": 1}}
    },
    "on push": {
      "file": "./assets/ui/edge.png", "uv": {"u0": 0, "v0": 0, "u1": 1, "v1": 1},
      "repeat": {"file": "./assets/ui/tile.png", "uv": {"u0": 0, "v0": 0, "u1": 1, "v1": 1}}
    }
  }
}
```

| 項目 | 意味・制約 |
|---|---|
| `repeat_width` | 任意。存在時は端画像を含む横方向の基本幅W（整数1～8192px）。両状態で共通。省略時は旧単一画像方式 |
| `state.*.repeat` | `repeat_width`がある場合に両状態で必須。反復部品の`file/uv`又は`source`。端部品は各状態の直下の`file/uv`又は`source`。幅設定なしの場合は`repeat`を禁止 |
| `state.*.edge_layout` | 可変長状態の任意項目。省略または `{"mode":"left"}` は左端のみ（旧形式）、`{"mode":"right"}` は右端のみ、`{"mode":"both","left":L,"right":R}` は横並び両端収録（旧方式、L/Rは1～8192の整数）、`{"mode":"separate","right":<素材参照>}` は別UV／独立素材方式。`repeat_width`なしでは禁止 |
| `press_scale` | 任意。有限数0.02～1（真偽値不可）。存在時に`idle`全体を縮小する。省略時は従来の`on push`切替。編集時の初期値0.9 |

各部品は独立して通常画像、UV切り出し、plist Spriteを利用できます。通常画像でUV省略はツール上では全画像を意味し、UIでの保存は全範囲の正規化UVを明示します。plistは既存`source.type=plist_sprite`契約を維持します。参照は元の`./assets/`に限定し、生成素材やパス逸脱は拒否します。両状態を保持・検証するので押下表現を戻せます。縮小のみ必要な場合は押下前の素材一式を押下中へコピーできます。

**端画像の収録方式:** `edge_layout`は押下前・押下中で独立に設定できます。端画像をUV切り出し／plist Sprite復元した後の幅をEとし、`left`方式（省略時も同じ）では左端に画像全体、右端にその左右反転を使います。`right`方式では右端に画像全体、左端にその左右反転を使います。両方式ともL=R=Eです。`both`方式ではL/Rを個別に指定し、L+R≤Eを満たす必要があります。左端は半開区間[0,L)、右端は[E−R,E)を原方向のまま使用し、中央の未選択領域は描画しません。`separate`方式では状態直下の素材を左端、`edge_layout.right`の独立した`file/uv`又は`source`を右端に使用します。同一ファイル内で上下や離れた領域をそれぞれUV指定することも別ファイルを選ぶこともできます。L/Rはそれぞれ解決後の実幅で、左右反転・再分割は行いません。旧横並び方式の均等分割ボタンはL=floor(E/2)、R=E−Lとし、奇数幅では右を1px広くします。保存時、既定の`left`方式は`edge_layout`を省略します。 編集UIでは新規のボタンに旧`both`方式を提示せず、既存の`both`を含むボタンでのみ旧方式の選択・幅編集を提供します。`separate`では幅入力欄を表示せず、左端・右端・中央の独立素材を検証します。素材一式のコピーには収録方式・幅・独立右端の素材参照とUVも含みます。単一画像に戻すと`repeat`と`edge_layout`を除去し、状態直下の素材参照（別UV方式では左端）を残します。

旧横並び画像の例（端画像の選択幅が30px以上の場合）：`"edge_layout":{"mode":"both","left":12,"right":18}`。

別UV方式の状態例（仮の32×32pxアトラス、左5×8px・右7×8px、横幅は別途指定）：

```json
{"file":"./assets/ui/caps.png","uv":{"u0":0.0625,"v0":0.09375,"u1":0.21875,"v1":0.34375},"edge_layout":{"mode":"separate","right":{"file":"./assets/ui/caps.png","uv":{"u0":0.34375,"v0":0.625,"u1":0.5625,"v1":0.875}}},"repeat":{"file":"./assets/ui/tile.png"}}
```

**描画:** 端画像の高さをH、反復素材の幅をTとします。中間幅M=W−L−Rは1以上、右端・反復画像の高さはHと一致させます。中央の左から座標i（0≤i<M）の画素は反復画像のx=i mod Tから取得します。端部の幅・高さ・中央のピクセルを拡縮せず、最後の反復を必要な幅に切り出します。RGBAをそのまま合成し、全体のサイズはW×H（高さ8192以下、総画素数16,777,216以下）。保存対象は素材参照と数値のみで、合成PNGはプレビュー内部に限定します。`sx/sy`、回転、反転を完成画像に従来どおり適用し、通常時の中心は`px/py`です。

**押下:** `press_scale`がある場合は、押下前の合成又は単一画像のまま、描画用の`sx/sy`に同じ係数を乗じます。原本の`sx/sy`やHit Testの幾何は変更しません。押下の確定と見た目は分離し、解放・取消で復元します。領域外への移動は不可逆な取消です（提供Client仕様 `design/client/scene_asset_manifest.md`「通常ButtonのPointer状態機械」に準拠）。画像切替の場合は従来どおり`on push`を使用します。 縮小方式の編集UIは通常状態だけを編集対象にし、適用時に通常状態の素材参照（`file/uv/source/repeat/edge_layout`）を `on push` へコピーすることで、両状態を必須とする従来の出力契約を維持します。ダイアログ内の切替では押下中のドラフトを保持し、縮小方式で適用した後は通常状態と同じ素材参照が保存されます。可変長と押下縮小は独立で、組み合わせ可能です。トグル・背景ボタンには適用しません。

**Client接続:** `buttonAsset`に`repeat_width`と`press_scale`を追加し、`repeat_width`がある場合に両状態を反復状態スキーマへ切り替えます。反復状態の`edge_layout`を許容し、上記の収録方式と寸法検証を追加します。ない場合は旧`imageState`をそのまま使用します。素材依存関係・critical/prefetchでは`state.*`直下だけでなく各`state.*.repeat`および別UV方式の`state.*.edge_layout.right`の`file`またはplistと必要なテクスチャを解決する必要があります。通常時のHit Testには合成幅と高さを使い、押下縮小では押下前のHit Testを維持します。イベント追加の通常ボタンにも同じ参照・描画規則を適用します。既存Sceneの名称、参照名、イベント、遷移、Quest辞書キー、保存パスは変更しません。Clientのソースコードは提供されていないため、このツールでRuntime実装や配布用Manifest生成器の更新は行っていません。

**トグル** `assets.ui["toggle button"].<name>`：`state.off`と`state.on`が必須です。`default`は初期状態（通常`off`/`on`）、`group`は排他グループ名、`events`は発火イベントの配列です。

- 独立トグルは `group` を省略し、各トグルが個別にON/OFFとなります。
- 排他トグルは同じ非空の `group` 名を持つ通常配置トグルが2個以上で構成され、`default: "on"` はグループ内で正確に1個です。選択を切り替えると同じグループの他要素がOFFになり、選択中の再クリックでもONを維持します。
- 既存トグルのグループ化・参加・離脱は `group` と `default` だけを更新します。離脱による残存グループの初期ON補正、残り1個の場合のグループ解除はツール側で行います。独立へ戻すトグルは現在の保存上の初期状態を保持します。Scene v2の出力形式・検証規則は変更しません。


**スライス画像** `assets.ui.window.<name>`：

```json
{
  "file": "./assets/ui/panel.png",
  "px": 0, "py": 0,
  "size": {"width": 320, "height": 160},
  "slice": {"left": 8, "right": 8, "top": 8, "bottom": 8},
  "fill": "stretch",
  "alpha": "source"
}
```

`size`は基本表示サイズ、`slice`は元画像における左右上下の分割幅、`fill`は`stretch`（可変方向を伸長）または`repeat`（可変方向を原寸で繰り返し、端数を切り取る）です。`slice_mode`は任意で、`nine`（既定、9スライス）、`horizontal`（左右3スライス）、`vertical`（上下3スライス）を取ります。`horizontal`では`top`/`bottom`を0、`vertical`では`left`/`right`を0にします。新規配置時は`repeat`・`nine`を初期値とします。実際の描画寸法は`round(size.width * sx)`と`round(size.height * sy)`（Pythonの偶数丸め）です。倍率を適用した寸法でスライス画像を再描画し、9スライスでは四隅と枠の厚さ、左右3スライスでは左右端の幅、上下3スライスでは上下端の高さを元画像の整数ピクセル寸法として維持します。描画済み画像に倍率を二重適用しません。元画像・基本サイズ・倍率適用後の各領域で可変方向の中央1px以上を確保します。既存の`fill`指定とJSON構造は維持し、従来の9スライスデータは`slice_mode`省略時にそのまま解釈します。編集で9スライスを確定する際はこのキーを省略します。Client側で3スライスを使用するには`slice_mode`の解釈・描画対応が必要です。

通常画像からの変換では `assets.ui.image.<name>` を `assets.ui.window.<name>` に移し、`file/uv`・名前・座標・倍率・回転・反転を保持します。初期`size`はUV切り出し後の元寸法（各辺8192px上限）、`slice`は元寸法の1/5を基準に中央領域を確保できる範囲で初期化し、`fill="repeat"`・`alpha="source"`（分割方式の初期値は9スライス。片方向の寸法が3px未満なら対応する3スライスを初期選択） とします。分割線・完成プレビューで9スライス / 左右3スライス / 上下3スライスを切り替えながら調整し、既存の寸法検証を通過してから確定します。元画像、基本サイズ、倍率適用後の中央領域は可変方向で各1px以上必須です。`asset_order`、`critical`、`prefetch`、`scroll_groups.members`、`hide.target` は新しい参照へ更新します。等角設定は確認の上で解除し、X/Yは保持します。同名衝突とplist直接参照は変換不可、キャンセルでは変更せず、Undo/Redoは変換全体を1操作として扱います。生成画像は追加しません。

**アニメーション** `assets.animation.<name>`：`file`等の素材参照と`key`（Motion名）を持ち、必要に応じて位置・倍率・回転を設定します。アニメーションのフレーム列そのものをScene JSONへ複製するものではありません。

### 4.4 レイヤー順・参照ID

`asset_order`、`critical`、`prefetch`等は、次のような参照文字列を使います。

- `ui.image.logo`
- `ui.button.start`
- `ui.toggle button.switch`
- `ui.window.frame`
- `animation.title_intro`

`asset_order`がある場合、参照の重複・欠落は保存エラーになります。`critical` / `prefetch`は存在しない参照や重複を許可しません。

### 4.5 スクロールグループ・イベント・遷移

```json
"scroll_groups": {
  "menu": {
    "px": 0, "py": 0, "width": 500, "height": 320,
    "scroll_x": false, "scroll_y": true,
    "members": ["ui.image.logo"]
  }
}
```

グループは`px`,`py`,`width`,`height`,`scroll_x`,`scroll_y`,`members`の**7項目**から構成します。`members`には通常配置要素に加え、トグルの `show.asset` に埋め込まれた追加表示アセットの完全修飾参照（例：`ui.button.stage`）も列挙できます。通常配置と追加表示（最大8階層）を先に索引化し、親トグルのON/OFFにかかわらず参照の存在を検証します。参照名の重複、存在しない参照、同じ要素の複数グループ所属はエラーです。追加表示要素は通常配置や `asset_order` に重複登録しません。 編集キャンバスの「スクロール枠を移動」をONにして枠の「移動: グループ名」ラベルをドラッグすると、中心 `px` / `py` のみ変更します。幅・高さ・スクロール方向・所属参照・所属要素の世界座標は維持します。グリッド吸着を利用でき、ドラッグ中の座標は一時プレビューに限定し、解放で一回のUndo/Redo操作として反映します。Esc、ポインター取消、ウィンドウのフォーカス喪失で一時変更を破棄します。チェックボックスの初期値はOFFです。OFF時は枠を表示したまま移動ラベル・枠のドラッグ判定を無効化し、操作中にOFFへ切り替えた場合は移動を取り消します。設定は編集セッション内に限定しJSONに保存しません。既存の数値設定と出力契約は不変です。

`assets.ui.button.<name>.events`およびトグルのイベント要素例：

```json
{"type": "show_scroll_group", "group": "menu"}
```

対応イベント型は`show_scroll_group`、`hide_scroll_group`、`toggle_scroll_group`、`hide`（`target`参照）、`show`（`asset`オブジェクト）、`show_existing`（`target`参照）です。イベントごとに使えるWidget種類や参照制約があります。

**既存アセットの追加表示（Scene v2拡張）**：

```json
{"type": "show_existing", "target": "ui.image.panel"}
```

- トグル（独立・排他）のみ登録可。イベントは `type` と `target` の2項目を持ちます。対象は `assets.ui` または `assets.animation` の通常配置要素の完全修飾参照です。背景・音声・埋込み追加表示子・自分自身・欠落参照は対象外です。同一トグル内で同一対象を重複登録できません。複数トグルからの共有参照は可能です。
- 対象の定義を元の通常配置から移動・複製しません。`asset_order`、座標、状態素材、scroll_groups.members、critical/prefetch、Questボタンの識別名などを維持します。
- 登録元の全トグルのOFF時は対象を非表示にします。初期状態も含め、表示可能でONの登録元が1個以上あれば対象を表示対象にします（OR）。明示的な `hide` が優先され、対象および登録元のスクロールグループの表示制約も適用します。編集側の非表示チェックはプレビューとは独立です。
- 表示依存関係は参照されていない通常配置から到達可能なONのトグルを起点として解決し、埋込み `show` および `show_existing` の連鎖にも適用します。循環のみで外部から到達できない対象は非表示です。既存の `hide` は従来どおり構造上の表示集合・ON状態から判定し、スクロール表示制約より前に評価します。
- 最後の登録を解除した配置は通常の表示条件に戻ります。名前変更・種別変換に参照が追従し、対象の削除ではイベントを解除します。
- **Client側の対応が必要です。** 旧 `show`（埋込みアセット追加）の出力・意味は変更しません。Sceneのversionは2のままですが、新イベントを含むJSONは旧Clientのイベントスキーマをそのままでは通過しない可能性があります。RustのClient側で新イベントの検証・現在トグル状態からの表示集合計算・Hit Testへの反映を追加してください。Clientのソースコードは今回の提供範囲外です。


**シーン遷移**はボタンや背景ボタンに設定できます。

```json
{"mode": "normal", "scene": "next_scene"}
```

```json
{"mode": "conditional", "routes": [
  {"condition": "is_complete", "scene": "ending"}
]}
```

**注意：** これは編集データの構造です。ツール内プレビューで実際のゲーム遷移やスクリプト条件を評価するものではありません。

**実装根拠：** `web/app.js`の新規Scene、`web/scene_editor.js`の各Widget生成・保存、`server/bridge.py`の`validate_scene()`、`server/scene_features.py`、`server/scene_uv.py`、`tests/test_scene_studio.py`。

## 5. モーション調整：編集用プロジェクト

既定名：`./out/battle_motion_project.bmtproj.json`

### 5.1 トップレベル

| キー | 型・初期値 | 内容 |
|---|---|---|
| `schema_version` | 整数 `1` | データ形式のバージョン |
| `kind` | `"battle_motion_timing_project"` | 編集プロジェクトを示す識別子 |
| `timebase.ticks_per_second` | 整数 `60` | 60tick/秒、時刻は整数tickで管理 |
| `base_presets` | オブジェクト | 通常・特殊攻撃など、共通演出設定 |
| `character_overrides` | オブジェクト | 特殊キャラクターだけの差分設定 |
| `assets` | オブジェクト | 編集用素材情報（参照・解析情報） |
| `actors` | 配列 | プレビュー用キャラクター |
| `sequences` / `markers` | 配列 | **保存時は空配列**。編集中の派生プレビューを出力しない |
| `stage_layout` | オブジェクト | Stageの画面座標・根拠状態 |
| `source_evidence` | オブジェクト | 調整根拠や採用メモ |
| `editor` | オブジェクト | 編集UI設定、対象Preset・Character IDなど |

### 5.2 Base Preset

```json
"base_presets": {
  "normal_attack": {
    "id": "preset_normal_attack",
    "action": "normal_attack",
    "start_tick": 0,
    "stages": ["attack_in", "attack", "attack_out"],
    "stage_ids": ["stage_a", "stage_b", "stage_c"],
    "wait_after_ticks": [0, 5, 0],
    "movement_after": [null, null, null],
    "loop_ends": {},
    "approved": false,
    "markers": []
  }
}
```

`normal_attack`の3段階順序は`attack_in → attack → attack_out`、`special_attack`は`attack_in → attack2 → attack_out`です。独自順序は`action: "custom_sequence"`のPresetで扱います。`stage_ids`はMotion名とは別の固有識別子で、並べ替え後も相対イベントの参照先を保つために使われます。

| キー | 型 | 意味 |
|---|---|---|
| `id` | 文字列 | Preset／SequenceのID |
| `action` | 文字列 | `normal_attack` / `special_attack` / `custom_sequence` |
| `start_tick` | 非負整数 | 共通時間軸上の開始Tick |
| `stages` | Motion名の配列 | 再生する順序。長さは1～64 |
| `stage_ids` | 文字列配列 | `stages`と同数。重複不可 |
| `wait_after_ticks` | 非負整数配列 | 各Motion後の待機tick。末尾は0 |
| `movement_after` | `null`または移動設定の配列 | 各Motionに対応。末尾は`null` |
| `loop_ends` | オブジェクト | ループMotionの終了tick数をStageの**0始まりのIndex文字列**で指定 |
| `approved` | 真偽値 | 利用者が内容を採用したか |
| `markers` | イベント配列 | Motionの開始／終了を基準とする表示イベント |

**移動設定**の例：

```json
{
  "target": [480, 260],
  "speed_px_per_tick": 3.5,
  "start_on": "motion_start"
}
```

`target`は画面上のピクセルX/Y、`speed_px_per_tick`は正の数値、`start_on`は`motion_start`（同時移動）または`motion_end`（終了後移動、省略時の既定）です。次Motionは移動完了とMotion終了の両条件成立後、さらに`wait_after_ticks`分だけ待って開始します。元キャラクターのMotion長はPresetに固定せず、読み込んだ素材から取得します。

### 5.3 イベントMarker

```json
{
  "id": "marker_example",
  "type": "voice_request",
  "track": "voice_request",
  "label": "Attack voice",
  "target_role": "attacker",
  "when": {
    "anchor": "stage_start",
    "sequence_id": "preset_normal_attack",
    "stage_id": "stage_b",
    "stage_index": 1,
    "offset_ticks": 5
  },
  "settings": {"voice_identifier": "voice_01"},
  "evidence_status": "unverified",
  "approved": false,
  "note": "説明用の仮値"
}
```

| キー | 型 | 内容 |
|---|---|---|
| `id` | 文字列 | イベント固有ID |
| `type` | 文字列 | `hit_visual`、`damage_number`、`reaction_motion`、`voice_request`、`se_request`、`cutin_show`等 |
| `track` / `label` | 文字列 | エディタ上のトラック・表示名 |
| `target_role` | `"attacker"`または`"defender"` | キャラクターIDではなく演出中の役割 |
| `when.anchor` | `"stage_start"` / `"stage_end"` | 参照Motionの開始／終了 |
| `when.sequence_id` | 文字列 | Presetの`id`を参照 |
| `when.stage_id` | 文字列 | `stage_ids`の1項目を参照 |
| `when.stage_index` | 非負整数 | 0始まりのStage位置（並べ替え後に再計算） |
| `when.offset_ticks` | 整数（負値可） | Motion境界からの相対tick |
| `settings` | オブジェクト | イベント固有設定。Voice/SEは`voice_identifier`、被弾は`motion` |
| `evidence_status` | 文字列 | `unverified` / `provisional` / `observed` / `adopted` |
| `approved` | 真偽値 | 採用状態（`evidence_status`とは別） |
| `note` | 文字列（任意） | 編集者のメモ。Client出力時は除去 |

**時刻計算**：`イベントtick = 対象Stageの開始または終了tick + offset_ticks`。設定済みの待機や移動により前段の長さが変わると、実際の発火tickも更新されます。Voice/SEの音声番号や選択条件を自動推定するものではありません。

### 5.4 キャラクター別Override

```json
"character_overrides": {
  "character_001": {
    "normal_attack": {
      "motion_override": {
        "wait_after_ticks": [0, 8, 0]
      },
      "event_overrides": {
        "marker_example": {
          "when": {"offset_ticks": 8}
        }
      },
      "added_events": []
    }
  }
}
```

- 最初のキー：Character ID。英数字始まり、英数字と`_`・`-`・`.`・`:`を用いる最大96文字の形式。
- 次のキー：共通Presetのキー（例：`normal_attack`）。
- `motion_override`：変更したMotion構成・順序・待機・移動・承認状態等の**差分フィールド**。
- `event_overrides`：共通Marker IDから、変更部分のみのJSON Merge Patchへ対応付けます。値`null`は継承Markerの削除を意味します。
- `added_events`：個別キャラクターだけの新規Marker。

**重要：** Overrideに指定しなかったフィールドは共通Presetの更新を継承します。Motionの並べ替えでは、対応する`stage_ids`とイベント参照の整合性が必要です。

### 5.5 Stageの座標

`stage_layout`は`status`（`unverified` / `observed` / `adopted`など）、`parameters`、`note`から構成します。`parameters`の主要フィールド：

| キー | 型 | 内容 |
|---|---|---|
| `ally_origin` / `enemy_origin` | `[x,y]` | 味方／敵の基準点 |
| `basis_x` / `basis_y` | `[dx,dy]` | 3×3配置の投影ベクトル |
| `foot_anchor` | `[x,y]` | 画像の足元アンカー |
| `global_scale` | 数値 | Stage倍率 |
| `viewport_size` | `[width,height]` | 画面解像度（ピクセル） |

これらは**元ゲームから確定した値ではなく、編集用の設定値**です。

## 6. モーション調整：Client向けJSON

既定名：`./out/battle_motion_timing.json`

```json
{
  "schema_version": 1,
  "kind": "battle_motion_timing_preset_export",
  "timebase": {"ticks_per_second": 60},
  "base_presets": {"normal_attack": {"...": "上記Base Presetの構造"}},
  "character_overrides": {},
  "source_evidence": {"notes": "採用根拠を記録"}
}
```

上記は**構造説明用の省略例**です。文字列`"..."`を含む例は実際の書出し可能なJSONではありません。

**編集用との差：**

- `kind`が`battle_motion_timing_preset_export`に変わります。
- `assets`、`actors`、`sequences`、`markers`（一時プレビュー）、`editor`は含まれません。
- 承認済みの`base_presets`・`character_overrides`・`source_evidence`を含みます。
- `stage_layout`は`status`が`observed`または`adopted`の場合だけ含みます。
- `annotation` Markerは除去します。`note`や`settings.preview_number`は出力から除きます。
- 全Base Presetの承認、非Annotationイベントの承認および根拠状態を検証してから出力します。

**重要：** これはClientとの結線に利用するためのデータであり、ゲームRuntime側で実際に読み込むAdapterの実装は同梱されていません。

**実装根拠：** `engines/motion/core.py`の`new_project()`、`engines/motion/presets.py`の`effective_preset()`、`project_for_storage()`、`validate_library()`、`export_library()`、`server/native_bridge.py`のMotion保存・書き出し。

## 7. アセット辞書：`assets_dict.json`

### 7.1 出力先・拡張子

`./out/dict/<extension>/assets_dict.json`

対象の`<extension>`は次の10種類（ディレクトリ名は小文字）です。

`css`、`exportjson`、`hca`、`html`、`jpg`、`js`、`json`、`plist`、`png`、`usm`

`.ExportJson`などのファイル拡張子は大文字・小文字を区別せず集計します。各辞書は**その拡張子だけ**を含み、キーは**ファイル名（ディレクトリなし）**です。参照パスは`./assets/`からの相対パスで、`assets/`自体は含みません。

全10種類の配布辞書では、拡張子を除く元名をASCII英数字・`_().-`・半角空白に限定し、ASCII大小文字を無視したキーの表記衝突を拒否します。原表記が完全一致する同名ファイルのHash別グループ化は維持します。正規相対Pathのみを許容し、`.versions/` 等の予約領域を拒否します。

### 7.2 同名ファイルが1つの場合

```json
{
  "hero.png": {
    "path": "characters/hero.png",
    "paths": {}
  }
}
```

`path`は文字列、`paths`は空オブジェクトです。**単一ファイルの場合SHA-256は格納されません。**

### 7.3 同じファイル名が複数ある場合

```json
{
  "hero.png": {
    "path": "",
    "paths": {
      "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa": [
        "characters/left/hero.png"
      ],
      "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb": [
        "characters/right/hero.png"
      ]
    }
  }
}
```

`aaaaaaaa…`や`bbbbbbbb…`は**形式説明用の仮ハッシュ**です。実際には各素材のSHA-256（64桁小文字16進数）を記録します。

| キー | 型 | 内容 |
|---|---|---|
| `<ファイル名>` | 文字列キー | 例：`hero.png`。同じ拡張子・同じファイル名をまとめます |
| `path` | 文字列 | ファイル名が一意なら相対パス。同名が複数なら空文字 |
| `paths` | オブジェクト | SHA-256文字列→**相対パス配列**。同名ファイルが複数の場合に使用 |

同名で**内容も同一**の場合は、同じハッシュキーの配列に複数パスが入ります。対象が0件なら`{}`です。

ソース内のシンボリックリンクは除外します。辞書生成前には変更予定を確認し、書き込み時は既存ファイルのハッシュを照合してから原子的に置き換えます。

**実装根拠：** `server/asset_dictionary.py`の`EXTENSIONS`、`collect()`、`compile_outputs()`、`generate()`。

## 8. 補助ファイル：自動保存・バックアップ

これらは**正式成果物ではありません**。

| ファイル | 生成条件 | 構造・注意 |
|---|---|---|
| `./out/.development_tool_suite/drafts/quest_<hash>.draft.json` | Quest編集中の下書き | `draft_version`、`tool`、`source_path`、`source_sha256`、`saved_at`、`data` |
| `./out/.development_tool_suite/drafts/scene_<hash>.draft.json` | Scene編集中の下書き | 同上。`data`に編集中のScene JSONを格納 |
| `./out/.development_tool_suite/formation_state.json` | 編成編集の自動保存 | `version`、`formations`、`activeId`、`selectedGrid`等のUI用状態 |
| `./out/.development_tool_suite/quest_random_presets.json` | ランダム生成プリセットの登録・更新・名称変更・削除 | `version: 1`、`presets`（`name` と `conditions` の配列）。Quest JSONとは分離 |
| `./out/.development_tool_suite/ui_preferences.json` | 画面切替状態の保存 | `{"last_tool": "motion"}`など |
| `<正式ファイル名>.<日時>.<連番>.bak` | 既存ファイルの更新時 | 元の内容のバックアップ。元ファイルと同じディレクトリへ生成 |

クエスト生成プリセットの `conditions` は `wave_count`、`mode`、`min_count`、`max_count`、`enemy_ids`、`ranges`、`slots`、`attributes`、`drop_rules`、`drop_count`、任意の `item_master_path`、`objecttype`、`animationeffect`、`bosstype` で構成します。分類は生成前に必須の明示値、表示値は整数のみ、未解決は0です。未分類のプリセットは生成前に分類を設定します。旧プリセットの表示値nullは受理しません。`drop_rules` の各要素は `item_id`、`probability_percent`（最小・最大）、`count`（最小・最大）を持ちます。確率は0.01%刻みです。空の `enemy_ids` は全素材からの抽選、空の `drop_rules` はDrop候補なしを表します。`quest_count`、`seed`、出力方式は含めません。名前は一意で1～80文字、最大100件、2MiBまでです。保存時は生成条件の数値・構造を検証し、素材IDとCSVの実在性は生成プレビュー・実行時に検証します。適用範囲は全条件・敵候補と分類（enemy_ids、objecttype、animationeffect）のみ・Drop（枠数、候補、CSV）で、対象欄を置換します。専用管理画面から登録・編集・複製・名称変更・削除できます。複製は明示的な保存までは新規下書きです。名称変更は更新APIの任意の `new_name` で指定し、同名を拒否したうえで条件と同時に保存します。プリセットのバージョン1形式を維持し、Quest JSONは統合後の形式で出力します。実装根拠：`server/quest_random_presets.py`、`server/quest_random.py`。

下書きの`<hash>`は**保存先の相対パス文字列のSHA-256先頭20文字**です。素材のハッシュではありません。下書きの`source_sha256`は編集元ファイルの変更検出に使用します。

Questの確率・配置情報、SceneのUV・レイヤー情報などは、**正式保存時のバリデーションと元ファイルのSHA-256整合性チェックを通してから反映**されます。

## 9. 保存・参照に共通する注意事項

1. **素材の参照元と正式な出力先は異なります。** Scene内の`file`は原則`./assets/…`ですが、Sceneファイル自体は`./out/scene/…`に保存します。
2. **JSON内の番号は文字列キーと整数値を区別します。** Questの`slots`やDropのItem IDは文字列キー、敵IDや`count`は数値です。
3. **Motionの時間は整数tickです。** 秒数を浮動小数点で加算して保存しません。キャラクターごとのMotion長は素材から計算します。
4. **SceneのUVは正規化値、回転はラジアンです。** UI上のピクセル座標・度数表示とは区別します。
5. **編成CSVのIDは現在の行順に依存します。** 並べ替えるとIDも変わるため、別ファイルがID参照する場合は再確認が必要です。
6. **古いデータ形式の互換変換は機能ごとに異なります。** Scene v1→v2変換などの対応を除き、現行バリデーターで形式を検証します。
7. **未知フィールドの扱いはツールで異なります。** Questは厳格なキー構造、Sceneは未知フィールドを保持する場合がありますが、完全互換を保証するものではありません。

## 10. 実装との対応表（一次資料）

| 説明対象 | 関連する実装コード・試験 |
|---|---|
| パス・保存・バックアップ | `server/paths.py`、`server/storage.py`、`server/native_bridge.py` |
| 編成CSV | `server/formation_csv.py`、`web/formation_studio.html`、`tests/test_formation_contract.py` |
| Quest | `engines/quest/quest_core.py`、`tests/fixtures/quest/101.json`、`tests/test_native_operations.py` |
| Scene | `server/bridge.py`、`server/scene_features.py`、`server/scene_uv.py`、`web/scene_editor.js`、`tests/test_scene_studio.py` |
| アセット付属テキスト | `server/scene_text.py`、`server/paths.py`、`server/native_bridge.py`、`web/scene_editor.js`、`tests/test_scene_attached_text.py`、`tests/scene_attached_text.test.cjs` |
| Motionプロジェクト・Client出力 | `engines/motion/core.py`、`engines/motion/presets.py`、`server/native_bridge.py` |
| アセット辞書 | `server/asset_dictionary.py`、`tests/test_asset_dictionary.py` |
| 下書き・画面状態 | `server/drafts.py`、`server/native_bridge.py` |

本資料は**実装済みの出力契約を説明する文書**です。Game Runtimeへの連携、元ゲーム内の演出値、実アセットとの描画一致まで保証するものではありません。


## CSV書き出し互換性（末尾の空列）

各CSVの正式な列数・列順は本文の定義どおりです。スプレッドシートからの書き出しでヘッダーやデータ行の末尾に空列が追加されていても、余剰列がすべて空欄なら読み込み可能です。読み込みで原本は変更されません。保存時には正式な列数だけを書き出します。余剰列に値がある場合、または正式な列の名称・順序が違う場合は、列位置と値を示して拒否します。

## Quest本体の分類・表示統合と公開用ZIP

旧独立分類・表示JSONを廃止し、`out/quest/<QuestID>.json` に統合します（既承認のout直下運用）。敵定義はobjecttype（0通常敵/1 richbox/2 poorbox）とanimationeffect（i32整数）、固定主配置・自動候補はbosstype（0～3整数）を必須とします。未使用敵も検証します。固定は主配置宝箱1体以下、autoはmax_count≤1または全候補非宝箱です。多マスは同じ1体として数えます。分類不明を通常敵へ補完せず、元データの敵定義・配置を解決できる経路は現行ツールにないため分類は明示入力とします。表示値の未解決は整数0とし、nullは拒否します。元データの対応・旧独立ファイルは推測で移行・削除しません。公開目録では統合済みQuestだけをkind `quest_json` で登録し、分類の独立kindは生成しません。

`exports/<名前>.zip` の公開用CSVはName/Descriptionのヘッダーと内容を保持します。Skill・Ability・Tacticsは空欄可、FormationはName必須1～20・Description任意最大256（UTF-16コード単位）。Descriptionから効果コードを再生成しません。Quest・ガチャの選択出力（Quest選択時は本体のclear_rewards必須）と入力検証の詳細はREADMEを参照してください。

Quest公開時は各Questの `clear_rewards` の型・Item参照・安全整数範囲・静的合算上界を検証します。旧独立報酬JSONは収録しません。初回報酬を含むQuest全体のRaw SHA-256を使用します。

### 敵Skillの公開前変換と配布目録

公開用Questの全enemy_status（未使用を含む）のskill1/skill2はJSON整数です。編集用の正規ASCII十進文字列のみ0または1～4294967294へ変換し、非ゼロIDの正式Skill Master参照・変換後重複を検証します。原本の文字列や枠順を変更しません。未解決文字列は公開不可です。

公開ZIPの `game_assets_manifest.json` は `{"schema_version":1,"files":[{"path":"./assets/...","kind":"...","size_bytes":...,"sha256":"..."}]}`。収録した管理対象データの変換後Raw Bytesから算出し、pathのUnicodeコードポイント昇順で列挙します。目録自身と辞書Hash一覧は含めません。ZIPへ収録した10種辞書はkind `asset_dictionary` で列挙します。Questは `quest_json`、Offline Itemは `offline_item_csv` です。

選択時に同梱する `asset_dictionary_sha256.json` はルートfiles配列に `{"path":"png/assets_dict.json","sha256":"..."}` 等10件を持ちます。pathは辞書Root相対で、実際に同梱した辞書ファイルのRaw BytesをHashします。いずれもGameAssets Root相対のファイル名です。これは当該ZIPの範囲に限定された目録であり、最終Release・Scene・代替画像等を含む完全な配布集合の検証は別工程です。

根拠：`specifications (1)(1).zip` の `design/game/quest_json_ai_spec.md`「敵Skill参照の公開境界」、`design/programming/client/game_assets_loader.md`「固定Releaseの目録解決」「配布目録からのOfflineItem・Questの解決」、`design/programming/client/web_delivery.md`「辞書ファイルSHA-256一覧のJSON型」。

任意のCharacter/Skill表示補助JSONは収録された全項目を整数とし、`animationeffect` はi32、`voice`・`skillcost` は0以上のi32。未解決は0または表示レコードなし。nullは拒否します。根拠：`specifications(20261212-032050).zip` の `design/game/quest_json_ai_spec.md`。

## Skill計算用派生値

Skill CSVの8列からClient/Serverが計算用派生値を決定する。FIXED型は `FLAT_ENEMY_ONE_ATTACK` かつ `SubEffect` の `+` 区切りに `SELF_DAMAGE` が含まれる場合だけ固定威力Ability補正false、それ以外はtrue。`SELF_COUNTER` / `SELF_TAUNT` / `FOLLOW_UP_FRIEND_ATTACK` の反応率は1000‰固定。制作ツールは派生値を別JSONへ出力しない。旧 `skill_quest_logic.json` は生成・読込・公開収録しない。既存ファイルは削除しない。根拠：`design/game/skill_master_csv.md`「共通戦闘用Skill派生値」。

### Character・Abilityの追加契約

Characterの14列は不変です。IDは `bp_variant * 100000 + character_flag * 10000 + base_character_id`、各構成値0～99、0～2、1000～9999。非ゼロbp_variantとBPの一致・合成ID全体の一意性を検証します。Abilityの3被攻撃時効果（`SELF_EVADE`、`SELF_COUNTER`、`SELF_EVADE_COUNTER`）は `ON_ENEMY_ATTACK` と段階1～5を要求します。詳細は `master_data.md`。

根拠：`specifications(5)_revised_v8(1).zip` のCharacter/Ability/Formation CSV仕様、Scene Schema/Manifest、Client通常取込・配布世代契約。

### 旧生成画像からの移行

Sceneの素材参照に `scene_generated` / `.scene_generated` を含めない。plistは元の `source.plist` + `source.sprite`、ExportJsonは元の `file` + `key` で描画する。旧生成PNGを永続素材・辞書収録対象にしない。移行ツール `migrate_scene_sources.py` / シーン編集「旧素材参照を変換」は、旧PNGの復元サイズとRGBA画素のSHA-256が一致したplistフレームへ変換する。旧PNGがない場合は旧生成関数の幅x高さ:とRGBA画素のSHA-256先頭32桁をファイル名と照合する（全体UVまたはUVなしに限定）。複数候補は参照単位で明示選択、候補なし・部分UV・背景/windowなどsource非対応箇所は未解決としてScene単位で保存しない。ファイルの `file` / `uv` を `source` に置き換える以外のv2設定は保持する。既存のExportJsonの正規参照は変更しない。旧PNGや元素材は変更・削除しない。

## ストーリー・Quest遷移辞書（quest_routes.json）

### 正式な出力契約

添付アプリケーション仕様書 `design/game/quest_route_dictionary.md`、`specification/game/quest.md`（ストーリーQuestIDとsidの採番正本）、`design/game/development_tool_output_contract.md` に従います。従来の素材AssetDictionary10種とは別のClient Buildデータです。

| 項目 | 値 |
|---|---|
| ツール保存先 | `./out/data/quest/quest_routes.json` |
| 公開ZIP収録先 | `data/quest/quest_routes.json` |
| Client論理Path | `./assets/data/quest/quest_routes.json` |
| Manifest kind | `quest_routes_json`（1件） |
| JSON型 | Object（文字列キー → u32整数） |
| 文字コード | UTF-8、BOMなし、コンパクト、末尾改行なし（新規保存） |
| 検証上限（ツール） | 50,000対応、5MiB、Scene読み込み32MiB、既存ブリッジ要求12MiB |

合成例（実データに登録しません）：`{"example_quest_button":11101}`。キーは正式ボタンキーの完全一致（空・空白のみ・重複不可）、値は0～4294967295の整数です。bool、null、文字列、浮動小数、存在しないQuest、正規10進ファイル名でないQuestは対象外です。複数ボタンから同一Questへの対応は許容します。JSON構造に部・章・話・URL・ストーリー本文・解放条件を追加しません。

### sid採番候補の表示

| 種類 | 部 | インクリメンタルID | 式 |
|---|---|---|---|
| オルタンシア伝 | 1 | 111～122 | incremental_id × 100 + episode_no |
| オルタンシア伝 | 2 | 123～134 | 同上 |
| オルタンシア伝 | 3 | 135～150、195～197 | 同上 |
| 外伝 | 1 | 251～262 | 同上 |
| 外伝 | 2 | 263～273 | 同上 |
| 外伝 | 3 | 274～289 | 同上 |
| ゼロ | 1 | 00～15 | 110000 + incremental_id × 100 + episode_no |
| リローデッド | 1 | 16～26 | 同上 |

episode_no はsidの末尾2桁から表示します。章の正式番号や0話の実在を示さず、151～194の欠番を補いません。`storyIndex=0` はClient起動パラメータで辞書に含めません。分類範囲外は未確定と表示し、騎士伝・イベントを推定分類しません。実際の分類・話・ID衝突は利用者の実資料による確定が必要です。

### 照合・保存・公開

- 現時点では正式Runtimeキーの抽出方式が未確定（UI-08）。対応可能な入力を、保存済み`out/scene/quest_select.json` の `assets.ui.button`、およびトグルshowイベントで追加される `button` の一意な名前と正式キーが一致するものに限定します。ネストは既存Sceneの8段制限。同名ボタンは除外、部分一致や自動紐付けはしません。これは編集ツールの暫定的な入力制限であり、ゲーム側の正式キー仕様を定義するものではありません。確認済み対応を選択または一括取込して明示確認後に保存します。
- 参照検証では固定フォルダー直下の正規10進 `out/quest/<ID>.json` の存在とQuest構造（既存Questバリデーター）を検証します。辞書保存のSHA-256競合検査・Sceneの変更検査・原子的保存・バックアップは既存ストレージに準拠します。既存ファイルは開くだけでは書き換えません。
- 公開時はQuestの既存マスター参照・構造検証に加え、辞書とSceneボタン、同じZIP内QuestIDを再照合。実収録バイト列のSHA-256・size_bytesを目録に追加します。素材辞書10種のハッシュ目録とは独立です。旧仕様書の `out/assets/` 表記は本ツールの現行`out/`リポジトリルートに読み替えます。最終quest ZIPグループの組み立て、同一Active BuildのSceneとQuestの照合・全到達性・正式なキー抽出・実在話確認・Runtime動作は別工程です。ストーリー原本や派生物は出力・実行しません。
