use super::terms::{attr, cap, has, level, re, stat, POWER, PROB};
use crate::effect_dictionary::normalize;
use serde_json::{json, Value};

fn target_skill(s: &str) -> String {
    for (p, t) in [
        ("自身", "SELF"),
        ("味方全(?:体|員)", "ALL_FRIEND"),
        ("敵全体", "ALL_ENEMY"),
    ] {
        if has(s, p) {
            return t.into();
        }
    }
    if let Some(c) = re("(味方|敵)([斬打突遠])属性").captures(s) {
        return format!(
            "{}_{}",
            if cap(&c, 1) == "味方" {
                "FRIEND"
            } else {
                "ENEMY"
            },
            attr(cap(&c, 2))
        );
    }
    if has(s, "敵単体|敵1体") {
        "ENEMY_ONE".into()
    } else if has(s, "味方1体|味方1人") {
        "FRIEND_ONE".into()
    } else {
        String::new()
    }
}

fn skill_stat(s: &str) -> String {
    let t = target_skill(s);
    let stat = stat(s);
    let op = if s.contains("上昇") {
        "BUFF"
    } else if s.contains("低下") {
        "DEBUFF"
    } else {
        ""
    };
    if t.is_empty() || stat.is_empty() || op.is_empty() {
        "UNKNOWN".into()
    } else {
        format!("{t}_{op}_{stat}")
    }
}

fn cancel(s: &str) -> &str {
    for (p, k) in [
        ("敵(?:ステータス上昇|強化|バフ)解除", "ENEMY_CANCEL_BUFF"),
        (
            "味方(?:ステータス低下|弱体|デバフ)解除",
            "FRIEND_CANCEL_DEBUFF",
        ),
        ("味方状態異常解除", "FRIEND_CANCEL_ABNORMAL"),
    ] {
        if has(s, p) {
            return k;
        }
    }
    ""
}

fn attack(s: &str) -> String {
    let mut code = if let Some(c) =
        re(r"(?:ランダム)?([0-9]+)(?:[~\-]([0-9]+))?連(?:続)?(?:攻撃|撃|固定ダメージ)").captures(s)
    {
        format!(
            "RND_{}{}",
            cap(&c, 1),
            if cap(&c, 2).is_empty() {
                String::new()
            } else {
                format!("_{}", cap(&c, 2))
            }
        )
    } else {
        let mut code = "UNKNOWN";
        for (p, k) in [
            ("X字", "X_CROSS"),
            ("十字", "CROSS"),
            ("横一列", "H_LINE"),
            ("縦一列", "V_LINE"),
            ("敵全体", "ALL_ENEMY_ATTACK"),
            ("敵単体|敵1体|単体攻撃", "ENEMY_ONE_ATTACK"),
        ] {
            if has(s, p) {
                code = k;
                break;
            }
        }
        code.into()
    };
    if code == "UNKNOWN" {
        return code;
    }
    if s.contains("固定ダメージ") {
        code = format!("FLAT_{code}");
    }
    if s.contains("ダメージが増加する") {
        code.push_str("_RAMP");
    }
    if s.contains("宝箱優先") {
        code.push_str("_CHEST_BONUS");
    }
    if let Some(c) = re("([斬打突遠])に強く([斬打突遠])に弱い").captures(s) {
        code.push_str(&format!(
            "_ADV_{}_DIS_{}",
            attr(cap(&c, 1)),
            attr(cap(&c, 2))
        ));
    }
    code
}

pub fn skill(input: &str) -> Value {
    if input.trim().is_empty() {
        return json!(["", "", 0, 0, 0]);
    }
    let s = normalize(input);
    let powers: Vec<_> = re(r"\[([^\]]+)\]")
        .captures_iter(&s)
        .map(|c| level(cap(&c, 1), POWER))
        .filter(|x| *x != 0)
        .collect();
    let prob = re(r"\[(超超高|超高|高|中|低)確率\]")
        .captures(&s)
        .map_or(0, |c| level(cap(&c, 1), PROB));
    let hp = re(r"\[HP(低|中|高|特大)\]")
        .captures(&s)
        .map_or(0, |c| level(cap(&c, 1), &["低", "中", "高", "特大"]));
    let mut main_level = powers.first().copied().unwrap_or(0);
    let mut sub_level = 0;
    let mut effects = vec![];
    if let (Some(d), Some(u)) = (
        re("防御力を(小|中|大|特大|超特大|極大|超極大|超超極大)低下").captures(&s),
        re("攻撃力を(小|中|大|特大|超特大|極大|超極大|超超極大)上昇").captures(&s),
    ) {
        return json!([
            "SELF_DEBUFF_DEF",
            "SELF_BUFF_ATK",
            level(cap(&d, 1), POWER),
            level(cap(&u, 1), POWER),
            prob
        ]);
    }
    let known = [
        ("次の攻撃でダメージが上昇", "SELF_BUFF_NEXT_DAMAGE"),
        ("攻撃をカウンター", "SELF_COUNTER"),
        ("味方の攻撃に一定確率で追撃", "FOLLOW_UP_FRIEND_ATTACK"),
        ("敵の攻撃を引き付ける", "SELF_TAUNT"),
        ("範囲(?:攻撃)?不可にする", "ENEMY_STATUS_DISABLE_AOE"),
    ];
    let main = if let Some((_, k)) = known.iter().find(|(p, _)| has(&s, p)) {
        (*k).into()
    } else if let Some(c) = re("敵を(毒|睡眠|暗闇|沈黙)状態にする").captures(&s) {
        format!(
            "ENEMY_STATUS_{}",
            match cap(&c, 1) {
                "毒" => "POISON",
                "睡眠" => "SLEEP",
                "暗闇" => "BLIND",
                _ => "SILENCE",
            }
        )
    } else if s.contains("蘇生") {
        main_level = hp;
        "FRIEND_ONE_REVIVE".into()
    } else if s.contains("HPを回復") && !s.contains("攻撃") {
        if s.contains("最もダメージが多い味方") {
            "FRIEND_MOST_DAMAGED_HEAL_HP"
        } else if has(&s, "味方全(?:体|員)") {
            "ALL_FRIEND_HEAL_HP"
        } else {
            "FRIEND_ONE_HEAL_HP"
        }
        .into()
    } else if has(&s.replace("攻撃力", ""), "攻撃|連撃|固定ダメージ") {
        let main = attack(&s);
        if s.contains("攻撃しつつHP回復") {
            effects.push("SELF_HEAL_HP".to_owned());
            sub_level = main_level;
            main_level = 0;
        }
        if has(&s, "与ダメ2倍|でダメージ2倍") {
            effects.push("DAMAGE_X2".into());
        }
        if let Some(m) = re("自身の(?:攻撃力・防御力|攻撃力|防御力)(?:を)?上昇").find(&s)
        {
            let buff = skill_stat(m.as_str());
            if buff != "UNKNOWN" {
                effects.push(buff);
                if let Some(n) = powers.get(1) {
                    sub_level = *n;
                }
            }
        }
        let c = cancel(&s);
        if !c.is_empty() {
            effects.push(c.into());
        }
        main
    } else {
        let main = skill_stat(&s);
        if main == "UNKNOWN" && !cancel(&s).is_empty() {
            cancel(&s).into()
        } else {
            main
        }
    };
    json!([main, effects.join("+"), main_level, sub_level, prob])
}
