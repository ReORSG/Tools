'use strict';
/**
 * Description classifiers directly ported from user-provided GAS sources.
 * Original sources: skill_codes_1based(1).gs, tactic_codes_1based(1).gs, and passive_codes_1based(1).gs
 * Both GAS and master CSV use 1-based levels (0 = not detected).
 * Never subtract 1 or convert a missing level to a blank CSV cell.
 */
const MasterDescriptionParser = (() => {
/**
 * 説明文を5列 [主効果コード, 追加効果コード, 主効果段階, 追加効果段階, 確率段階] に変換します。
 * 使用例: =SKILL_CODES(A2) または =SKILL_CODES(A2:A500)
 * 段階値は1始まりとし、該当する段階がない場合は数値の0を返します。
 * 空欄の説明文は ['', '', 0, 0, 0] を返します。
 * 未対応の説明文は主効果コードに UNKNOWN を返します。
 * @param {string|Array<Array<string>>} descriptions 説明文または1列のセル範囲
 * @return {Array<Array<string|number>>} 5列の変換結果
 * @customfunction
 */
function SKILL_CODES(descriptions) {
  const rows = Array.isArray(descriptions) ? descriptions : [[descriptions]];
  return rows.map(row => parseSkill_(row[0]));
}

const SKILL_INVALID_LEVEL_ = 0;
const SKILL_LEVEL_OFFSET_ = 1;
const SKILL_CONFIG_ = Object.freeze({
  powers: Object.freeze(['小', '中', '大', '特大', '超特大', '極大', '超極大', '超超極大']),
  probabilities: Object.freeze(['低', '中', '高', '超高', '超超高']),
  attributes: Object.freeze({ '斬': 'SLASH', '打': 'STRIKE', '突': 'PIERCE', '遠': 'RANGED' }),
  statuses: Object.freeze({
    '毒': 'POISON', '睡眠': 'SLEEP', '暗闇': 'BLIND', '沈黙': 'SILENCE'
  })
});

/** 見つからない場合は0、見つかった場合は1からの段階値を返します。 */
function skillLevel_(value, levels) {
  const index = levels.indexOf(value);
  return index < 0 ? SKILL_INVALID_LEVEL_ : index + SKILL_LEVEL_OFFSET_;
}

function parseSkill_(input) {
  const blank = ['', '', SKILL_INVALID_LEVEL_, SKILL_INVALID_LEVEL_, SKILL_INVALID_LEVEL_];
  if (input === null || input === undefined || String(input).trim() === '') return blank;

  // 全角数字・記号を正規化し、表記揺れを最小限に統一します。
  const s = String(input).normalize('NFKC').replace(/\s+/g, '').replace(/[〜～]/g, '~');
  const powers = [...s.matchAll(/\[([^\]]+)\]/g)]
    .map(match => skillLevel_(match[1], SKILL_CONFIG_.powers))
    .filter(level => level !== SKILL_INVALID_LEVEL_);

  const probabilityMatch = s.match(/\[(超超高|超高|高|中|低)確率\]/);
  const probability = probabilityMatch
    ? skillLevel_(probabilityMatch[1], SKILL_CONFIG_.probabilities)
    : SKILL_INVALID_LEVEL_;
  const hpMatch = s.match(/\[HP(低|中|高|特大)\]/);
  const hpLevel = hpMatch
    ? skillLevel_(hpMatch[1], ['低','中','高','特大'])
    : SKILL_INVALID_LEVEL_;

  let main = 'UNKNOWN';
  const effects = [];
  let mainLevel = powers.length > 0 ? powers[0] : SKILL_INVALID_LEVEL_;
  let effectLevel = SKILL_INVALID_LEVEL_;

  // 防御力低下と攻撃力上昇が、同一の文章中に指定される特殊形式。
  const down = s.match(/防御力を(小|中|大|特大|超特大|極大|超極大|超超極大)低下/);
  const up = s.match(/攻撃力を(小|中|大|特大|超特大|極大|超極大|超超極大)上昇/);
  if (down && up) {
    return [
      'SELF_DEBUFF_DEF', 'SELF_BUFF_ATK',
      skillLevel_(down[1], SKILL_CONFIG_.powers),
      skillLevel_(up[1], SKILL_CONFIG_.powers),
      probability
    ];
  }

  // 「攻撃」を含む通常攻撃以外のスキルを先に分類します。
  if (/次の攻撃でダメージが上昇/.test(s)) {
    main = 'SELF_BUFF_NEXT_DAMAGE';
  } else if (/攻撃をカウンター/.test(s)) {
    main = 'SELF_COUNTER';
  } else if (/味方の攻撃に一定確率で追撃/.test(s)) {
    main = 'FOLLOW_UP_FRIEND_ATTACK';
  } else if (/敵の攻撃を引き付ける/.test(s)) {
    main = 'SELF_TAUNT';
  } else if (/範囲(?:攻撃)?不可にする/.test(s)) {
    main = 'ENEMY_STATUS_DISABLE_AOE';
  } else if (/敵を(?:毒|睡眠|暗闇|沈黙)状態にする/.test(s)) {
    const status = s.match(/敵を(毒|睡眠|暗闇|沈黙)状態にする/)[1];
    main = 'ENEMY_STATUS_' + SKILL_CONFIG_.statuses[status];
  } else if (/蘇生/.test(s)) {
    main = 'FRIEND_ONE_REVIVE';
    mainLevel = hpLevel;
  } else if (/HPを回復/.test(s) && !/攻撃/.test(s)) {
    main = /最もダメージが多い味方/.test(s)
      ? 'FRIEND_MOST_DAMAGED_HEAL_HP'
      : /味方全(?:体|員)/.test(s) ? 'ALL_FRIEND_HEAL_HP' : 'FRIEND_ONE_HEAL_HP';
  } else if (/(?:攻撃|連撃|固定ダメージ)/.test(s.replace(/攻撃力/g, ''))) {
    main = attackCode_(s);
    if (/攻撃しつつHP回復/.test(s)) {
      effects.push('SELF_HEAL_HP');
      effectLevel = mainLevel; // この形式の[小]などは回復量として扱います。
      mainLevel = SKILL_INVALID_LEVEL_;
    }
    if (/与ダメ2倍|でダメージ2倍/.test(s)) effects.push('DAMAGE_X2');

    // マッチ結果を確認してから使用します。
    const buffMatch = s.match(/自身の(?:攻撃力・防御力|攻撃力|防御力)(?:を)?上昇/);
    if (buffMatch) {
      const buff = statCode_(buffMatch[0]);
      if (buff !== 'UNKNOWN') {
        effects.push(buff);
        if (powers.length > 1) effectLevel = powers[1];
      }
    }
    const cancel = cancelCode_(s);
    if (cancel) effects.push(cancel);
  } else {
    const stat = statCode_(s);
    main = stat !== 'UNKNOWN' ? stat : (cancelCode_(s) || 'UNKNOWN');
  }

  return [main, effects.join('+'), mainLevel, effectLevel, probability];
}

function attackCode_(s) {
  let code;
  const hits = s.match(/(?:ランダム)?(\d+)(?:[~\-](\d+))?連(?:続)?(?:攻撃|撃|固定ダメージ)/);
  if (hits) {
    code = 'RND_' + hits[1] + (hits[2] ? '_' + hits[2] : '');
  } else if (/X字/.test(s)) {
    code = 'X_CROSS';
  } else if (/十字/.test(s)) {
    code = 'CROSS';
  } else if (/横一列/.test(s)) {
    code = 'H_LINE';
  } else if (/縦一列/.test(s)) {
    code = 'V_LINE';
  } else if (/敵全体/.test(s)) {
    code = 'ALL_ENEMY_ATTACK';
  } else if (/敵単体|敵1体|単体攻撃/.test(s)) {
    code = 'ENEMY_ONE_ATTACK';
  } else {
    return 'UNKNOWN';
  }

  if (/固定ダメージ/.test(s)) code = 'FLAT_' + code;
  if (/ダメージが増加する/.test(s)) code += '_RAMP';
  if (/宝箱優先/.test(s)) code += '_CHEST_BONUS';

  const advantage = s.match(/([斬打突遠])に強く([斬打突遠])に弱い/);
  if (advantage) {
    code += '_ADV_' + SKILL_CONFIG_.attributes[advantage[1]] +
      '_DIS_' + SKILL_CONFIG_.attributes[advantage[2]];
  }
  return code;
}

function statCode_(s) {
  const target = targetCode_(s);
  const stat = /攻撃力[・･]防御力/.test(s) ? 'ATK_DEF' :
    /攻撃力/.test(s) ? 'ATK' : /防御力/.test(s) ? 'DEF' : '';
  const operation = /上昇/.test(s) ? 'BUFF' : /低下/.test(s) ? 'DEBUFF' : '';
  return target && stat && operation ? [target, operation, stat].join('_') : 'UNKNOWN';
}

function targetCode_(s) {
  if (/自身/.test(s)) return 'SELF';
  if (/味方全(?:体|員)/.test(s)) return 'ALL_FRIEND';
  if (/敵全体/.test(s)) return 'ALL_ENEMY';
  const attribute = s.match(/(味方|敵)([斬打突遠])属性/);
  if (attribute) {
    return (attribute[1] === '味方' ? 'FRIEND' : 'ENEMY') + '_' +
      SKILL_CONFIG_.attributes[attribute[2]];
  }
  if (/敵単体|敵1体/.test(s)) return 'ENEMY_ONE';
  if (/味方1体|味方1人/.test(s)) return 'FRIEND_ONE';
  return '';
}

function cancelCode_(s) {
  if (/敵(?:ステータス上昇|強化|バフ)解除/.test(s)) return 'ENEMY_CANCEL_BUFF';
  if (/味方(?:ステータス低下|弱体|デバフ)解除/.test(s)) return 'FRIEND_CANCEL_DEBUFF';
  if (/味方(?:状態異常)解除/.test(s)) return 'FRIEND_CANCEL_ABNORMAL';
  return '';
}

/**
 * タクティクス説明文を E:J の6列へ変換します。
 * A=ID, B=Name, C=Description, D=TP, E=Target, F=LimitType,
 * G=Limit, H=Effect, I=EffectLevel, J=Talent
 * 使用例（E2）: =TACTIC_PARSE(C2:C500)
 *
 * 複数効果は Target / Effect / EffectLevel を | で1対1対応させます。
 * EffectLevel: 0=無効・未設定, 小=1, 中=2, 大=3, 特大=4,
 *              超特大=5, 極大=6, 超極大=7。
 *              確率は低=1, 中=2, 高=3, 超高=4, 超超高=5。
 * Limit: 時間・回数制限がない場合は数値の 0。
 * 未解析の効果は UNKNOWN、未記載レベルは数値の 0 とします。
 *
 * @param {string|Array<Array<string>>} descriptions C列の説明文（1列）
 * @return {Array<Array<string|number>>} 6列の変換結果
 * @customfunction
 */
function TACTIC_PARSE(descriptions) {
  const rows = Array.isArray(descriptions)
    ? (Array.isArray(descriptions[0]) ? descriptions : descriptions.map(x => [x]))
    : [[descriptions]];
  return rows.map(row => parseTactic_(row[0]));
}

const TACTIC_INVALID_LEVEL_ = 0;
const TACTIC_LEVEL_OFFSET_ = 1;
const TACTIC_NO_LIMIT_ = 0;

const TACTIC_CONFIG_ = Object.freeze({
  powers: Object.freeze(['小', '中', '大', '特大', '超特大', '極大', '超極大']),
  probabilities: Object.freeze(['低', '中', '高', '超高', '超超高']),
  attrTargets: Object.freeze({
    '斬': 'SLASH', '打': 'STRIKE', '突': 'PIERCE', '遠': 'RANGED'
  }),
  separator: '|'
});

// 語彙とコードの対応表。名称変更時はこの定義を編集してください。
const TACTIC_STAT_NAMES_ = Object.freeze({
  '攻撃力': 'ATK', '防御力': 'DEF', '速度': 'SPEED',
  'スキル発動率': 'SKILL_RATE', '最大TP': 'MAX_TP', 'TP': 'TP',
  '獲得ポイント': 'POINTS', 'バトル獲得スコア': 'BATTLE_SCORE',
  '騎士団戦獲得スコア': 'GUILD_BATTLE_SCORE',
  '騎士団戦スコア': 'GUILD_BATTLE_SCORE', '騎士団スコア': 'GUILD_SCORE',
  '強襲率': 'SURPRISE_RATE', '強襲CB率': 'SURPRISE_CB_RATE',
  '城強度Lv': 'CASTLE_LV', '城の強度Lv': 'CASTLE_LV',
  'キリ番CB最大値': 'KIRIBAN_CB_CAP',
  '攻撃される確率': 'BEING_TARGETED_RATE', 'ヘイト': 'HATE'
});
const TACTIC_COMBINED_STATS_ = Object.freeze({
  '攻撃力・速度': Object.freeze(['攻撃力', '速度']),
  '攻撃力・スキル発動率': Object.freeze(['攻撃力', 'スキル発動率'])
});

function parseTactic_(input) {
  const empty = ['', '', TACTIC_NO_LIMIT_, '', TACTIC_INVALID_LEVEL_, 0];
  if (input === null || input === undefined || String(input).trim() === '') {
    return empty;
  }

  // 正規化は文字種と表記揺れのみに限定します。
  const original = String(input).normalize('NFKC').replace(/\s+/g, '')
    .replace(/アップ/g, 'UP')
    .replace(/＆/g, '&')
    .replace(/攻撃力、スキル発動率/g, '攻撃力・スキル発動率')
    .replace(/攻防/g, '攻・防');
  const talent = /ユニット1体をタレント状態にする/.test(original) ? 1 : 0;
  // タレントの直後にある(5分間)も全体の制限として扱います。
  const limitMatches = [...original.matchAll(/\((?:バトル)?(\d+)(分間|回)\)/g)];
  const selected = limitMatches[0];
  const limitType = selected ? (selected[2] === '分間' ? 'Time' : 'Count') : '';
  const limit = selected ? Number(selected[1]) : TACTIC_NO_LIMIT_;

  const source = original.replace(
    /(?:[&・、])?ユニット1体をタレント状態にする(?:\(\d+分間\))?/g,
    ''
  );

  // (バトル8回) / (3回) はCount、(5分間) はTime。 (20)等は回復量です。
  const text = source.replace(/\((?:バトル)?\d+(?:分間|回)\)/g, '');

  const effects = [];
  const claimed = [];

  function isClaimed_(start, end) {
    return claimed.some(range => start < range.end && end > range.start);
  }

  function emit_(start, end, effect, level, target, isSpecial) {
    if (!effect) return;
    const validLevel = Number.isInteger(level) && level > TACTIC_INVALID_LEVEL_
      ? level : TACTIC_INVALID_LEVEL_;
    effects.push({start, order: effects.length, effect, level: validLevel,
      target: target || targetForTactic_(text, effect)});
    if (isSpecial) claimed.push({start, end});
  }

  function eachMatch_(regex, callback) {
    for (const match of text.matchAll(regex)) {
      if (!isClaimed_(match.index, match.index + match[0].length)) callback(match);
    }
  }

  // 2つの対象パラメータに同一の段階を適用する記述です。
  eachMatch_(/強襲CBの発生確率・強襲時獲得ポイント(超極大|超特大|特大|極大|小|中|大)?UP/g, match => {
    const level = powerLevel_(match[1]);
    emit_(match.index, match.index + match[0].length, 'BUFF_SURPRISE_CB_RATE', level, 'SELF', true);
    emit_(match.index, match.index + match[0].length, 'BUFF_SURPRISE_CB_POINTS', level, 'SELF', false);
  });

  eachMatch_(/敵からの最初の通常攻撃ダメージを0にする/g, match => {
    emit_(match.index, match.index + match[0].length, 'BLOCK_FIRST_NORMAL_ATK', TACTIC_INVALID_LEVEL_, 'SELF', true);
  });
  eachMatch_(/強襲(?:が発生)?無効/g, match => {
    emit_(match.index, match.index + match[0].length, 'BLOCK_SURPRISE', TACTIC_INVALID_LEVEL_, 'SELF', true);
  });
  eachMatch_(/回避発動\[(超超高|超高|高|中|低)確率\]/g, match => {
    emit_(match.index, match.index + match[0].length,
      'EVADE_CHANCE', probabilityLevel_(match[1]), 'SELF', true);
  });

  // 生存ユニットの確率付き全回復。レベルは確率段階です。
  eachMatch_(/(斬|打|突|遠)属性の生存ユニットのHPを(超超高|超高|高|中|低)確率で全回復/g, match => {
    const target = 'ALLY_ALIVE_' + TACTIC_CONFIG_.attrTargets[match[1]];
    emit_(match.index, match.index + match[0].length,
      'RECOVER_HP_FULL_CHANCE', probabilityLevel_(match[2]), target, true);
  });

  // 復帰系。レベルは確率段階です。条件「全滅時のみ」は効果コードに残します。
  eachMatch_(/(超超高|超高|高|中|低)確率で(戦闘不能ユニット|(?:斬|打|突|遠)属性のユニット|パーティ全員)を復帰/g, match => {
    const target = reviveTarget_(match[2]);
    const effect = match[2] === 'パーティ全員' && /全滅時のみ使用可/.test(text)
      ? 'REVIVE_ALL_ON_PARTY_WIPE_CHANCE' : 'REVIVE_CHANCE';
    emit_(match.index, match.index + match[0].length,
      effect, probabilityLevel_(match[1]), target, true);
  });

  // 数値(20)/(30)/(40)は「回数制限」ではなく回復量なのでEffectに保持します。
  eachMatch_(/BPを(超極大|超特大|特大|極大|小|中|大)回復\((\d+)\)/g, match => {
    emit_(match.index, match.index + match[0].length,
      'RECOVER_BP_FIXED_' + Number(match[2]), powerLevel_(match[1]), 'GUILD_ALL', true);
  });

  eachMatch_(/タクティクスを事前に予約できる/g, match => {
    emit_(match.index, match.index + match[0].length, 'RESERVE_TACTICS', TACTIC_INVALID_LEVEL_, 'SELF', true);
  });

  // パラメータUP / DOWN。並列表記は同じ段階で複数の効果に分割します。
  const statRegex = /(攻撃力・スキル発動率|攻撃力・防御力|攻撃力・速度|スキル発動率|キリ番CB最大値|騎士団戦獲得スコア|バトル獲得スコア|騎士団戦スコア|騎士団スコア|強襲CB率|強襲率|城の強度Lv|城強度Lv|攻撃される確率|最大TP|獲得ポイント|攻・防|攻撃力|防御力|速度|ヘイト|TP)(?:が|を)?(超極大|超特大|特大|極大|小|中|大)?(UP|DOWN)/g;
  eachMatch_(statRegex, match => {
    const codes = statEffectCodes_(match[1], match[3]);
    const level = powerLevel_(match[2]);
    const prefix = eventPrefix_(text, match.index);
    const target = targetForTactic_(text, match[1]);
    codes.forEach(code => {
      emit_(match.index, match.index + match[0].length,
        prefix + code, level, target, false);
    });
  });

  // HP / BP / TP 回復。各段階を個別に保持します。
  eachMatch_(/(HP|BP|TP)(?:が|を)?(超極大|超特大|特大|極大|小|中|大)回復/g, match => {
    const stat = match[1];
    const target = stat === 'HP'
      ? (/生存ユニット/.test(text) ? 'ALLY_ALIVE_ALL' : targetForTactic_(text, stat))
      : targetForTactic_(text, stat);
    emit_(match.index, match.index + match[0].length,
      eventPrefix_(text, match.index) + 'RECOVER_' + stat, powerLevel_(match[2]), target, false);
  });

  // どの規則にも該当しなかったものは、確認可能な識別子を返します。
  if (effects.length === 0) {
    return [targetForTactic_(text, ''), limitType, limit, 'UNKNOWN', TACTIC_INVALID_LEVEL_, talent];
  }

  effects.sort((a, b) => a.start - b.start || a.order - b.order);
  const sep = TACTIC_CONFIG_.separator;
  const targets = effects.map(x => x.target).join(sep);
  const effectCodes = effects.map(x => x.effect).join(sep);
  const levels = effects.length === 1
    ? effects[0].level
    : effects.map(x => String(x.level)).join(sep);
  return [targets, limitType, limit, effectCodes, levels, talent];
}

function powerLevel_(label) {
  if (!label) return TACTIC_INVALID_LEVEL_;
  const pos = TACTIC_CONFIG_.powers.indexOf(label);
  return pos < 0 ? TACTIC_INVALID_LEVEL_ : pos + TACTIC_LEVEL_OFFSET_;
}

function probabilityLevel_(label) {
  if (!label) return TACTIC_INVALID_LEVEL_;
  const pos = TACTIC_CONFIG_.probabilities.indexOf(label);
  return pos < 0 ? TACTIC_INVALID_LEVEL_ : pos + TACTIC_LEVEL_OFFSET_;
}

function reviveTarget_(part) {
  if (part === 'パーティ全員') return 'PARTY_ALL';
  if (part === '戦闘不能ユニット') return 'ALLY_KO_ALL';
  const attr = part.match(/^(斬|打|突|遠)属性/);
  return attr ? 'ALLY_KO_' + TACTIC_CONFIG_.attrTargets[attr[1]] : 'ALLY_KO_ALL';
}

function targetForTactic_(text, effectPart) {
  if (/城強度Lv/.test(effectPart) && /対戦騎士団/.test(text)) return 'ENEMY_CASTLE';
  if (/城の強度Lv/.test(effectPart)) return 'OWN_CASTLE';
  if (/騎士団戦スコア|騎士団スコア/.test(effectPart)) return 'GUILD_ALL';
  if (/騎士団員のTP/.test(text)) return 'GUILD_OTHERS';
  if (/対戦騎士団全体/.test(text)) return 'ENEMY_GUILD_ALL';
  if (/対戦相手のユニット/.test(text)) return 'ENEMY_UNITS';
  if (/騎士団全体|騎士団全員/.test(text)) return 'GUILD_ALL';
  if (/パーティ全体|パーティの|パーティ全員/.test(text)) return 'PARTY_ALL';
  if (/生存ユニット/.test(text)) return 'ALLY_ALIVE_ALL';
  return 'SELF';
}

// 順序で区別が必要な条件だけをEffect側に明示します。
function eventPrefix_(text, matchIndex) {
  if (/バトルで敵を全滅すると/.test(text)) return 'ON_ENEMY_WIPE_';
  if (/攻撃回数が多いほど/.test(text)) return 'SCALE_ATTACK_COUNT_';
  if (/キリ番CB時/.test(text)) return 'ON_KIRIBAN_CB_';
  if (/^CB時/.test(text)) return 'ON_CB_';
  const defensiveIndex = text.indexOf('迎撃時');
  if (defensiveIndex >= 0 && matchIndex > defensiveIndex) return 'ON_DEFENSE_';
  const battleIndex = text.indexOf('バトル時');
  if (battleIndex >= 0 && matchIndex > battleIndex) return 'ON_BATTLE_';
  if (/バトルで獲得する/.test(text)) return 'ON_BATTLE_';
  return '';
}

function statEffectCodes_(stat, direction) {
  const prefix = direction === 'DOWN' ? 'DEBUFF_' : 'BUFF_';
  // 攻・防はセットで専用の効果名にまとめます。
  if (stat === '攻・防' || stat === '攻撃力・防御力') {
    return [prefix + 'ATK_DEF'];
  }
  const pieces = TACTIC_COMBINED_STATS_[stat] || [stat];
  return pieces.map(x => prefix + (TACTIC_STAT_NAMES_[x] || 'UNKNOWN'));
}



// The original PASSIVE_PARSE implementation is kept verbatim for parity.
/**
 * パッシブスキル説明文を Effect / Condition / EffectLevel の3列に変換します。
 * A=ID, B=Name, C=Description, D=Effect, E=Condition, F=EffectLevel
 * GoogleスプレッドシートのD2: =PASSIVE_PARSE(C2:C500)
 *
 * EffectLevel（強度）: 0=無効、 小=1, 中=2, 大=3, 特大=4, 超特大=5, 極大=6, 超極大=7
 * EffectLevel（確率）: 0=無効、 低確率=1, 中確率=2, 高確率=3, 超高確率=4, 超超高確率=5
 * Condition は「発動・適用の条件」、Effect は「対象を含む効果コード」です。
 * 認識できない説明文 / レベルの種類は Effect=UNKNOWN、Condition=UNKNOWN、EffectLevel=0 とします。
 * 空欄の説明文は EffectとConditionを空欄、EffectLevelを0にします。
 *
 * @param {string|Array<Array<string>>} descriptions C列の説明文、または単一セル
 * @return {Array<Array<string|number>>} [Effect, Condition, EffectLevel]の3列
 * @customfunction
 */
function PASSIVE_PARSE(descriptions) {
  const rows = Array.isArray(descriptions)
    ? (Array.isArray(descriptions[0]) ? descriptions : descriptions.map(value => [value]))
    : [[descriptions]];
  return rows.map(row => parsePassiveDescription_(row[0]));
}

const PASSIVE_CONFIG_ = Object.freeze({
  power: Object.freeze(['小', '中', '大', '特大', '超特大', '極大', '超極大']),
  probability: Object.freeze(['低確率', '中確率', '高確率', '超高確率', '超超高確率']),
  unknown: 'UNKNOWN',
  invalidLevel: 0,
  levelOffset: 1
});

// ルールの順番とコード名は編集可能です。すべての正規表現を全文一致にします。
// kind: power=効果の強度、probability=発動確率。
const PASSIVE_RULES_ = Object.freeze([
  {
    pattern: /^戦闘中、自身の(攻撃力・防御力|攻撃力|防御力)が常時上昇$/u,
    kind: 'power',
    condition: 'ALWAYS',
    effect: match => 'SELF_BUFF_' + passiveStatCode_(match[1])
  },
  {
    pattern: /^ピンチ時に自身の攻撃力が上昇$/u,
    kind: 'power', condition: 'ON_SELF_PINCH', effect: 'SELF_BUFF_ATK'
  },
  {
    pattern: /^HP最大時に通常攻撃ダメージが増加$/u,
    kind: 'power', condition: 'ON_SELF_HP_FULL', effect: 'SELF_BUFF_NORMAL_ATTACK_DAMAGE'
  },
  {
    pattern: /^戦闘不能の味方が多いほど(攻撃力|防御力)が上昇$/u,
    kind: 'power', condition: 'SCALE_WITH_ALLY_KO_COUNT',
    effect: match => 'SELF_BUFF_' + passiveStatCode_(match[1])
  },
  {
    pattern: /^自身の戦闘不能時、(味方1体|味方全体|敵1体|敵全体)の(攻撃力|防御力)が(上昇|低下)$/u,
    kind: 'power', condition: 'ON_SELF_KO',
    effect: match => {
      const targets = Object.freeze({
        '味方1体': 'FRIEND_ONE', '味方全体': 'ALL_FRIEND',
        '敵1体': 'ENEMY_ONE', '敵全体': 'ALL_ENEMY'
      });
      const action = match[3] === '上昇' ? 'BUFF' : 'DEBUFF';
      return `${targets[match[1]]}_${action}_${passiveStatCode_(match[2])}`;
    }
  },
  {
    pattern: /^敵の防御力を無視した攻撃を行う$/u,
    kind: 'probability', condition: 'ON_ATTACK', effect: 'IGNORE_ENEMY_DEF'
  },
  {
    pattern: /^敵単体に与える攻撃ダメージが2倍になる$/u,
    kind: 'probability', condition: 'ON_ATTACK', effect: 'ENEMY_ONE_DAMAGE_X2'
  },
  {
    pattern: /^味方の攻撃に合わせて追加攻撃を行う$/u,
    kind: 'probability', condition: 'ON_ALLY_ATTACK', effect: 'FOLLOW_UP_ATTACK'
  },
  {
    pattern: /^ピンチ状態にある敵を優先的に攻撃する$/u,
    kind: 'probability', condition: 'ON_ATTACK', effect: 'PRIORITIZE_PINCH_ENEMY'
  },
  {
    pattern: /^防御力が低下している敵を優先的に攻撃する$/u,
    kind: 'probability', condition: 'ON_ATTACK', effect: 'PRIORITIZE_DEF_DOWN_ENEMY'
  },
  {
    pattern: /^敵の挑発効果を無視し、別の敵を攻撃する$/u,
    kind: 'probability', condition: 'ON_ATTACK', effect: 'IGNORE_ENEMY_TAUNT'
  },
  {
    pattern: /^敵の回避効果を無効化して攻撃する$/u,
    kind: 'probability', condition: 'ON_ATTACK', effect: 'IGNORE_ENEMY_EVASION'
  },
  {
    pattern: /^敵の反撃効果を無効化して攻撃する$/u,
    kind: 'probability', condition: 'ON_ATTACK', effect: 'IGNORE_ENEMY_COUNTER'
  },
  {
    pattern: /^固定ダメージ系スキルの威力が上昇$/u,
    kind: 'power', condition: 'ALWAYS', effect: 'SELF_BUFF_FLAT_SKILL_DAMAGE'
  },
  {
    pattern: /^敵からの攻撃を回避する$/u,
    kind: 'probability', condition: 'ON_ENEMY_ATTACK', effect: 'SELF_EVADE'
  },
  {
    pattern: /^敵からの攻撃に対して反撃する$/u,
    kind: 'probability', condition: 'ON_ENEMY_ATTACK', effect: 'SELF_COUNTER'
  },
  {
    pattern: /^敵からの攻撃を回避し、反撃する$/u,
    kind: 'probability', condition: 'ON_ENEMY_ATTACK', effect: 'SELF_EVADE_COUNTER'
  },
  {
    pattern: /^自身の戦闘不能時に反撃する$/u,
    kind: 'probability', condition: 'ON_SELF_KO', effect: 'SELF_COUNTER'
  },
  {
    pattern: /^ピンチ状態にある味方をかばう$/u,
    kind: 'probability', condition: 'ON_FRIEND_PINCH', effect: 'COVER_FRIEND'
  },
  {
    pattern: /^ダメージを自身1体で引き受ける$/u,
    kind: 'probability', condition: 'ON_INCOMING_DAMAGE', effect: 'SELF_TAKE_ALL_DAMAGE'
  },
  {
    pattern: /^戦闘不能になるダメージを受けた際、HP1で生存する$/u,
    kind: 'probability', condition: 'ON_LETHAL_DAMAGE', effect: 'SELF_SURVIVE_HP1'
  },
  {
    pattern: /^攻撃時に敵へ(昏睡状態|毒状態|範囲攻撃不可状態|暗闇状態)を付与する$/u,
    kind: 'probability', condition: 'ON_ATTACK',
    effect: match => {
      const statuses = Object.freeze({
        '昏睡状態': 'COMA', '毒状態': 'POISON',
        '範囲攻撃不可状態': 'NO_AREA_ATTACK', '暗闇状態': 'BLIND'
      });
      return 'ENEMY_INFLICT_' + statuses[match[1]];
    }
  },
  {
    pattern: /^(沈黙状態|範囲攻撃不可状態|暗闇状態)の付与を回避する$/u,
    kind: 'probability', condition: 'ON_STATUS_INFLICT_ATTEMPT',
    effect: match => {
      const statuses = Object.freeze({
        '沈黙状態': 'SILENCE', '範囲攻撃不可状態': 'NO_AREA_ATTACK',
        '暗闇状態': 'BLIND'
      });
      return 'SELF_RESIST_' + statuses[match[1]];
    }
  },
  {
    pattern: /^自身の戦闘不能時に味方のHPを回復する$/u,
    kind: 'probability', condition: 'ON_SELF_KO', effect: 'FRIEND_HEAL_HP'
  },
  {
    pattern: /^一定時間ごとに自身のHPを回復する$/u,
    kind: 'power', condition: 'PERIODIC', effect: 'SELF_HEAL_HP'
  },
  {
    pattern: /^騎士団戦のCB時に自身の攻撃力が上昇$/u,
    kind: 'power', condition: 'ON_GUILD_CB', effect: 'SELF_BUFF_ATK'
  },
  {
    pattern: /^騎士団戦のCB時に与えるダメージが2倍になる$/u,
    kind: 'probability', condition: 'ON_GUILD_CB', effect: 'SELF_DAMAGE_X2'
  },
  {
    pattern: /^クエストで獲得する(エピソードpt|ゴールド)が増加$/u,
    kind: 'power', condition: 'ON_QUEST_REWARD',
    effect: match => match[1] === 'エピソードpt'
      ? 'BUFF_QUEST_EPISODE_PT' : 'BUFF_QUEST_GOLD'
  }
]);

function passiveStatCode_(label) {
  const codes = Object.freeze({
    '攻撃力': 'ATK', '防御力': 'DEF', '攻撃力・防御力': 'ATK_DEF'
  });
  return codes[label] || PASSIVE_CONFIG_.unknown;
}

function parsePassiveDescription_(input) {
  if (input === null || input === undefined || String(input).trim() === '') {
    return ['', '', PASSIVE_CONFIG_.invalidLevel];
  }

  // NFKCで全角［］と英数字を正規化。句読点の差も吸収します。
  const normalized = String(input).normalize('NFKC')
    .replace(/\s+/gu, '')
    .replace(/，/gu, '、')
    .replace(/攻撃力及び防御力/gu, '攻撃力・防御力');

  const levelMatch = normalized.match(/\[([^\[\]]+)\]$/u);
  if (!levelMatch) {
    return [PASSIVE_CONFIG_.unknown, PASSIVE_CONFIG_.unknown, PASSIVE_CONFIG_.invalidLevel];
  }

  const description = normalized.slice(0, -levelMatch[0].length);
  const label = levelMatch[1];
  for (const rule of PASSIVE_RULES_) {
    const match = description.match(rule.pattern);
    if (!match) continue;
    const levelLabels = PASSIVE_CONFIG_[rule.kind];
    const level = levelLabels.indexOf(label);
    if (level < 0) {
      // 説明文の意味とレベル表記が整合しない場合は未対応として検出します。
      return [PASSIVE_CONFIG_.unknown, PASSIVE_CONFIG_.unknown, PASSIVE_CONFIG_.invalidLevel];
    }
    const effect = typeof rule.effect === 'function' ? rule.effect(match) : rule.effect;
    return [effect, rule.condition, level + PASSIVE_CONFIG_.levelOffset];
  }

  // 誤認識防止のため部分一致からの推定は行いません。
  return [PASSIVE_CONFIG_.unknown, PASSIVE_CONFIG_.unknown, PASSIVE_CONFIG_.invalidLevel];
}

// Customizable, *whole-description* rules are evaluated before the original
// GAS-compatible parsers. Only literals and named rank placeholders are allowed;
// a dictionary entry is never interpreted as arbitrary JavaScript or raw regex.
const CUSTOM_POWER_LABELS_ = Object.freeze(['小','中','大','特大','超特大','極大','超極大']);
const CUSTOM_PROBABILITY_LABELS_ = Object.freeze(['低','中','高','超高','超超高']);
const CUSTOM_TOKENS_ = Object.freeze({
  power: CUSTOM_POWER_LABELS_, power2: CUSTOM_POWER_LABELS_,
  probability: CUSTOM_PROBABILITY_LABELS_,
});
function normalizeDictionaryPhrase_(value) {
  return String(value??'').normalize('NFKC').replace(/\s+/gu,'').replace(/[〜～]/gu,'~');
}
function matchDictionaryRule_(pattern, source, kind) {
  const tokens=kind==='skill'?{...CUSTOM_TOKENS_,power:SKILL_CONFIG_.powers,power2:SKILL_CONFIG_.powers}:CUSTOM_TOKENS_;
  const text=normalizeDictionaryPhrase_(pattern), names=[], chunks=[];
  const token=/\{(power2|power|probability)\}/g;
  let last=0, match;
  const escapeRe=literal=>literal.replace(/[.*+?^${}()|[\]\\]/g,'\\$&');
  while((match=token.exec(text))!==null){
    chunks.push(escapeRe(text.slice(last,match.index)));
    const name=match[1];names.push(name);
    chunks.push('('+tokens[name].slice().sort((a,b)=>b.length-a.length).map(escapeRe).join('|')+')');
    last=token.lastIndex;
  }
  chunks.push(escapeRe(text.slice(last)));
  const expression=new RegExp('^'+chunks.join('')+'$','u');
  const found=normalizeDictionaryPhrase_(source).match(expression);
  if(!found)return null;
  const levels={};
  names.forEach((name,i)=>{
    const n=tokens[name].indexOf(found[i+1])+1;
    if(levels[name]!==undefined && levels[name]!==n)levels.invalid=true;
    levels[name]=n;
  });
  return levels.invalid?null:levels;
}
function customResult_(kind, description, schema) {
  const rules=schema?.dictionary_rules||[];
  for(const rule of rules){
    const levels=matchDictionaryRule_(rule.phrase,description,kind);
    if(!levels)continue;
    const fields=kind==='skill'?
      ['MainEffect','SubEffect','MainEffectLevel','SubEffectLevel','ProbabilityLevel']:
      kind==='ability'?['Effect','Condition','EffectLevel']:
      ['Target','LimitType','Limit','Effect','EffectLevel','Talent'];
    const values=fields.map(name=>{
      let value=String(rule.values[name]??'');
      value=value.replace(/\{(power2|power|probability)\}/g,(_,key)=>String(levels[key]??0));
      if((name.endsWith('Level')||name==='Talent'||name==='Limit') && /^\d+$/.test(value))return Number(value);
      return value;
    });
    return values;
  }
  return null;
}

const ABILITY_COLUMNS_ = Object.freeze([3,4,5]);
const SKILL_COLUMNS_ = Object.freeze([3,4,5,6,7]);
const TACTIC_COLUMNS_ = Object.freeze([4,5,6,7,8,9]);
const SKILL_MAIN_INDEX_ = 3;
const SKILL_SUB_INDEX_ = 4;
const TACTIC_EFFECT_INDEX_ = 7;

function toCsvLevel_(value) {
  // Preserve GAS ranks exactly; 0 is the explicit unspecified sentinel.
  if (value === '' || value == null) return '0';
  if (!Number.isSafeInteger(value) || value < 0) throw new Error('段階値が不正です。');
  return String(value);
}
function toCsvTacticLevels_(raw) {
  if (typeof raw === 'number') return toCsvLevel_(raw);
  return String(raw).split('|').map(value => {
    if (!/^[0-9]+$/.test(value)) throw new Error('複合効果の段階値が不正です。');
    return toCsvLevel_(Number(value));
  }).join('|');
}
function analyze(kind, description, row, schema) {
  if (kind !== 'skill' && kind !== 'ability' && kind !== 'tactics') throw new Error('未対応のマスターです。');
  if (!Array.isArray(row) || !schema || !Array.isArray(schema.columns)) throw new Error('CSVの列情報がありません。');
  const columns = kind === 'skill' ? SKILL_COLUMNS_ : kind === 'ability' ? ABILITY_COLUMNS_ : TACTIC_COLUMNS_;
  if (row.length !== schema.columns.length) throw new Error('CSVの列数が一致しません。');
  const custom = customResult_(kind, description, schema);
  const raw = custom || (kind === 'skill' ? SKILL_CODES(description)[0] : kind === 'ability' ? PASSIVE_PARSE(description)[0] : TACTIC_PARSE(description)[0]);
  const result = kind === 'skill'
    ? [raw[0], raw[1], toCsvLevel_(raw[2]), toCsvLevel_(raw[3]), toCsvLevel_(raw[4])]
    : kind === 'ability' ? [raw[0], raw[1], toCsvLevel_(raw[2])]
    : [raw[0], raw[1], String(raw[2]), raw[3], toCsvTacticLevels_(raw[4]), String(raw[5])];
  const proposed = row.slice();
  columns.forEach((column, i) => { proposed[column] = String(result[i]); });
  const warnings = [];
  const blank = String(description ?? '').trim() === '';
  if (blank) warnings.push('説明文が空欄です。');
  if (kind === 'skill') {
    if (raw[0] === 'UNKNOWN') warnings.push('主効果を分類できませんでした。');
    if (!(schema.choices.MainEffect || []).includes(raw[0])) warnings.push('主効果コードが現行マスターの定義にありません。');
    if (raw[1] && raw[1].split('+').some(x => !(schema.choices.SubEffect || []).includes(x))) {
      warnings.push('追加効果コードが現行マスターの定義にありません。');
    }
    if (Number(raw[2]) > (raw[0] === 'FRIEND_ONE_REVIVE' ? 3 : 7)) warnings.push('主効果段階がCSVの定義範囲外です。');
    if (Number(raw[3]) > 7 || Number(raw[4]) > 5) warnings.push('追加効果または確率段階がCSVの定義範囲外です。');
  } else if (kind === 'ability') {
    if (raw[0] === 'UNKNOWN' || raw[1] === 'UNKNOWN') warnings.push('効果または条件を分類できませんでした。');
    if (!(schema.choices.Effect || []).includes(raw[0])) warnings.push('効果コードが現行マスターの定義にありません。');
    if (!(schema.choices.Condition || []).includes(raw[1])) warnings.push('条件コードが現行マスターの定義にありません。');
    if (!Number.isSafeInteger(raw[2]) || raw[2] < 0 || raw[2] > 7) warnings.push('効果段階がCSVの定義範囲外です。');
  } else {
    const targets = String(raw[0]).split('|');
    const effects = String(raw[3]).split('|');
    const levels = String(raw[4]).split('|');
    if (raw[3] === 'UNKNOWN' || raw[3].includes('UNKNOWN')) warnings.push('効果を分類できませんでした。');
    if (!raw[0] || !raw[3] || targets.length !== effects.length || targets.length !== levels.length) {
      warnings.push('複合効果のTarget・Effect・EffectLevelの要素数が一致しません。');
    }
    if (targets.some(x => !(schema.choices.Target || []).includes(x))) warnings.push('Targetに現行マスターで未定義のコードがあります。');
    if (targets.includes('SELF')) warnings.push('SELFには推定対象が含まれる可能性があります。');
    if (effects.some((code, index) => {
      // The schema exposes common suggestions only. This approximation is
      // deliberately conservative; final validation is performed by server.
      const bare = code.replace(/^(ON_ENEMY_WIPE_|ON_KIRIBAN_CB_|ON_CB_|ON_DEFENSE_|ON_BATTLE_|SCALE_ATTACK_COUNT_)/, '');
      const level = Number(levels[index]);
      if (!Number.isSafeInteger(level) || level < 0 || level > (bare.endsWith('_CHANCE') ? 5 : 7)) return true;
      if ((/^(BLOCK_SURPRISE|BLOCK_FIRST_NORMAL_ATK|RESERVE_TACTICS)$/.test(bare) || schema.custom_effect_kinds?.[code] === 'control') && level !== 0) return true;
      if (schema.custom_effect_kinds?.[code] === 'chance' && level > 5) return true;
      return !(schema.choices.Effect || []).includes(code) &&
        !(schema.choices.Effect || []).includes(bare) &&
        !/^(BUFF|DEBUFF)_(ATK|DEF|ATK_DEF|SPEED|SKILL_RATE|MAX_TP|TP|POINTS|BATTLE_SCORE|GUILD_SCORE|GUILD_BATTLE_SCORE|SURPRISE_RATE|SURPRISE_CB_RATE|SURPRISE_CB_POINTS|CASTLE_LV|KIRIBAN_CB_CAP|BEING_TARGETED_RATE|HATE)$/.test(bare) &&
        !/^(RECOVER_HP|RECOVER_BP|RECOVER_TP|EVADE_CHANCE|BLOCK_SURPRISE|BLOCK_FIRST_NORMAL_ATK|RECOVER_BP_FIXED_(20|30|40)|RECOVER_HP_FULL_CHANCE|REVIVE_CHANCE|REVIVE_ALL_ON_PARTY_WIPE_CHANCE|RESERVE_TACTICS)$/.test(bare);
    })) warnings.push('EffectまたはEffectLevelが現行マスターの定義外です。');
    if (raw[1] === '' && raw[2] !== 0 && raw[2] !== '') warnings.push('LimitTypeを特定できません。');
  }
  return Object.freeze({kind, raw, columns, proposed, changes:columns.filter(i => String(row[i]) !== String(proposed[i])), warnings, safe:!blank && !warnings.some(w => !w.includes('SELFには推定対象')), blank});
}
return Object.freeze({analyze, SKILL_CODES, TACTIC_PARSE, PASSIVE_PARSE});
})();
