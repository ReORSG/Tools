#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Editor {
    Scene,
    Quest,
    Formation,
    Character,
    Skill,
    Ability,
    Tactics,
    OfflineItem,
    Gacha,
    QuestRoutes,
    Motion,
    Dictionary,
    ForbiddenWords,
    Atlas,
}

impl Editor {
    pub const ALL: [Self; 14] = [
        Self::Scene,
        Self::Quest,
        Self::Formation,
        Self::Character,
        Self::Skill,
        Self::Ability,
        Self::Tactics,
        Self::OfflineItem,
        Self::Gacha,
        Self::QuestRoutes,
        Self::Motion,
        Self::Dictionary,
        Self::ForbiddenWords,
        Self::Atlas,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Scene => "Scene",
            Self::Quest => "Quest",
            Self::Formation => "Formation",
            Self::Character => "Character",
            Self::Skill => "Skill",
            Self::Ability => "Ability",
            Self::Tactics => "Tactics",
            Self::OfflineItem => "Offline Item",
            Self::Gacha => "Gacha",
            Self::QuestRoutes => "Quest Routes",
            Self::Motion => "Motion",
            Self::Dictionary => "Dictionary",
            Self::ForbiddenWords => "Forbidden Words",
            Self::Atlas => "Atlas",
        }
    }
}
