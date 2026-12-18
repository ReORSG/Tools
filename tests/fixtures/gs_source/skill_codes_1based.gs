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
  powers: Object.freeze(['小', '中', '大', '特大', '超特大', '極大', '超極大']),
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
  const hpMatch = s.match(/\[HP(低|中|高)\]/);
  const hpLevel = hpMatch
    ? skillLevel_(hpMatch[1], SKILL_CONFIG_.probabilities)
    : SKILL_INVALID_LEVEL_;

  let main = 'UNKNOWN';
  const effects = [];
  let mainLevel = powers.length > 0 ? powers[0] : SKILL_INVALID_LEVEL_;
  let effectLevel = SKILL_INVALID_LEVEL_;

  // 防御力低下と攻撃力上昇が、同一の文章中に指定される特殊形式。
  const down = s.match(/防御力を(小|中|大|特大|超特大|極大|超極大)低下/);
  const up = s.match(/攻撃力を(小|中|大|特大|超特大|極大|超極大)上昇/);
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
