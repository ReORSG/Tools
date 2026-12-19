use super::terms::{attr, cap, has, level, re, POWER, PROB};
use serde_json::{json, Value};
use unicode_normalization::UnicodeNormalization;

fn tactic_target(text: &str, part: &str) -> &'static str {
    if part.contains("城強度Lv") && text.contains("対戦騎士団") {
        return "ENEMY_CASTLE";
    }
    if part.contains("城の強度Lv") {
        return "OWN_CASTLE";
    }
    if has(part, "騎士団戦スコア|騎士団スコア") {
        return "GUILD_ALL";
    }
    for (p, t) in [
        ("騎士団員のTP", "GUILD_OTHERS"),
        ("対戦騎士団全体", "ENEMY_GUILD_ALL"),
        ("対戦相手のユニット", "ENEMY_UNITS"),
        ("騎士団全体|騎士団全員", "GUILD_ALL"),
        ("パーティ全体|パーティの|パーティ全員", "PARTY_ALL"),
        ("生存ユニット", "ALLY_ALIVE_ALL"),
    ] {
        if has(text, p) {
            return t;
        }
    }
    "SELF"
}

fn event_prefix(s: &str, i: usize) -> &str {
    for (p, k) in [
        ("バトルで敵を全滅すると", "ON_ENEMY_WIPE_"),
        ("攻撃回数が多いほど", "SCALE_ATTACK_COUNT_"),
        ("キリ番CB時", "ON_KIRIBAN_CB_"),
    ] {
        if s.contains(p) {
            return k;
        }
    }
    if s.starts_with("CB時") {
        return "ON_CB_";
    }
    if s.find("迎撃時").is_some_and(|n| i > n) {
        return "ON_DEFENSE_";
    }
    if s.find("バトル時").is_some_and(|n| i > n) || s.contains("バトルで獲得する") {
        return "ON_BATTLE_";
    }
    ""
}

fn stat_name(s: &str) -> &str {
    match s {
        "攻撃力" => "ATK",
        "防御力" => "DEF",
        "速度" => "SPEED",
        "スキル発動率" => "SKILL_RATE",
        "最大TP" => "MAX_TP",
        "TP" => "TP",
        "獲得ポイント" => "POINTS",
        "バトル獲得スコア" => "BATTLE_SCORE",
        "騎士団戦獲得スコア" | "騎士団戦スコア" => "GUILD_BATTLE_SCORE",
        "騎士団スコア" => "GUILD_SCORE",
        "強襲率" => "SURPRISE_RATE",
        "強襲CB率" => "SURPRISE_CB_RATE",
        "城強度Lv" | "城の強度Lv" => "CASTLE_LV",
        "キリ番CB最大値" => "KIRIBAN_CB_CAP",
        "攻撃される確率" => "BEING_TARGETED_RATE",
        "ヘイト" => "HATE",
        _ => "UNKNOWN",
    }
}

pub fn tactic(input: &str) -> Value {
    if input.trim().is_empty() {
        return json!(["", "", 0, "", 0, 0]);
    }
    let original = input
        .nfkc()
        .filter(|c| !c.is_whitespace())
        .collect::<String>()
        .replace("アップ", "UP")
        .replace('＆', "&")
        .replace("攻撃力、スキル発動率", "攻撃力・スキル発動率")
        .replace("攻防", "攻・防");
    let talent = usize::from(original.contains("ユニット1体をタレント状態にする"));
    let limit_re = re(r"\((?:バトル)?([0-9]+)(分間|回)\)");
    let (limit_type, limit) = limit_re.captures(&original).map_or(("", 0), |c| {
        (
            if cap(&c, 2) == "分間" {
                "Time"
            } else {
                "Count"
            },
            cap(&c, 1).parse::<u64>().unwrap_or(u64::MAX),
        )
    });
    let source = re(r"(?:[&・、])?ユニット1体をタレント状態にする(?:\([0-9]+分間\))?")
        .replace_all(&original, "");
    let text = limit_re.replace_all(&source, "");
    let mut claimed: Vec<(usize, usize)> = vec![];
    let mut effects: Vec<(usize, usize, String, usize, String)> = vec![];
    let patterns=[
        ("強襲CBの発生確率・強襲時獲得ポイント(超極大|超特大|特大|極大|小|中|大)?UP",0),
        ("敵からの最初の通常攻撃ダメージを0にする",1),("強襲(?:が発生)?無効",2),
        (r"回避発動\[(超超高|超高|高|中|低)確率\]",3),
        ("(斬|打|突|遠)属性の生存ユニットのHPを(超超高|超高|高|中|低)確率で全回復",4),
        ("(超超高|超高|高|中|低)確率で(戦闘不能ユニット|(?:斬|打|突|遠)属性のユニット|パーティ全員)を復帰",5),
        (r"BPを(超極大|超特大|特大|極大|小|中|大)回復\(([0-9]+)\)",6),("タクティクスを事前に予約できる",7),
        ("(攻撃力・スキル発動率|攻撃力・防御力|攻撃力・速度|スキル発動率|キリ番CB最大値|騎士団戦獲得スコア|バトル獲得スコア|騎士団戦スコア|騎士団スコア|強襲CB率|強襲率|城の強度Lv|城強度Lv|攻撃される確率|最大TP|獲得ポイント|攻・防|攻撃力|防御力|速度|ヘイト|TP)(?:が|を)?(超極大|超特大|特大|極大|小|中|大)?(UP|DOWN)",8),
        ("(HP|BP|TP)(?:が|を)?(超極大|超特大|特大|極大|小|中|大)回復",9)];
    for (p, kind) in patterns {
        for c in re(p).captures_iter(&text) {
            let Some(m) = c.get(0) else { continue };
            let (start, end) = (m.start(), m.end());
            if claimed.iter().any(|(a, b)| start < *b && end > *a) {
                continue;
            }
            let mut emit = |effect: String, l: usize, target: String| {
                let order = effects.len();
                effects.push((start, order, effect, l, target));
            };
            let pow = |n| level(cap(&c, n), &POWER[..7]);
            let prob = |n| level(cap(&c, n), PROB);
            match kind {
                0 => {
                    emit("BUFF_SURPRISE_CB_RATE".into(), pow(1), "SELF".into());
                    emit("BUFF_SURPRISE_CB_POINTS".into(), pow(1), "SELF".into());
                }
                1 => emit("BLOCK_FIRST_NORMAL_ATK".into(), 0, "SELF".into()),
                2 => emit("BLOCK_SURPRISE".into(), 0, "SELF".into()),
                3 => emit("EVADE_CHANCE".into(), prob(1), "SELF".into()),
                4 => emit(
                    "RECOVER_HP_FULL_CHANCE".into(),
                    prob(2),
                    format!("ALLY_ALIVE_{}", attr(cap(&c, 1))),
                ),
                5 => {
                    let part = cap(&c, 2);
                    let target = if part == "パーティ全員" {
                        "PARTY_ALL".into()
                    } else if part == "戦闘不能ユニット" {
                        "ALLY_KO_ALL".into()
                    } else {
                        format!("ALLY_KO_{}", attr(part.get(..3).unwrap_or("")))
                    };
                    emit(
                        if part == "パーティ全員" && text.contains("全滅時のみ使用可")
                        {
                            "REVIVE_ALL_ON_PARTY_WIPE_CHANCE"
                        } else {
                            "REVIVE_CHANCE"
                        }
                        .into(),
                        prob(1),
                        target,
                    );
                }
                6 => emit(
                    format!(
                        "RECOVER_BP_FIXED_{}",
                        cap(&c, 2).parse::<u64>().unwrap_or(u64::MAX)
                    ),
                    pow(1),
                    "GUILD_ALL".into(),
                ),
                7 => emit("RESERVE_TACTICS".into(), 0, "SELF".into()),
                8 => {
                    let stat = cap(&c, 1);
                    let names = match stat {
                        "攻・防" | "攻撃力・防御力" => vec!["ATK_DEF"],
                        "攻撃力・速度" => vec!["ATK", "SPEED"],
                        "攻撃力・スキル発動率" => vec!["ATK", "SKILL_RATE"],
                        _ => vec![stat_name(stat)],
                    };
                    for name in names {
                        emit(
                            format!(
                                "{}{}_{name}",
                                event_prefix(&text, start),
                                if cap(&c, 3) == "DOWN" {
                                    "DEBUFF"
                                } else {
                                    "BUFF"
                                }
                            ),
                            pow(2),
                            tactic_target(&text, stat).into(),
                        );
                    }
                }
                _ => {
                    let stat = cap(&c, 1);
                    emit(
                        format!("{}RECOVER_{stat}", event_prefix(&text, start)),
                        pow(2),
                        if stat == "HP" && text.contains("生存ユニット") {
                            "ALLY_ALIVE_ALL"
                        } else {
                            tactic_target(&text, stat)
                        }
                        .into(),
                    );
                }
            }
            if kind < 8 {
                claimed.push((start, end));
            }
        }
    }
    if effects.is_empty() {
        return json!([
            tactic_target(&text, ""),
            limit_type,
            limit,
            "UNKNOWN",
            0,
            talent
        ]);
    }
    effects.sort_by_key(|x| (x.0, x.1));
    let t = effects
        .iter()
        .map(|x| x.4.as_str())
        .collect::<Vec<_>>()
        .join("|");
    let e = effects
        .iter()
        .map(|x| x.2.as_str())
        .collect::<Vec<_>>()
        .join("|");
    let levels = if effects.len() == 1 {
        json!(effects[0].3)
    } else {
        json!(effects
            .iter()
            .map(|x| x.3.to_string())
            .collect::<Vec<_>>()
            .join("|"))
    };
    json!([t, limit_type, limit, e, levels, talent])
}
