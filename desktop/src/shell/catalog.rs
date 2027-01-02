use tools_desktop::Editor;
pub(super) fn editor_title(editor: Editor) -> &'static str {
    match editor {
        Editor::Scene => "シーン編集",
        Editor::Quest => "クエスト編集",
        Editor::Formation => "編成編集",
        Editor::Character => "キャラクターマスター",
        Editor::Skill => "Skillマスター",
        Editor::Ability => "Abilityマスター",
        Editor::Tactics => "Tacticsマスター",
        Editor::OfflineItem => "Offline Itemマスター",
        Editor::Gacha => "ガチャ排出編集",
        Editor::QuestRoutes => "Quest遷移辞書",
        Editor::Motion => "モーション編集",
        Editor::Dictionary => "アセット辞書",
        Editor::ForbiddenWords => "禁止語辞書",
        Editor::Atlas => "素材ビューアー",
    }
}

pub(super) fn editor_description(editor: Editor) -> &'static str {
    match editor {
        Editor::Scene => "UI配置・アニメーション・音声を編集",
        Editor::Quest => "Wave・敵・報酬・Dropを編集",
        Editor::Formation => "配置マスと編成効果を編集",
        Editor::Character => "キャラクターの能力値・参照IDを編集",
        Editor::Skill => "スキルの説明・効果を編集",
        Editor::Ability => "Abilityの説明・効果を編集",
        Editor::Tactics => "タクティクスの説明・効果を編集",
        Editor::OfflineItem => "アイテムのID・名前・アイコンを編集",
        Editor::Gacha => "排出候補の検索・移動・排出率の確認",
        Editor::QuestRoutes => "SceneボタンとQuestID・sidの対応を編集",
        Editor::Motion => "モーションの時間・イベント・移動を調整",
        Editor::Dictionary => "素材を走査しアセット辞書を生成",
        Editor::ForbiddenWords => "禁止語ルールの編集と判定の確認",
        Editor::Atlas => "画像・plist・ExportJsonの表示と再生",
    }
}
