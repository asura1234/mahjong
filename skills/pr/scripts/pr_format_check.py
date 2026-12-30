#!/usr/bin/env python3
"""Run the shared PR format checker."""

from __future__ import annotations

import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "_mahjong"))
from cli_extensions.pr_format_check import (  # noqa: E402,F401
    DEFAULT_BODY_TEMPLATE,
    GOAL_SECTION,
    NON_GOAL_SECTION,
    PHASES,
    SELF_TEST_SECTION,
    check_body,
    check_goal_contract,
    check_required_boxes,
    check_title,
    main,
    parse_body_template,
    parse_title_types,
    run,
)

if __name__ == "__main__":
    raise SystemExit(main())
