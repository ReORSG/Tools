"""Preview or explicitly apply the Scene source conversion (no external deps beyond the suite)."""
from __future__ import annotations

import argparse
import json
from pathlib import Path
from server.scene_source_migration import migrate


def main():
    parser = argparse.ArgumentParser(description='旧Scene生成PNGを元plist + spriteキーへ変換')
    parser.add_argument('--root', type=Path, default=Path(__file__).resolve().parent)
    parser.add_argument('--choices', type=Path, help='旧参照Path→候補source ObjectのJSON')
    parser.add_argument('--apply', metavar='PLAN_SHA256', help='事前確認結果のplan_sha256を指定して変換可能なSceneを更新')
    args = parser.parse_args()
    choices = json.loads(args.choices.read_text(encoding='utf-8-sig')) if args.choices else None
    report = migrate(args.root, choices=choices, expected_plan=args.apply)
    print(json.dumps(report, ensure_ascii=False, indent=2))
    return 1 if report['blocked'] or report.get('failed') else 0


if __name__ == '__main__':
    raise SystemExit(main())
