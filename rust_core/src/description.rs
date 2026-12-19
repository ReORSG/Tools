//! Japanese source-master description classifier; matches the legacy JS rule order.
use crate::{
    effect_dictionary::{normalize, Rule},
    masters::Kind,
    tactics, Result,
};
use regex::{Captures, Regex};
use serde_json::{json, Value};
use std::{
    cell::{OnceCell, RefCell},
    collections::{BTreeMap, HashMap},
    sync::Arc,
};
use unicode_normalization::UnicodeNormalization;
const POWER: &[&str] = &[
    "小",
    "中",
    "大",
    "特大",
    "超特大",
    "極大",
    "超極大",
    "超超極大",
];
const PROB: &[&str] = &["低", "中", "高", "超高", "超超高"];
const MAX_DESCRIPTION: usize = 16384;
// All callers use fixed authored patterns; each thread compiles each pattern once.
thread_local! {
    static STATIC_PATTERNS: RefCell<HashMap<&'static str, Arc<Regex>>> = RefCell::new(HashMap::new());
}
fn re(s: &'static str) -> Arc<Regex> {
    STATIC_PATTERNS.with_borrow_mut(|patterns| {
        patterns
            .entry(s)
            .or_insert_with(|| Arc::new(Regex::new(s).expect("static description pattern")))
            .clone()
    })
}
fn has(s: &str, p: &'static str) -> bool {
    re(p).is_match(s)
}
fn cap<'a>(c: &Captures<'a>, n: usize) -> &'a str {
    c.get(n).map_or("", |m| m.as_str())
}
fn level(s: &str, ls: &[&str]) -> usize {
    ls.iter().position(|x| *x == s).map_or(0, |i| i + 1)
}
fn attr(s: &str) -> &str {
    match s {
        "斬" => "SLASH",
        "打" => "STRIKE",
        "突" => "PIERCE",
        "遠" => "RANGED",
        _ => "UNKNOWN",
    }
}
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
fn stat(s: &str) -> &str {
    if has(s, "攻撃力[・･]防御力") {
        "ATK_DEF"
    } else if s.contains("攻撃力") {
        "ATK"
    } else if s.contains("防御力") {
        "DEF"
    } else {
        ""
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
fn csv_text(v: &Value) -> String {
    v.as_str().map_or_else(|| v.to_string(), str::to_owned)
}
struct PreparedRule {
    rule: Rule,
    compiled: OnceCell<Result<CompiledRule>>,
}

struct CompiledRule {
    regex: Regex,
    names: Vec<(&'static str, &'static [&'static str])>,
}

impl PreparedRule {
    fn compiled(&self, kind: Kind) -> Result<&CompiledRule> {
        self.compiled
            .get_or_init(|| compile_rule(kind, &self.rule))
            .as_ref()
            .map_err(Clone::clone)
    }
}

fn compile_rule(kind: Kind, rule: &Rule) -> Result<CompiledRule> {
    let tokens = re(r"\{(power2|power|probability)\}");
    let pattern = normalize(&rule.phrase);
    let mut names = vec![];
    let mut expr = String::from("^");
    let mut last = 0;
    for c in tokens.captures_iter(&pattern) {
        let Some(m) = c.get(0) else { continue };
        expr.push_str(&regex::escape(&pattern[last..m.start()]));
        let key = match cap(&c, 1) {
            "power" => "power",
            "power2" => "power2",
            "probability" => "probability",
            _ => unreachable!("fixed token pattern"),
        };
        let labels = if key == "probability" {
            PROB
        } else if kind == Kind::Skill {
            POWER
        } else {
            &POWER[..7]
        };
        let mut ordered = labels.to_vec();
        ordered.sort_by_key(|x| std::cmp::Reverse(x.len()));
        expr.push_str(&format!(
            "({})",
            ordered
                .iter()
                .map(|x| regex::escape(x))
                .collect::<Vec<_>>()
                .join("|")
        ));
        names.push((key, labels));
        last = m.end();
    }
    expr.push_str(&regex::escape(&pattern[last..]));
    expr.push('$');
    let regex = Regex::new(&expr).map_err(|error| error.to_string())?;
    Ok(CompiledRule { regex, names })
}

fn custom(kind: Kind, description: &str, rules: &[PreparedRule]) -> Result<Option<Value>> {
    let fields: &[&str] = match kind {
        Kind::Skill => &[
            "MainEffect",
            "SubEffect",
            "MainEffectLevel",
            "SubEffectLevel",
            "ProbabilityLevel",
        ],
        Kind::Ability => &["Effect", "Condition", "EffectLevel"],
        Kind::Tactics => &[
            "Target",
            "LimitType",
            "Limit",
            "Effect",
            "EffectLevel",
            "Talent",
        ],
        _ => return Err("辞書種別不正".into()),
    };
    if rules.is_empty() {
        return Ok(None);
    }
    let text = normalize(description);
    for rule in rules {
        let compiled = rule.compiled(kind)?;
        let Some(c) = compiled.regex.captures(&text) else {
            continue;
        };
        let mut levels = BTreeMap::new();
        let mut invalid = false;
        for (i, (name, labels)) in compiled.names.iter().enumerate() {
            let n = level(cap(&c, i + 1), labels);
            if levels.insert(*name, n).is_some_and(|old| old != n) {
                invalid = true;
            }
        }
        if invalid {
            continue;
        }
        let row: Vec<_> = fields
            .iter()
            .map(|f| {
                let mut v = rule.rule.values.get(*f).cloned().unwrap_or_default();
                for name in ["power", "power2", "probability"] {
                    v = v.replace(
                        &format!("{{{name}}}"),
                        &levels.get(name).copied().unwrap_or(0).to_string(),
                    );
                }
                if f.ends_with("Level") || ["Talent", "Limit"].contains(f) {
                    if let Ok(n) = v.parse::<u64>() {
                        return json!(n);
                    }
                }
                json!(v)
            })
            .collect();
        return Ok(Some(json!(row)));
    }
    Ok(None)
}
pub fn analyze(kind: Kind, description: &str, row: &[String], schema: &Value) -> Result<Value> {
    let rules = validated_rules(kind, schema)?;
    analyze_with_rules(kind, description, row, schema, &rules)
}

pub fn analyze_batch(kind: Kind, rows: &[Vec<String>], schema: &Value) -> Result<Vec<Value>> {
    if rows.len() > 200 {
        return Err("説明文解析は1回につき200件までです。".into());
    }
    let rules = validated_rules(kind, schema)?;
    rows.iter()
        .map(|row| {
            let description = row.get(2).ok_or("説明文の列がありません")?;
            analyze_with_rules(kind, description, row, schema, &rules)
        })
        .collect()
}

fn validated_rules(kind: Kind, schema: &Value) -> Result<Vec<PreparedRule>> {
    let rules: Vec<Rule> =
        serde_json::from_value(schema.get("dictionary_rules").cloned().unwrap_or(json!([])))
            .map_err(|e| e.to_string())?;
    Ok(crate::effect_dictionary::validate_rules(kind, &rules)?
        .into_iter()
        .map(|rule| PreparedRule {
            rule,
            compiled: OnceCell::new(),
        })
        .collect())
}

fn analyze_with_rules(
    kind: Kind,
    description: &str,
    row: &[String],
    schema: &Value,
    rules: &[PreparedRule],
) -> Result<Value> {
    if description.len() > MAX_DESCRIPTION || row.len() != kind.columns().len() {
        return Err("説明文長またはCSV列数不正".into());
    }
    let columns: &[usize] = match kind {
        Kind::Skill => &[3, 4, 5, 6, 7],
        Kind::Ability => &[3, 4, 5],
        Kind::Tactics => &[4, 5, 6, 7, 8, 9],
        _ => return Err("説明文解析対象外".into()),
    };
    let raw = custom(kind, description, rules)?.unwrap_or_else(|| match kind {
        Kind::Skill => skill(description),
        Kind::Ability => ability(description),
        _ => tactic(description),
    });
    let mut proposed = row.to_vec();
    for (i, c) in columns.iter().enumerate() {
        proposed[*c] = csv_text(&raw[i]);
    }
    let changes: Vec<_> = columns
        .iter()
        .copied()
        .filter(|i| proposed[*i] != row[*i])
        .collect();
    let mut warnings = vec![];
    let blank = description.trim().is_empty();
    if blank {
        warnings.push("説明文が空欄です。");
    }
    let defined = |field: &str, code: &str| {
        schema["choices"][field]
            .as_array()
            .is_some_and(|a| a.iter().any(|v| v == code))
    };
    match kind {
        Kind::Skill => {
            if raw[0] == "UNKNOWN" {
                warnings.push("主効果を分類できませんでした。");
            }
            if !defined("MainEffect", raw[0].as_str().unwrap_or("")) {
                warnings.push("主効果コードが現行マスターの定義にありません。");
            }
            if raw[1]
                .as_str()
                .is_some_and(|s| !s.is_empty() && s.split('+').any(|x| !defined("SubEffect", x)))
            {
                warnings.push("追加効果コードが現行マスターの定義にありません。");
            }
            if raw[2].as_u64().unwrap_or(0) > (if raw[0] == "FRIEND_ONE_REVIVE" { 3 } else { 7 }) {
                warnings.push("主効果段階がCSVの定義範囲外です。");
            }
            if raw[3].as_u64().unwrap_or(0) > 7 || raw[4].as_u64().unwrap_or(0) > 5 {
                warnings.push("追加効果または確率段階がCSVの定義範囲外です。");
            }
        }
        Kind::Ability => {
            if raw[0] == "UNKNOWN" || raw[1] == "UNKNOWN" {
                warnings.push("効果または条件を分類できませんでした。");
            }
            if !defined("Effect", raw[0].as_str().unwrap_or("")) {
                warnings.push("効果コードが現行マスターの定義にありません。");
            }
            if !defined("Condition", raw[1].as_str().unwrap_or("")) {
                warnings.push("条件コードが現行マスターの定義にありません。");
            }
            if raw[2].as_u64().unwrap_or(0) > 7 {
                warnings.push("効果段階がCSVの定義範囲外です。");
            }
        }
        Kind::Tactics => {
            let (t, e, l) = (csv_text(&raw[0]), csv_text(&raw[3]), csv_text(&raw[4]));
            let ts: Vec<_> = t.split('|').collect();
            let es: Vec<_> = e.split('|').collect();
            let ls: Vec<_> = l.split('|').collect();
            if e.contains("UNKNOWN") {
                warnings.push("効果を分類できませんでした。");
            }
            if t.is_empty() || e.is_empty() || ts.len() != es.len() || ts.len() != ls.len() {
                warnings.push("複合効果のTarget・Effect・EffectLevelの要素数が一致しません。");
            }
            if ts.iter().any(|s| !defined("Target", s)) {
                warnings.push("Targetに現行マスターで未定義のコードがあります。");
            }
            if ts.contains(&"SELF") {
                warnings.push("SELFには推定対象が含まれる可能性があります。");
            }
            if es.iter().enumerate().any(|(i, e)| {
                let k = tactics::effect_kind(e);
                let custom = schema["custom_effect_kinds"][*e].as_str();
                let Some(n) = ls.get(i).and_then(|s| s.parse::<u64>().ok()) else {
                    return true;
                };
                let control = custom == Some("control") || k == Some(tactics::EffectKind::Control);
                let chance = custom == Some("chance") || k == Some(tactics::EffectKind::Chance);
                n > (if chance { 5 } else { 7 })
                    || control && n != 0
                    || !defined("Effect", e) && k.is_none()
            }) {
                warnings.push("EffectまたはEffectLevelが現行マスターの定義外です。");
            }
            if raw[1] == "" && raw[2] != json!(0) && raw[2] != "" {
                warnings.push("LimitTypeを特定できません。");
            }
        }
        _ => {}
    }
    let safe = !blank && !warnings.iter().any(|w| !w.contains("SELFには推定対象"));
    Ok(
        json!({"kind":kind,"raw":raw,"columns":columns,"proposed":proposed,"changes":changes,"warnings":warnings,"safe":safe,"blank":blank}),
    )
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
