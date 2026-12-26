use super::terms::{cap, has, level, re, stat, POWER, PROB};
use serde_json::{json, Value};
use unicode_normalization::UnicodeNormalization;

fn status(s: &str) -> &str {
    match s {
        "昏睡状態" => "COMA",
        "毒状態" => "POISON",
        "範囲攻撃不可状態" => "NO_AREA_ATTACK",
        "暗闇状態" => "BLIND",
        "沈黙状態" => "SILENCE",
        _ => "UNKNOWN",
    }
}

pub fn ability(input: &str) -> Value {
    if input.trim().is_empty() {
        return json!(["", "", 0]);
    }
    let s: String = input
        .nfkc()
        .filter(|c| !c.is_whitespace())
        .collect::<String>()
        .replace('，', "、")
        .replace("攻撃力及び防御力", "攻撃力・防御力");
    let Some(c) = re(r"\[([^\[\]]+)\]$").captures(&s) else {
        return json!(["UNKNOWN", "UNKNOWN", 0]);
    };
    let label = cap(&c, 1);
    let desc = &s[..c.get(0).map_or(s.len(), |m| m.start())];
    let mut found: Option<(String, &str, bool)> = None;
    // Static patterns are generated below from the original passive rules.
    for (pat, cond, effect, prob) in PASSIVE_STATIC {
        if has(desc, pat) {
            found = Some(((*effect).into(), *cond, *prob));
            break;
        }
    }
    if found.is_none() {
        for (pat, cond) in [
            (
                "^戦闘中、自身の(攻撃力・防御力|攻撃力|防御力)が常時上昇$",
                "ALWAYS",
            ),
            (
                "^戦闘不能の味方が多いほど(攻撃力|防御力)が上昇$",
                "SCALE_WITH_ALLY_KO_COUNT",
            ),
        ] {
            if let Some(c) = re(pat).captures(desc) {
                found = Some((format!("SELF_BUFF_{}", stat(cap(&c, 1))), cond, false));
            }
        }
        if let Some(c) =
            re("^自身の戦闘不能時、(味方1体|味方全体|敵1体|敵全体)の(攻撃力|防御力)が(上昇|低下)$")
                .captures(desc)
        {
            let t = match cap(&c, 1) {
                "味方1体" => "FRIEND_ONE",
                "味方全体" => "ALL_FRIEND",
                "敵1体" => "ENEMY_ONE",
                _ => "ALL_ENEMY",
            };
            found = Some((
                format!(
                    "{t}_{}_{}",
                    if cap(&c, 3) == "上昇" {
                        "BUFF"
                    } else {
                        "DEBUFF"
                    },
                    stat(cap(&c, 2))
                ),
                "ON_SELF_KO",
                false,
            ));
        }
        if let Some(c) =
            re("^攻撃時に敵へ(昏睡状態|毒状態|範囲攻撃不可状態|暗闇状態)を付与する$").captures(desc)
        {
            found = Some((
                format!("ENEMY_INFLICT_{}", status(cap(&c, 1))),
                "ON_ATTACK",
                true,
            ));
        }
        if let Some(c) = re("^(沈黙状態|範囲攻撃不可状態|暗闇状態)の付与を回避する$").captures(desc)
        {
            found = Some((
                format!("SELF_RESIST_{}", status(cap(&c, 1))),
                "ON_STATUS_INFLICT_ATTEMPT",
                true,
            ));
        }
        if let Some(c) = re("^クエストで獲得する(エピソードpt|ゴールド)が増加$").captures(desc)
        {
            found = Some((
                if cap(&c, 1) == "エピソードpt" {
                    "BUFF_QUEST_EPISODE_PT"
                } else {
                    "BUFF_QUEST_GOLD"
                }
                .into(),
                "ON_QUEST_REWARD",
                false,
            ));
        }
    }
    if let Some((effect, cond, prob)) = found {
        let l = if prob {
            label.strip_suffix("確率").map_or(0, |s| level(s, PROB))
        } else {
            level(label, &POWER[..7])
        };
        if l > 0 {
            return json!([effect, cond, l]);
        }
    }
    json!(["UNKNOWN", "UNKNOWN", 0])
}

const PASSIVE_STATIC: &[(&str, &str, &str, bool)] = &[
    (
        r#"^ピンチ時に自身の攻撃力が上昇$"#,
        "ON_SELF_PINCH",
        "SELF_BUFF_ATK",
        false,
    ),
    (
        r#"^HP最大時に通常攻撃ダメージが増加$"#,
        "ON_SELF_HP_FULL",
        "SELF_BUFF_NORMAL_ATTACK_DAMAGE",
        false,
    ),
    (
        r#"^敵の防御力を無視した攻撃を行う$"#,
        "ON_ATTACK",
        "IGNORE_ENEMY_DEF",
        true,
    ),
    (
        r#"^敵単体に与える攻撃ダメージが2倍になる$"#,
        "ON_ATTACK",
        "ENEMY_ONE_DAMAGE_X2",
        true,
    ),
    (
        r#"^味方の攻撃に合わせて追加攻撃を行う$"#,
        "ON_ALLY_ATTACK",
        "FOLLOW_UP_ATTACK",
        true,
    ),
    (
        r#"^ピンチ状態にある敵を優先的に攻撃する$"#,
        "ON_ATTACK",
        "PRIORITIZE_PINCH_ENEMY",
        true,
    ),
    (
        r#"^防御力が低下している敵を優先的に攻撃する$"#,
        "ON_ATTACK",
        "PRIORITIZE_DEF_DOWN_ENEMY",
        true,
    ),
    (
        r#"^敵の挑発効果を無視し、別の敵を攻撃する$"#,
        "ON_ATTACK",
        "IGNORE_ENEMY_TAUNT",
        true,
    ),
    (
        r#"^敵の回避効果を無効化して攻撃する$"#,
        "ON_ATTACK",
        "IGNORE_ENEMY_EVASION",
        true,
    ),
    (
        r#"^敵の反撃効果を無効化して攻撃する$"#,
        "ON_ATTACK",
        "IGNORE_ENEMY_COUNTER",
        true,
    ),
    (
        r#"^固定ダメージ系スキルの威力が上昇$"#,
        "ALWAYS",
        "SELF_BUFF_FLAT_SKILL_DAMAGE",
        false,
    ),
    (
        r#"^敵からの攻撃を回避する$"#,
        "ON_ENEMY_ATTACK",
        "SELF_EVADE",
        true,
    ),
    (
        r#"^敵からの攻撃に対して反撃する$"#,
        "ON_ENEMY_ATTACK",
        "SELF_COUNTER",
        true,
    ),
    (
        r#"^敵からの攻撃を回避し、反撃する$"#,
        "ON_ENEMY_ATTACK",
        "SELF_EVADE_COUNTER",
        true,
    ),
    (
        r#"^自身の戦闘不能時に反撃する$"#,
        "ON_SELF_KO",
        "SELF_COUNTER",
        true,
    ),
    (
        r#"^ピンチ状態にある味方をかばう$"#,
        "ON_FRIEND_PINCH",
        "COVER_FRIEND",
        true,
    ),
    (
        r#"^ダメージを自身1体で引き受ける$"#,
        "ON_INCOMING_DAMAGE",
        "SELF_TAKE_ALL_DAMAGE",
        true,
    ),
    (
        r#"^戦闘不能になるダメージを受けた際、HP1で生存する$"#,
        "ON_LETHAL_DAMAGE",
        "SELF_SURVIVE_HP1",
        true,
    ),
    (
        r#"^自身の戦闘不能時に味方のHPを回復する$"#,
        "ON_SELF_KO",
        "FRIEND_HEAL_HP",
        true,
    ),
    (
        r#"^一定時間ごとに自身のHPを回復する$"#,
        "PERIODIC",
        "SELF_HEAL_HP",
        false,
    ),
    (
        r#"^騎士団戦のCB時に自身の攻撃力が上昇$"#,
        "ON_GUILD_CB",
        "SELF_BUFF_ATK",
        false,
    ),
    (
        r#"^騎士団戦のCB時に与えるダメージが2倍になる$"#,
        "ON_GUILD_CB",
        "SELF_DAMAGE_X2",
        true,
    ),
];
