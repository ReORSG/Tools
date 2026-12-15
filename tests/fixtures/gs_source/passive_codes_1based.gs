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
