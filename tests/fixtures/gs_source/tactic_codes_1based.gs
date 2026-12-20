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
