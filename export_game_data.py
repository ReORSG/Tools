"""Create a separate public data ZIP; never replace the source masters."""
import argparse
from pathlib import Path
from server.public_data import export
from engines.quest.quest_core import QuestError


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--destination', required=True, type=Path, help='新規ZIPの出力先')
    parser.add_argument('--include-quests', action='store_true', help='Quest・固定報酬・保存済みQuest遷移辞書を検証して含める')
    parser.add_argument('--include-gacha', action='store_true', help='常設ガチャ2種を検証して含める')
    parser.add_argument('--include-dictionaries', action='store_true', help='入力素材からClient用13種辞書とRaw SHA-256一覧を生成して同梱')
    args = parser.parse_args()
    try:
        count = export(Path(__file__).resolve().parent, args.destination, include_quests=args.include_quests,
                       include_gacha=args.include_gacha, include_dictionaries=args.include_dictionaries)
    except (ValueError, OSError, QuestError) as error:
        parser.exit(1, f'公開データ出力を中止しました: {error}\n')
    print(f'{args.destination}: {count} files')


if __name__ == '__main__':
    main()
