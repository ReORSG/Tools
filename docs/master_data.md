# マスターCSV・説明文解析の運用仕様

この文書は現行エディターで使用するマスターCSVの編集規則です。既存ファイルを更新するときはこの文書を直接改訂し、日付やバージョンを付けたコピーは作成しません。詳細なコードの定義は `server/extra_master_schema.py`、`server/tactics_csv_codes.py` と各CSV検証処理を参照してください。

## 配置と共通動作

| 種別 | 既定のパス | 列数 |
|---|---|---:|
| Character | `out/data/character/character_master.csv` | 14 |
| Skill | `out/data/skill/skill_master.csv` | 8 |
| Ability | `out/data/ability/ability_master.csv` | 7 |
| Tactics | `out/data/tactics/tactics_master.csv` | 10 |
| Offline Item | `out/data/item/offline_item_master.csv`（固定） | 3 |

Offline Item以外の各マスターの保存先は `out/data/<種別>/` です。旧 `assets/data/` のCSVは読み込み専用で一覧に残し、明示操作で内容を新配置へ複製できます。新旧配置間でCSVを自動移動しません。外部変更との競合検出は各編集APIで実施します。効果辞書は別ファイル `out/config/master_effect_dictionary.json` に保存し、マスターCSVの保存操作とは分離します。

## レコード一覧

Character・Skill・Ability・Tactics・Offline Itemは1ページ最大50件を表示します。検索結果も50件単位で、検索開始時は1ページ目に戻ります。ページ番号・表示範囲・総件数を一覧上部に表示します。一覧と詳細編集欄は使用可能な高さに合わせた独立スクロール領域です。検索とページ送りは一覧の上部に保持し、行の選択時は一覧のスクロール位置と選択行のキーボードフォーカスを維持します。読込・保存の処理中は重複操作を抑止し、別の画面へ遷移した場合は古い読込結果を適用しません。検索・ページ送りは一覧だけを先頭へ戻し、行追加時も一覧だけをスクロールします。一覧の上下端でも外側へのホイールスクロールの伝播を抑止します。狭い画面や補助パネル展開時は外側のパネルを別途スクロールできます。

## スプレッドシートから出力したCSVの余剰空列

マスターCSVは上表の列数を正本とします。ただし、スプレッドシートの書き出し時に、書式設定などに由来する**末尾の空列**が付く場合があります。現行ツールでは、先頭の規定列が正しい順序で揃い、追加された列がすべて空欄（空白のみも含む）なら、ヘッダーとデータ行の両方で読み込みを許可します。

例えばSkill CSVの先頭8列が正しいとき、9～20列目が空欄であれば読み込めます。**読み込みだけでは原本を変更しません。** 保存した場合は、規定の8列だけを出力して正規化します。追加列に値がある場合は、その列番号と実際の値を表示して読み込みを拒否します。規定列の欠落・名称相違・順序相違は引き続きエラーです。Character、Ability、Tactics、Offline Item、Formation、およびガチャのCharacterマスター参照にも同じ判断を適用します。

## 確定した段階値

**段階値は1始まりです。`0` は未検出・未指定を表します。** 以前の0始まり仕様を適用しません。元のGAS出力を減算せずCSVへ書き込みます。

| CSV | 列 | CSVでの段階値 |
|---|---|---|
| Skill | `MainEffectLevel` / `SubEffectLevel` | 0=未指定、1～8=有効段階。蘇生の主効果に限り1～4 |
| Skill | `ProbabilityLevel` | 0=未指定、1～5=有効段階 |
| Ability | `EffectLevel` | 0=未指定、1～7=有効段階 |
| Tactics | `EffectLevel` | 0=未指定、1～7=強度、1～5=確率段階。複数効果は`|`区切りで各位置に0を保持 |

段階列は新規保存時に空欄を用いません。Abilityの`Attribute`やSkillの任意項目など、段階以外の空欄は仕様に従って保持します。旧CSVで`0`を使っていた場合は、有効な第1段階か未指定かを機械的に判断できません。**旧CSVを暗黙に変換せず、説明文と原本GASを照合してください。**

## Characterの合成ID

IDは `bp_variant * 100000 + character_flag * 10000 + base_character_id` の整数です。構成要素は順に0～99、0～2、1000～9999（最大ID 9929999）、非ゼロのbp_variantはCSVのBPと一致させます。Character・ガチャ・公開出力で共通検証します。一意性は合成ID全体で検証し、既存値を自動変換しません。画面は直接入力・構成表示・明示的な合成操作に対応します。一覧名は基礎IDの個別collection JSONの name を優先し、未解決なら同じJSONの charaNo による肩書なし名称を参照します。両方が未解決なら合成IDを表示します。

## Character・Questの速度（SpeedRank）

利用者の最新指示により速度の旧番号体系を復元しました。整数0～32、SS9=0、SS1=8、SS+=9、SS=10、SS-=11、F+=30、F=31、F-=32です。小さいほど高速です。Character CSV、Quest JSON、ランダム生成範囲、プリセット、公開出力は同じ番号体系を使用し、自動反転は行いません。0は有効な最高速度であり、欠落値ではありません。BP別速度統計はこの整数で平均・中央値・最小・最大を集計します。FormationのSPDUPは速度ランクを速い方向（数値減少）、SPDDOWNは遅い方向（数値増加）へ補正する意味で、CSVコードは従来どおりです。戦闘時の補正・PartyRankの計算はゲーム側の責務です。レアリティは数値CSVへ追加せず、ゲーム側の表示用rank参照とは分離します。

## Skill

`ID,Name,Description,MainEffect,SubEffect,MainEffectLevel,SubEffectLevel,ProbabilityLevel` の8列です。数値必須の主効果・追加効果および確率必須の効果では段階0を拒否します。標準92主効果・12追加効果（ENEMY_RANDOM_STATUS_INFLICTの確率段階0は特則、ENEMY_STATUS_INFLICTの確率段階0も許容）の定義に加え、効果辞書に登録した新しい編集用コードを使用できます。ゲーム実行用の効果実装まで保証するものではありません。

## Ability

`ID,Name,Description,Effect,Condition,EffectLevel,Attribute` の7列です。`Attribute` の空欄は全属性、指定する場合は0～3です。強度を必要とする効果には1～7、確率専用の効果には1～5を要求します。戦闘不能時反撃の組合せを拒否します。`SELF_EVADE`、`SELF_COUNTER`、`SELF_EVADE_COUNTER` は `ON_ENEMY_ATTACK`・EffectLevel 1～5のみ許容します。説明文解析の自動生成対象は `Effect`・`Condition`・`EffectLevel` であり、`Attribute` は変更しません。

## Tactics

`ID,Name,Description,TP,Target,LimitType,Limit,Effect,EffectLevel,Talent` の編集用10列です。

- `Target`・`Effect`・`EffectLevel` は複数効果の場合 `|` で区切り、要素数と位置を対応させます（例：`0|1|0`）。
- `LimitType` は空欄・`Time`・`Count`。`LimitType` が空欄なら `Limit=0`。Time/Countは正整数で、Countは4294967295以下、Timeは分単位で71582788以下です。TPは整数0～100です。
- `Talent` は0または1、IDは1～65535です。確定していない業務上の上限を推測して設けません。
- `UNKNOWN` は確定した効果コードではありません。`SELF` は説明文から推定した場合があるため、利用者による確認を要します。
- **編集用CSVのコード体系は確定していますが、戦闘用MasterDataへの変換は未確定です。** ProtoのTarget/Effect/Stage、ATK_DEFの展開、Trigger、UseCondition、数値換算等を推測実装しません。

## Offline Item

`ID,Name,IconFileName` の3列を使用します。`ID` は1～4294967295の先頭ゼロなし半角整数で、0・負数・小数・非数値・重複IDは保存不可です。新規行には未使用の最小の正のIDを割り当てます。欠番は許容し、既存IDは自動変更しません。ID 1～4のNameは順に聖王石、ゴールド、騎士ポイント、騎士メダルです。ID 5以降のNameは空欄可です。IconFileNameは拡張子付き元ファイル名または空欄で、Path・URL指定は拒否します。

読み書き先は `./out/data/item/offline_item_master.csv` に固定し、`item.csv` や旧配置を読み書きしません。QuestのItem参照も同じOffline Item CSVへ固定します。「CSVを開く」で読み込み、行追加・編集・削除・検証・保存に対応します。既存ファイルの更新には読込時のSHA-256が必要です。構造の不一致は読込拒否、IDなど修正可能な不正値は原本を保持して診断表示します。効果辞書・説明文の効果コード解析は対象外です。UTF-8 CSV（BOM付きの読み込み可）を使用し、ヘッダーと列数を厳密に検証します。行数・サイズ上限は既存マスターと共通です。

## 説明文解析と効果辞書

Skill・Tactics・Abilityは各マスターの「説明文から解析」「全行の説明文から解析」から、提供されたGASと同じ優先順で解析します。解析はプレビュー・確認・編集への反映・CSV保存の順に実施し、解析だけでは原本を書き換えません。

「効果辞書を編集」では新たな説明文と編集用コードの対応を登録・修正・削除できます。辞書の**全文一致**規則がGAS互換解析より優先します。`{power}` / `{power2}` はSkillで1～8、Ability/Tacticsで1～7、`{probability}` は1～5の段階表現に対応し、未一致の文言は従来の解析を使用します。辞書保存時は重複やコードの段階種別の矛盾を検査します。

`UNKNOWN` や未解釈の説明文は自動反映を抑止します。GASの部分一致による解析には手動確認が必要です。新しいコードを辞書登録しても、戦闘エンジンやProto変換は自動実装されません。

## Formationの公開境界

Studioは既存どおり1始まりの連番を生成します。公開前検証は一意なuint32（0・欠番も可）を許容し、原本のIDを保持します。Name 1～20、Description 0～256 UTF-16コード単位の制約は数式対策Prefixを含む実際のCSV出力値に適用します。

## 情報源・検証

- 利用者提供の `skill_codes_1based(1).gs`、`tactic_codes_1based(1).gs`、`passive_codes_1based(1).gs`
- 提供仕様書内の `design/game/skill_master_csv.md`、`design/game/ability_master_csv.md`、`design/game/tactics_editor_csv_codes.md`、`design/game/master_data_pipeline.md`
- `tests/test_master_gs_description_port.py`、`tests/test_passive_gas_description_port.py`、`tests/test_master_level_1based.py`、`tests/test_tactics_csv_codes.py`、`tests/test_master_effect_dictionary.py`、`tests/test_master_subdirectories.py`

## 保存先の正本

出力リポジトリのルートは `./out/` です。Character・Skill・Ability・Tacticsの編集CSVは `./out/data/<種別>/` に配置し、`./assets/data/` は旧CSVの読み込み専用とします。現在の実装では旧CSVの読み込み後に明示的な複製操作で新しい保存先へ移行できます。QuestのItem参照先は `out/data/item/offline_item_master.csv` です。Offline Itemは `out/data/item/offline_item_master.csv` に固定します。

## フォーメーションCSVの保存先

編成CSVは `./out/data/formation/formation.csv` に固定します。旧保存先 `./out/assets/data/formation/formation.csv` と `./out/assets/formation/formation.csv` は読み込みのみサポートし、明示的に選択して新しい保存先へ書き出します。旧ファイルの削除・自動移動は行いません。

## キャラクター素材のプレビュー

合成CharacterIDの下位4桁（基礎ID）をファイル名として `./assets/memorial/json/collection/<base_character_id>.json` を読み込み、ルートオブジェクトの `charaNo` から `./assets/image/character/sprite/mini_<charaNo>_r.ExportJson` を選択し、ExportJsonのモーション静止画を表示します。`charaNo` は0以上の整数または半角数字のみの文字列（ゼロ埋めは保持）として扱います。対応JSONの欠落・破損、`charaNo` の欠落・不正、対応素材の欠落時にはプレビュー欄に理由を表示し、CSV編集・保存は継続できます。CharacterIDの直接参照、`_l.ExportJson`、plistのみへの自動代替は行いません。

## CSV読み込みエラー

ヘッダー不一致では必要列・実際列、行のフィールド数不一致では行番号・不足列・余分な値を報告します。値の検証エラーも該当する行と列、実際の入力値を表示します。

読み込み時の診断ダイアログは「閉じる」の1ボタンとし、Escでも閉じられます。閉じる操作はCSVの保存や読み込んだ編集データの破棄を行いません。

一覧にフォーカスしている場合、上下矢印・PageUp/PageDown・Home/Endでレコードを選択できます。50件のページ境界をまたぐ場合も一覧の独立スクロールを維持します。検証中に編集内容が変化した場合、古い検証結果は反映しません。

## 公開前検証

Characterの非ゼロSkill・UFおよびTactics1/2を正式CSVのIDへ照合します。Tactics1/2はu16です。ホーム「公開データ出力」は正式パス6種のCSVから別ZIPを生成し、Skill・Ability・Tactics・FormationのName/DescriptionをCSV解析後の文字列として保持します。Skill・Ability・Tacticsは空欄可、FormationはName必須1～20・Description任意最大256（UTF-16コード単位）です。公開時には説明文を再解析せず、Formation Studioが付与済みの数式対策Prefixも解除・追加しません。原本の保存・更新とは分離します。独自コード辞書は公開時の検証に使用しません。詳細はREADMEの「最新ゲーム仕様との整合・公開用データ出力」を参照してください。

根拠: `specifications (2).zip` の `design/game/` に含まれる各Master CSV正本および `design/project_policy.md`。

## 追加の確定入力制約

CharacterのSkillとUFに同じ非ゼロIDを指定できません。両方0は許容します。SkillのDAMAGE_X2は攻撃主効果39種に最大1件、ProbabilityLevel 1～5でのみ許容します。Offline Itemの空欄または空白のみのNameは一覧・Item選択で `Item #ID` と表示します。CSV原本の文字列は変更しません。根拠: `specifications (5).zip` の character_master_csv.md、skill_master_csv.md、offline_item_master_csv.md。

最新版の公開境界では、公開用ZIPに `game_assets_manifest.json` を含め、6種マスターのkindと実配布用Raw Bytesのサイズ・SHA-256を記録します。Offline Itemは `offline_item_csv` kindで唯一のPathを記録し、制作ツール内の既定ファイル名は従来どおりです。ゲーム側でファイル名をハードコードする必要はありません。目録はZIP収録対象のみに限定します。詳細はREADMEと `output_data_structures.md` を参照してください。

## Skill計算用派生値

Skill CSVの8列からClient/Serverが計算用派生値を決定する。FIXED型は `FLAT_ENEMY_ONE_ATTACK` かつ `SubEffect` の `+` 区切りに `SELF_DAMAGE` が含まれる場合だけ固定威力Ability補正false、それ以外はtrue。`SELF_COUNTER` / `SELF_TAUNT` / `FOLLOW_UP_FRIEND_ATTACK` の反応率は1000‰固定。制作ツールは派生値を別JSONへ出力しない。旧 `skill_quest_logic.json` は生成・読込・公開収録しない。既存ファイルは削除しない。根拠：`design/game/skill_master_csv.md`「共通戦闘用Skill派生値」。
