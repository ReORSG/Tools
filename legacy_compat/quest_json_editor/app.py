"""Quest JSON Editor -- local desktop GUI, Python/Tkinter only."""
from __future__ import annotations

import copy
from datetime import datetime
from decimal import Decimal
from pathlib import Path
import io
import json
import tkinter as tk
from tkinter import filedialog, messagebox, simpledialog, ttk
from typing import Any, Callable

from sprite_integration import (
    find_sprite, sprite_directory, THUMBNAIL_WIDTH, THUMBNAIL_HEIGHT,
)
from sprite_tasks import MAX_VIEWER_WINDOWS, ThumbnailOutcome, launch_detail_viewer
from sprite_cache import SpriteThumbnailCache
from sprite_catalog import SpriteCatalogRow, scan_sprite_catalog
from drop_batch import (SCOPE_QUEST, SCOPE_WAVE, apply_drop_rates, plan_drop_rates)
from drop_dialog import edit_drop_dialog

from quest_core import (
    BOARD_ROWS, DEFAULT_HOME, ConflictError, DropStatistics, Finding, LocalStore,
    QUEST_FILE_RE, QuestError, count_from_text, diff_text, drop_statistics,
    empty_quest, empty_fixed_wave, empty_auto_wave, wave_mode, wave_enemies, ensure_f32, file_sha256, format_decimal, format_percent,
    list_quests, load_json_file, occupied_slots, parse_json_bytes,
    percent_from_text, quest_output_path, reindex_waves, reorder_wave_keys, serialize_quest,
    sorted_waves, u32_from_text, validate_catalog, validate_quest,
    validate_references, valid_quest_id, wave_sort_key,
)

APP_TITLE = "Quest JSON Editor"
WINDOW_GEOMETRY = "1480x900"
DROP_PRESETS = (0, 25, 50, 100)
INLINE_EDITABLE_DROP_COLUMNS = frozenset(("percent", "count"))
AUTOSAVE_DELAY_MS = 1200
QUEST_SEARCH_DELAY_MS = 180
WAVE_DRAG_THRESHOLD_PX = 7
WAVE_DRAG_AUTOSCROLL_MARGIN_PX = 22
WAVE_DRAG_AUTOSCROLL_DELAY_MS = 85
WAVE_DRAG_MARKER_COLOR = "#d97706"
MODE_LABELS = {"fixed": "固定配置", "auto": "自動配置"}
MODE_VALUES = {value: key for key, value in MODE_LABELS.items()}
HELP_TEXT = (
    "【新規Quest】Quest IDを決め、Waveへ敵を追加します。\n"
    "【固定配置】空きマスをクリックして敵を配置。配置済みマスをクリックして選択します。\n"
    "【追加占有】敵を選んで追加占有モードをONにし、追加マスをクリックします。\n"
    "【自動配置】出現数と候補のID・Dropを編集します。配置マスは仕様未確定です。\n"
    "【Drop】確率・個数は表のセルをダブルクリックすると直接変更できます。\n"
    "【Dropの定型設定】1行以上を選んで 0/25/50/100% を押すとUndo可能な一括変更になります。\n"
    "【Quest一覧】左側の『一覧を閉じる』でWaveを広く表示。Ctrl+Fで検索を開けます。\n"
    "【Wave移動】前後ボタンまたはCtrl+PageUp/PageDownで移動。ドラッグで順序変更します。\n"
    "【検証】下部のエラーをダブルクリック／Enterで該当Waveへ移動します。\n"
    "【保存】Ctrl/Cmd+Sで正式保存。編集中の下書きは別途自動保存されます。\n\n"
    "ショートカット: Ctrl/Cmd+S 保存、Z Undo、Shift+Z / Ctrl+Y Redo、\n"
    "Ctrl/Cmd+O 開く、N 新規、F 検索、Ctrl/Cmd+Enter 検証、F8 検証欄、\n"
    "Alt+N Wave追加、Esc 追加占有モード終了、F1 ヘルプ。\n"
    "盤面は矢印キーで移動、Enterで選択・配置できます。右クリックで操作を選べます。"
)


class QuestEditorApp:
    def __init__(self, root: tk.Tk) -> None:
        self.root = root
        self.store = LocalStore()
        self.workspace: Path | None = None
        self.document: dict[str, Any] = empty_quest()
        self.quest_id = 0
        self.current_wave = "wave1"
        self.selected_slot: str | None = None
        self.multi_mode = False
        self.undo_stack: list[dict[str, Any]] = []
        self.redo_stack: list[dict[str, Any]] = []
        self.dirty = False
        self.source_path: Path | None = None
        self.source_bytes: bytes | None = None
        self.source_sha: str | None = None
        self.catalogs: dict[str, dict[str, Any] | None] = {"enemies": None, "items": None, "quest_rewards": None}
        self.catalog_paths: dict[str, Path] = {}
        self.drop_clipboard: dict[str, Any] | None = None
        self._findings: list[Finding] = []
        self._refreshing = False
        self._autosave_after: str | None = None
        self._status_text = tk.StringVar(value="新規Quest / 外部照合未実施")
        self._workspace_label = tk.StringVar(value="ワークスペース: 未選択")
        self._counts_label = tk.StringVar(value="敵0体 / 占有0マス")
        self._bounds_label = tk.StringVar(value="最大ドロップ枠数（安全側の計算）: 0/4枠")
        self._bounds_summary_label = tk.StringVar(value="最大ドロップ枠数：このWave 0枠 / Quest全体 0/4枠")
        self._selection_label = tk.StringVar(value="敵を選択してください")
        self._multi_label = tk.StringVar(value="追加占有: []")
        self._reference_label = tk.StringVar(value="Enemy参照: 未検証")
        self._reward_label = tk.StringVar(value="固定報酬: 未接続（Quest本体へ保存しません）")
        self._quest_filter = tk.StringVar()
        self._quest_count_label = tk.StringVar(value="Quest 0件")
        self._hint_label = tk.StringVar(value="空きマスで敵を配置／配置済みマスで選択")
        self._validation_filter = tk.StringVar(value="すべて")
        self._visible_findings: list[Finding] = []
        self._quest_search_after: str | None = None
        self._drop_selection_owner: tuple[str, str | None] | None = None
        self._id_var = tk.StringVar(value="0")
        self._enemy_var = tk.StringVar(value="")
        self._sprite_id_var = tk.StringVar(value="")
        self._sprite_source_var = tk.StringVar(value="敵を選択してください")
        self._sprite_details_var = tk.StringVar(value="")
        self._sprite_selection_key: tuple[Any, ...] | None = None
        self._sprite_preview_photo: Any = None
        self._sprite_preview_after: str | None = None
        self._sprite_request_serial = 0
        self._board_preview_windows: list[tk.Toplevel] = []
        self._sprite_cache = SpriteThumbnailCache(
            self.root, Path(__file__).resolve().with_name("sprite_thumbnail_worker.py"),
            THUMBNAIL_WIDTH, THUMBNAIL_HEIGHT,
        )
        self._viewer_processes: list[Any] = []
        # Fixed path: .../tools/quest_json_editor -> .../tools/assets/...
        self.sprite_dir = sprite_directory(Path(__file__).resolve().parent)
        self._sprite_catalog_rows: tuple[SpriteCatalogRow, ...] | None = None
        self._mode_var = tk.StringVar(value=MODE_LABELS["fixed"])
        self._auto_min_var = tk.StringVar(value="1")
        self._auto_max_var = tk.StringVar(value="1")
        self._wave_drag_hint = tk.StringVar(value="ドラッグで順序変更")
        self._wave_position_label = tk.StringVar(value="1 / 1")
        self._validation_summary_var = tk.StringVar(value="確認中")
        self._drop_detail_var = tk.StringVar(value="Itemを選ぶと保存値を表示します")
        self._quest_browser_visible = True
        self._inline_drop_editor: ttk.Entry | None = None
        self._inline_drop_edit_state: dict[str, Any] | None = None
        self._wave_drag_source: int | None = None
        self._wave_drag_press_y = 0
        self._wave_drag_active = False
        self._wave_drag_insertion: int | None = None
        self._wave_drag_pointer_y = 0
        self._wave_drag_scroll_after: str | None = None
        self._wave_drag_marker: tk.Frame | None = None
        self._configure_style()
        self._create_ui()
        self._bind_shortcuts()
        self.root.bind("<Configure>", self._on_root_resize, add="+")
        self.root.protocol("WM_DELETE_WINDOW", self._on_close)
        self._restore_last_workspace()
        self.refresh_all()

    def _configure_style(self) -> None:
        """Calm, consistent hierarchy using native Tk controls.

        Colors are presentation-only: labels and focus state retain meaning
        without color.  No custom Windows-only theme dependencies.
        """
        style = ttk.Style(self.root)
        if "clam" in style.theme_names():
            style.theme_use("clam")
        self.root.configure(background="#f5f7fb")
        style.configure("TFrame", background="#f5f7fb")
        style.configure("TLabel", background="#f5f7fb", foreground="#202c3a")
        style.configure("TLabelframe", background="#f5f7fb", bordercolor="#d6dee9")
        style.configure("TLabelframe.Label", background="#f5f7fb", foreground="#253954")
        style.configure("TButton", padding=(9, 6), background="#ffffff", foreground="#213247", bordercolor="#cbd5e1")
        style.map("TButton", background=[("active", "#e9f1fc"), ("disabled", "#eef0f4")],
                  foreground=[("disabled", "#8b98ab")])
        style.configure("Accent.TButton", padding=(14, 7), foreground="white", background="#175cd3",
                        bordercolor="#175cd3")
        style.map("Accent.TButton", background=[("active", "#124cb4"), ("disabled", "#a5b5cd")])
        style.configure("Subtle.TButton", padding=(8, 5), background="#f5f7fb", bordercolor="#d6dee9")
        style.configure("Preset.TButton", padding=(4, 3), background="#ffffff", bordercolor="#cbd5e1")
        style.configure("Danger.TButton", padding=(9, 6), background="#fff8f7", foreground="#9c3127",
                        bordercolor="#e4c6c0")
        style.configure("Toolbar.TMenubutton", padding=(9, 6), background="#ffffff", foreground="#253954")
        style.configure("TEntry", padding=(6, 5), fieldbackground="#ffffff")
        style.configure("TCombobox", padding=(6, 5), fieldbackground="#ffffff")
        style.configure("Treeview", rowheight=29, background="#ffffff", fieldbackground="#ffffff", foreground="#26364a")
        style.configure("Treeview.Heading", padding=(7, 7), background="#e9eff7", foreground="#34445c")
        style.map("Treeview", background=[("selected", "#d5e7ff")], foreground=[("selected", "#163d76")])
        style.configure("TNotebook", background="#f5f7fb")
        style.configure("TNotebook.Tab", padding=(13, 7), background="#e7edf5")
        style.map("TNotebook.Tab", background=[("selected", "#ffffff")], foreground=[("selected", "#175cd3")])
        style.configure("Mode.TRadiobutton", padding=(10, 6), background="#ffffff", foreground="#2a3b53")
        style.map("Mode.TRadiobutton", background=[("active", "#e8f1fd"), ("selected", "#d9eaff")])
        style.configure("Title.TLabel", font=("", 14, "bold"), foreground="#17263c")
        style.configure("Section.TLabel", font=("", 11, "bold"), foreground="#182c49")
        style.configure("Help.TLabel", foreground="#65738a")

    def _make_menu(self, parent: tk.Misc, label: str,
                   entries: tuple[tuple[str, Callable[[], None]], ...]) -> ttk.Menubutton:
        button = ttk.Menubutton(parent, text=label + " ▾", style="Toolbar.TMenubutton")
        menu = tk.Menu(button, tearoff=False)
        for title, callback in entries:
            menu.add_command(label=title, command=callback)
        button.configure(menu=menu)
        button.pack(side="left", padx=3)
        return button

    def show_help(self) -> None:
        self._show_text("Questエディター：操作ガイド", HELP_TEXT)

    def show_drop_statistics(self) -> None:
        self._show_text("最大ドロップ枠数の詳細", self._bounds_label.get() +
            "\n\n※確率が0%より高い候補がすべて当たったと仮定した安全側の値です。" +
            "\n平均獲得枠数ではありません。自動配置は抽選次第で変動します。" +
            "\n固定報酬は別JSONであり、この枠数には含めません。")

    def _create_ui(self) -> None:
        """Build stable three-pane layout. Mode pages overlap in one fixed stage.

        Buttons are placed exactly once: toolbar uses pack, groups use grid.
        The fixed/auto stage keeps both pages managed, so switching modes cannot
        change the requested geometry of the PanedWindow's center child.
        """
        self.root.title(APP_TITLE)
        self.root.geometry(WINDOW_GEOMETRY)
        self.root.minsize(1140, 720)
        outer = ttk.Frame(self.root, padding=8)
        outer.pack(fill="both", expand=True)
        outer.columnconfigure(0, weight=1)
        outer.rowconfigure(3, weight=1)

        # Primary file actions / Quest identity.
        bar = ttk.Frame(outer)
        bar.grid(row=0, column=0, sticky="ew", pady=(0, 4))
        ttk.Label(bar, text="QUEST EDITOR", style="Title.TLabel").pack(side="left", padx=(0, 18))
        ttk.Label(bar, text="Quest ID").pack(side="left")
        self.quest_entry = ttk.Entry(bar, width=11, textvariable=self._id_var)
        self.quest_entry.pack(side="left", padx=(5, 4))
        self.quest_entry.bind("<Return>", lambda _event: self._shortcut(self._change_id))
        ttk.Button(bar, text="ID反映", command=self._change_id,
                   style="Subtle.TButton").pack(side="left", padx=2)
        ttk.Separator(bar, orient="vertical").pack(side="left", fill="y", padx=11)
        ttk.Button(bar, text="Assetsを開く", command=self.choose_workspace).pack(side="left", padx=2)
        for label, command in (("新規", self.new_quest), ("開く", self.open_quest_dialog),
                               ("検証", self.show_validation)):
            self._make_button(bar, label, command)
        self.save_button = ttk.Button(bar, text="正式保存  Ctrl+S", command=self.save, style="Accent.TButton")
        self.save_button.pack(side="left", padx=3)
        info_bar = ttk.Frame(outer)
        info_bar.grid(row=1, column=0, sticky="ew", pady=(0, 6))
        ttk.Label(info_bar, textvariable=self._workspace_label, style="Help.TLabel").pack(side="left")
        ttk.Button(info_bar, textvariable=self._validation_summary_var, command=self.show_validation,
                   style="Subtle.TButton").pack(side="right")

        # Secondary commands are grouped into menus to preserve editing space.
        action = ttk.Frame(outer)
        action.grid(row=2, column=0, sticky="ew", pady=(0, 7))
        self.undo_button = self._make_button(action, "元に戻す  Ctrl+Z", self.undo)
        self.redo_button = self._make_button(action, "やり直す", self.redo)
        ttk.Separator(action, orient="vertical").pack(side="left", fill="y", padx=7)
        self._make_menu(action, "Quest操作", (
            ("Quest IDを変更", self._change_id),
            ("Assetsフォルダーを選択", self.choose_workspace),
            ("現在のQuestを複製", self.duplicate_quest),
        ))
        self._make_menu(action, "表示・確認", (
            ("JSONプレビュー", self.show_preview), ("現在との差分", self.show_diff),
            ("9マス全体プレビュー", self.show_formation_preview),
            ("検証結果を表示  F8", self.show_validation),
            ("固定クリア報酬（別JSON）を表示", self.show_rewards),
        ))
        self._make_menu(action, "参照データ", (
            ("敵マスターJSONを読み込む", lambda: self.load_catalog("enemies")),
            ("ItemマスターJSONを読み込む", lambda: self.load_catalog("items")),
            ("固定報酬JSONを読み込む", lambda: self.load_catalog("quest_rewards")),
            ("読み込み済み参照データを更新", self.reload_catalogs),
        ))
        self._make_menu(action, "履歴・出力", (
            ("バックアップから復元", self.restore_backup),
            ("検証レポートを書き出す", self.save_report),
        ))
        self._make_button(action, "操作ガイド  F1", self.show_help)
        ttk.Button(action, text="Quest一覧を開閉", command=self.toggle_quest_browser,
                   style="Subtle.TButton").pack(side="right", padx=3)

        self._split = ttk.PanedWindow(outer, orient="horizontal")
        self._split.grid(row=3, column=0, sticky="nsew")
        left = ttk.Frame(self._split, width=220, padding=4)
        center = ttk.Frame(self._split, width=425, padding=7)
        right = ttk.Frame(self._split, width=440, padding=7)
        # Explicit pane requests, independent of nested button/table text widths.
        # Inner tables scroll instead of making the whole window wider than its bounds.
        for pane in (left, center, right):
            pane.pack_propagate(False)
        self._left_pane, self._center_pane, self._right_pane = left, center, right
        self._split.add(left, weight=2)
        self._split.add(center, weight=5)
        self._split.add(right, weight=5)

        # Optional Quest browser: independent of Wave navigation.
        browser_header = ttk.Frame(left)
        browser_header.pack(fill="x", pady=(0, 2))
        ttk.Label(browser_header, text="クエスト", style="Section.TLabel").pack(side="left")
        self.quest_browser_toggle = ttk.Button(browser_header, text="一覧を閉じる",
                                                command=self.toggle_quest_browser,
                                                style="Subtle.TButton")
        self.quest_browser_toggle.pack(side="right")
        self._quest_browser = ttk.Frame(left)
        self._quest_browser.pack(fill="x", pady=(2, 8), after=browser_header)
        filter_row = ttk.Frame(self._quest_browser)
        filter_row.pack(fill="x", pady=(0, 5))
        self.search_entry = ttk.Entry(filter_row, textvariable=self._quest_filter)
        self.search_entry.pack(side="left", fill="x", expand=True)
        self._make_button(filter_row, "更新", self.reload_quest_list)
        self._quest_filter.trace_add("write", self._queue_quest_search)
        self.quest_tree = ttk.Treeview(self._quest_browser, columns=("id", "waves"), show="headings", height=4,
                                       selectmode="browse")
        self.quest_tree.heading("id", text="Quest ID")
        self.quest_tree.heading("waves", text="更新日時")
        self.quest_tree.column("id", width=70, anchor="center", stretch=False)
        self.quest_tree.column("waves", width=140)
        self.quest_tree.pack(fill="x", pady=(0, 2))
        ttk.Label(self._quest_browser, textvariable=self._quest_count_label, style="Help.TLabel").pack(anchor="w")
        self.quest_tree.bind("<Double-1>", lambda event: self.open_selected_quest())
        self.quest_tree.bind("<Return>", lambda _event: self._shortcut(self.open_selected_quest))
        wave_header = ttk.Frame(left)
        wave_header.pack(fill="x")
        ttk.Label(wave_header, text="Wave一覧", style="Section.TLabel").pack(side="left")
        ttk.Label(wave_header, textvariable=self._wave_position_label,
                  style="Help.TLabel").pack(side="right", padx=(4, 2))
        wave_nav = ttk.Frame(left)
        wave_nav.pack(fill="x", pady=(3, 5))
        self.previous_wave_button = ttk.Button(wave_nav, text="◀ 前のWave", command=lambda: self.navigate_wave(-1),
                                               style="Subtle.TButton")
        self.previous_wave_button.pack(side="left", fill="x", expand=True, padx=(0, 2))
        self.next_wave_button = ttk.Button(wave_nav, text="次のWave ▶", command=lambda: self.navigate_wave(1),
                                           style="Subtle.TButton")
        self.next_wave_button.pack(side="left", fill="x", expand=True, padx=(2, 0))
        wave_box = ttk.Frame(left)
        wave_box.pack(fill="both", expand=True)
        self.wave_list = tk.Listbox(wave_box, exportselection=False, activestyle="dotbox", height=15)
        scroll = ttk.Scrollbar(wave_box, orient="vertical", command=self.wave_list.yview)
        self.wave_list.config(yscrollcommand=scroll.set)
        self.wave_list.pack(side="left", fill="both", expand=True)
        scroll.pack(side="right", fill="y")
        self.wave_list.bind("<<ListboxSelect>>", self._wave_selected)
        # Capture mouse gestures explicitly. Tk's default Listbox selection
        # callback refreshes the entire view; that would interrupt dragging.
        self.wave_list.bind("<ButtonPress-1>", self._wave_drag_press)
        self.wave_list.bind("<B1-Motion>", self._wave_drag_motion)
        self.wave_list.bind("<ButtonRelease-1>", self._wave_drag_release)
        self.wave_list.bind("<Escape>", self._wave_drag_escape)
        self.wave_list.bind("<Button-3>", self._wave_context_menu)
        self._wave_drag_marker = tk.Frame(self.wave_list, height=3,
                                         bg=WAVE_DRAG_MARKER_COLOR)
        wave_actions = ttk.Frame(left)
        wave_actions.pack(fill="x", pady=(5, 0))
        for col in range(3):
            wave_actions.columnconfigure(col, weight=1, uniform="wave-actions")
        wave_controls = (("＋ Wave", self.add_wave), ("複製", self.duplicate_wave),
                         ("挿入", self.insert_wave), ("↑ 上へ", lambda: self.move_wave(-1)),
                         ("↓ 下へ", lambda: self.move_wave(1)), ("削除", self.delete_wave))
        for index, (label, callback) in enumerate(wave_controls):
            ttk.Button(wave_actions, text=label, command=callback).grid(
                row=index // 3, column=index % 3, sticky="ew", padx=2, pady=2)

        # Center: mode-specific content is swapped *in place* without pack_forget.
        self._board_title = tk.StringVar(value="wave1 / 3×3配置")
        ttk.Label(center, textvariable=self._board_title, style="Title.TLabel").pack(
            anchor="w", pady=(0, 3))
        mode_row = ttk.Frame(center)
        mode_row.pack(fill="x", pady=(0, 3))
        ttk.Label(mode_row, text="配置方法").pack(side="left", padx=(0, 5))
        self.mode_radios = []
        for mode_label in MODE_LABELS.values():
            radio = ttk.Radiobutton(mode_row, text=mode_label, value=mode_label,
                                    variable=self._mode_var, command=self.change_wave_mode,
                                    style="Mode.TRadiobutton")
            radio.pack(side="left", padx=2)
            self.mode_radios.append(radio)
        ttk.Button(mode_row, text="9マス全体を表示", command=self.show_formation_preview,
                   style="Subtle.TButton").pack(side="right")

        # Fixed stage size regardless of which page is raised.
        self._mode_stage = ttk.Frame(center, height=265)
        self._mode_stage.pack(fill="both", expand=True, pady=(3, 5))
        self._mode_stage.grid_propagate(False)
        self._mode_stage.grid_rowconfigure(0, weight=1)
        self._mode_stage.grid_columnconfigure(0, weight=1)
        self._fixed_panel = ttk.Frame(self._mode_stage)
        self.auto_panel = ttk.LabelFrame(self._mode_stage,
            text="自動配置（出現数と候補を編集）", padding=10)
        for page in (self._fixed_panel, self.auto_panel):
            page.grid(row=0, column=0, sticky="nsew")

        # Fixed 3x3 board.
        self._fixed_panel.grid_columnconfigure(0, weight=1)
        self._fixed_panel.grid_rowconfigure(1, weight=1)
        ttk.Label(self._fixed_panel, text="奥  ·  9 / 8 / 7", style="Help.TLabel").grid(row=0, column=0)
        board = ttk.Frame(self._fixed_panel)
        board.grid(row=1, column=0, sticky="nsew", pady=2)
        for index in range(3):
            board.grid_rowconfigure(index, weight=1, uniform="board-row")
            board.grid_columnconfigure(index, weight=1, uniform="board-col")
        self.board_buttons: dict[int, tk.Button] = {}
        for row_index, row in enumerate(BOARD_ROWS):
            for col_index, slot in enumerate(row):
                button = tk.Button(
                    board, text=str(slot), width=8, height=3, justify="center",
                    wraplength=135, relief="solid", font=("", 10), bd=1,
                    fg="#213047", activeforeground="#102c50", cursor="hand2",
                    command=lambda n=slot: self.board_click(n), takefocus=True)
                button.grid(row=row_index, column=col_index, sticky="nsew", padx=4, pady=4)
                button.bind("<KeyPress>", lambda e, n=slot: self._board_key(e, n))
                button.bind("<Button-3>", lambda e, n=slot: self._board_context_menu(e, n))
                self.board_buttons[slot] = button
        ttk.Label(self._fixed_panel, text="手前  ·  3 / 2 / 1", style="Help.TLabel").grid(row=2, column=0)

        # Auto page replaces the fixed board within the same geometry.
        self.auto_panel.grid_columnconfigure(0, weight=1)
        self.auto_panel.grid_rowconfigure(2, weight=1)
        ttk.Label(self.auto_panel, text="出現数を決め、敵候補を一覧から編集します。",
                  foreground="#475467").grid(row=0, column=0, sticky="w", pady=(0, 9))
        self.auto_count_row = ttk.Frame(self.auto_panel)
        self.auto_count_row.grid(row=1, column=0, sticky="ew", pady=(0, 10))
        ttk.Label(self.auto_count_row, text="最小体数").pack(side="left")
        self._auto_min_entry = ttk.Entry(self.auto_count_row, textvariable=self._auto_min_var, width=5)
        self._auto_min_entry.pack(side="left", padx=(4, 12))
        self._auto_min_entry.bind("<Return>", lambda _event: self._shortcut(self.apply_auto_range))
        ttk.Label(self.auto_count_row, text="最大体数").pack(side="left")
        self._auto_max_entry = ttk.Entry(self.auto_count_row, textvariable=self._auto_max_var, width=5)
        self._auto_max_entry.pack(side="left", padx=(4, 12))
        self._auto_max_entry.bind("<Return>", lambda _event: self._shortcut(self.apply_auto_range))
        self._make_button(self.auto_count_row, "範囲を適用", self.apply_auto_range)
        candidate_box = ttk.Frame(self.auto_panel)
        candidate_box.grid(row=2, column=0, sticky="nsew")
        self.auto_candidate_list = tk.Listbox(candidate_box, height=9, exportselection=False)
        candidate_scroll = ttk.Scrollbar(candidate_box, orient="vertical",
                                          command=self.auto_candidate_list.yview)
        self.auto_candidate_list.configure(yscrollcommand=candidate_scroll.set)
        self.auto_candidate_list.pack(side="left", fill="both", expand=True)
        candidate_scroll.pack(side="right", fill="y")
        self.auto_candidate_list.bind("<<ListboxSelect>>", self._auto_candidate_selected)
        self.auto_candidate_list.bind("<Button-3>", self._auto_candidate_context_menu)
        self.auto_candidate_list.bind("<Double-1>", self._focus_enemy_id)
        ttk.Label(self.auto_panel,
                  text="各回の候補抽選は同確率・復元抽出です。配置マスは仕様未確定のため表示しません。",
                  foreground="#475467", wraplength=500, justify="left").grid(
                      row=3, column=0, sticky="w", pady=(8, 0))

        # Geometry of the status area is mode-independent as well.
        stats_frame = ttk.Frame(center, height=51)
        stats_frame.pack(fill="x", pady=(0, 4))
        stats_frame.pack_propagate(False)
        self._stats_frame = stats_frame
        ttk.Label(stats_frame, textvariable=self._counts_label).pack(anchor="w", pady=(0, 3))
        summary_row = ttk.Frame(stats_frame)
        summary_row.pack(fill="x")
        ttk.Label(summary_row, textvariable=self._bounds_summary_label,
                  foreground="#344054").pack(side="left", anchor="w")
        ttk.Button(summary_row, text="枠数の詳細", command=self.show_drop_statistics,
                   style="Subtle.TButton").pack(side="right")
        board_actions = ttk.Frame(center)
        board_actions.pack(fill="x")
        for col in range(4):
            board_actions.columnconfigure(col, weight=1, uniform="formation-actions")
        self.add_enemy_button = ttk.Button(board_actions, text="＋ 敵を配置", command=self.add_enemy_dialog,
                                           style="Accent.TButton")
        self.add_enemy_button.grid(row=0, column=0, sticky="ew", padx=2, pady=2)
        self.duplicate_enemy_button = ttk.Button(board_actions, text="敵を複製", command=self.duplicate_enemy)
        self.duplicate_enemy_button.grid(row=0, column=1, sticky="ew", padx=2, pady=2)
        self.multi_button = ttk.Button(board_actions, text="追加占有 OFF", command=self.toggle_multi_mode)
        self.multi_button.grid(row=0, column=2, sticky="ew", padx=2, pady=2)
        self.remove_enemy_button = ttk.Button(board_actions, text="敵を削除", command=self.delete_enemy,
                                               style="Danger.TButton")
        self.remove_enemy_button.grid(row=0, column=3, sticky="ew", padx=2, pady=2)
        hint_frame = ttk.Frame(center, height=24)
        hint_frame.pack(fill="x", pady=(4, 0))
        hint_frame.pack_propagate(False)
        ttk.Label(hint_frame, textvariable=self._hint_label, foreground="#344054",
                  wraplength=530).pack(anchor="w")

        # Right: related Enemy controls are grouped in one compact header.
        self._enemy_header = ttk.LabelFrame(right, text="敵の設定", padding=(9, 7), height=200)
        self._enemy_header.pack(fill="x", pady=(0, 6))
        self._enemy_header.grid_propagate(False)
        self._enemy_header.columnconfigure(0, weight=1)
        ttk.Label(self._enemy_header, textvariable=self._selection_label).grid(
            row=0, column=0, sticky="w", pady=(0, 5))
        enemy_row = ttk.Frame(self._enemy_header)
        enemy_row.grid(row=1, column=0, sticky="ew")
        ttk.Label(enemy_row, text="Enemy ID").pack(side="left")
        self.enemy_entry = ttk.Entry(enemy_row, width=11, textvariable=self._enemy_var)
        self.enemy_entry.pack(side="left", padx=(6, 4))
        self.enemy_entry.bind("<Return>", lambda _event: self._shortcut(self.apply_enemy_id))
        self.apply_id_button = self._make_button(enemy_row, "変更を適用", self.apply_enemy_id)
        self.id_catalog_button = self._make_button(enemy_row, "ID一覧", self.select_enemy_from_catalog)
        self._multi_info_label = ttk.Label(self._enemy_header, textvariable=self._multi_label,
                                           foreground="#475467")
        self._multi_info_label.grid(row=2, column=0, sticky="w", pady=(5, 3))
        enemy_actions = ttk.Frame(self._enemy_header)
        enemy_actions.grid(row=3, column=0, sticky="ew")
        self._enemy_actions = enemy_actions
        for col in range(3):
            enemy_actions.columnconfigure(col, weight=1, uniform="enemy-actions")
        self._fixed_only_buttons: list[ttk.Button] = []
        self._enemy_action_buttons: list[ttk.Button] = []
        for index, (label, callback) in enumerate((
            ("追加占有", self.edit_extra_slots),
            ("基本配置", self.change_primary_slot),
            ("スプライト", self.show_sprite_tab),
        )):
            control = ttk.Button(enemy_actions, text=label, command=callback)
            control.grid(row=0, column=index, sticky="ew", padx=2, pady=2)
            self._enemy_action_buttons.append(control)
            if index < 2:
                self._fixed_only_buttons.append(control)
        ttk.Label(self._enemy_header, textvariable=self._reference_label,
                  foreground="#475467", wraplength=385, justify="left").grid(
                      row=4, column=0, sticky="w", pady=(4, 0))

        # Tabs: Drop operations are a stable grid instead of a row of re-packed buttons.
        self.enemy_tabs = ttk.Notebook(right)
        self.enemy_tabs.pack(fill="both", expand=True)
        drop_panel = ttk.Frame(self.enemy_tabs, padding=(6, 5))
        self.sprite_panel = ttk.Frame(self.enemy_tabs, padding=8)
        self.enemy_tabs.add(drop_panel, text="ドロップ設定")
        self.enemy_tabs.add(self.sprite_panel, text="スプライト")
        self.enemy_tabs.bind("<<NotebookTabChanged>>", self._sprite_tab_changed)
        drop_panel.columnconfigure(0, weight=1)
        drop_panel.rowconfigure(1, weight=1)
        drop_header = ttk.Frame(drop_panel)
        drop_header.grid(row=0, column=0, sticky="ew", pady=(0, 5))
        ttk.Label(drop_header, text="ドロップ候補", font=("", 11, "bold")).pack(side="left")
        ttk.Button(drop_header, text="一括設定…", command=self.bulk_drop_rates).pack(
            side="right", padx=2)
        more_button = ttk.Menubutton(drop_header, text="その他 ▾", style="Toolbar.TMenubutton")
        more_menu = tk.Menu(more_button, tearoff=False)
        more_menu.add_command(label="選択敵のDropをすべて削除", command=self.clear_drops)
        more_menu.add_command(label="選択行のDropをコピー", command=self.copy_drops)
        more_menu.add_command(label="コピーしたDropを貼付", command=self.paste_drops)
        more_menu.add_command(label="TSVを貼り付ける", command=self.paste_tsv)
        more_menu.add_separator()
        more_menu.add_command(label="固定クリア報酬を表示（別JSON）", command=self.show_rewards)
        more_button.configure(menu=more_menu)
        more_button.pack(side="right", padx=2)
        drop_table = ttk.Frame(drop_panel)
        drop_table.grid(row=1, column=0, sticky="nsew")
        drop_table.columnconfigure(0, weight=1)
        drop_table.rowconfigure(0, weight=1)
        self.drop_tree = ttk.Treeview(
            drop_table, columns=("item", "name", "percent", "count"),
            show="headings", height=5, selectmode="extended")
        for name, label, width in (
            ("item", "Item ID", 72), ("name", "参考名", 155),
            ("percent", "確率 (%)", 85), ("count", "個数", 64),
        ):
            self.drop_tree.heading(name, text=label)
            self.drop_tree.column(name, width=width, minwidth=42, stretch=(name == "name"))
        self.drop_tree.grid(row=0, column=0, sticky="nsew")
        drop_scroll_y = ttk.Scrollbar(drop_table, orient="vertical", command=self.drop_tree.yview)
        drop_scroll_y.grid(row=0, column=1, sticky="ns")
        drop_scroll_x = ttk.Scrollbar(drop_table, orient="horizontal", command=self.drop_tree.xview)
        drop_scroll_x.grid(row=1, column=0, sticky="ew")
        self.drop_tree.configure(yscrollcommand=drop_scroll_y.set, xscrollcommand=drop_scroll_x.set)
        self.drop_tree.bind("<Double-1>", self._drop_double_click)
        self.drop_tree.bind("<Button-3>", self._drop_context_menu)
        self.drop_tree.bind("<<TreeviewSelect>>", lambda _event: self._refresh_drop_controls())
        self.drop_tree.bind("<F2>", lambda _event: self._shortcut(self.edit_drop))
        self.drop_tree.bind("<Delete>", lambda _event: self._shortcut(self.delete_drop))
        ttk.Label(drop_panel, textvariable=self._drop_detail_var, foreground="#475467",
                  wraplength=375).grid(row=2, column=0, sticky="w", pady=(5, 2))
        presets = ttk.Frame(drop_panel)
        presets.grid(row=3, column=0, sticky="ew", pady=(2, 5))
        ttk.Label(presets, text="確率").pack(side="left", padx=(0, 5))
        self._drop_preset_buttons: list[ttk.Button] = []
        for percentage in DROP_PRESETS:
            control = ttk.Button(presets, text=f"{percentage}%", width=5,
                                 command=lambda v=percentage: self.apply_drop_preset(v),
                                 style="Preset.TButton")
            control.pack(side="left", padx=2)
            self._drop_preset_buttons.append(control)
        drop_actions = ttk.Frame(drop_panel)
        drop_actions.grid(row=4, column=0, sticky="ew", pady=(3, 2))
        self._drop_actions = drop_actions
        for col in range(3):
            drop_actions.columnconfigure(col, weight=1, uniform="drop-actions")
        self._drop_operation_buttons: list[ttk.Button] = []
        drop_controls = (("候補追加", self.add_drop), ("編集", self.edit_drop),
                         ("削除", self.delete_drop), ("コピー", self.copy_drops),
                         ("貼付", self.paste_drops), ("TSV取込", self.paste_tsv))
        for index, (label, callback) in enumerate(drop_controls):
            control = ttk.Button(drop_actions, text=label, command=callback)
            control.grid(row=index // 3, column=index % 3, sticky="ew", padx=2, pady=2)
            self._drop_operation_buttons.append(control)
        # Fixed rewards live under "その他" and "表示・確認"; they are a
        # separate JSON, not part of the per-enemy Drop editing workflow.

        # Sprite preview stays in the same right pane, without relocating controls.
        sprite_controls = ttk.Frame(self.sprite_panel)
        sprite_controls.pack(fill="x", pady=(0, 6))
        ttk.Label(sprite_controls, text="スプライトID").pack(side="left")
        self.sprite_id_entry = ttk.Entry(sprite_controls, textvariable=self._sprite_id_var, width=13)
        self.sprite_id_entry.pack(side="left", padx=(5, 7))
        self.sprite_id_entry.bind("<Return>",
                                  lambda _event: self._shortcut(lambda: self.refresh_sprite_preview(force=True)))
        self._make_button(sprite_controls, "再読込", lambda: self.refresh_sprite_preview(force=True))
        ttk.Label(self.sprite_panel, textvariable=self._sprite_source_var,
                  wraplength=380, justify="left").pack(anchor="w", pady=(0, 6))
        self.sprite_image_label = ttk.Label(self.sprite_panel, anchor="center",
                                            text="敵を選択してください", justify="center")
        self.sprite_image_label.pack(fill="both", expand=True, pady=4)
        ttk.Label(self.sprite_panel, textvariable=self._sprite_details_var,
                  wraplength=380, justify="left").pack(anchor="w", pady=5)
        ttk.Button(self.sprite_panel, text="アニメーション・詳細プレビュー",
                   command=self.open_sprite_viewer).pack(anchor="w", pady=5)
        ttk.Label(self.sprite_panel, text="プレビュー画像はQuest JSONに保存されません。",
                  foreground="#475467").pack(anchor="w")

        # Validation is bottom-docked and does not change on mode switches.
        footer = ttk.LabelFrame(outer, text="検証結果（ダブルクリックで対象へ移動）")
        footer.grid(row=4, column=0, sticky="ew", pady=(7, 0))
        self._validation_footer = footer
        self._validation_compact = False
        self._validation_toggle = ttk.Button(footer, text="一覧を展開",
                                             command=self.toggle_validation_size)
        self._validation_toggle.pack(anchor="e", padx=5, pady=(0, 2))
        finding_tools = ttk.Frame(footer)
        self._finding_tools = finding_tools
        finding_tools.pack(fill="x", padx=5, pady=(2, 3))
        ttk.Label(finding_tools, text="表示").pack(side="left")
        filter_combo = ttk.Combobox(finding_tools, textvariable=self._validation_filter,
                                    values=("すべて", "書出し不可", "警告・参照エラー", "未検証"),
                                    width=14, state="readonly")
        filter_combo.pack(side="left", padx=(5, 10))
        filter_combo.bind("<<ComboboxSelected>>", lambda _event: self.refresh_validation())
        ttk.Button(finding_tools, text="選択した問題へ移動  Enter", command=self.navigate_finding).pack(side="left")
        self._validation_expanded = False
        self.validation_tree = ttk.Treeview(
            footer, columns=("severity", "where", "message"), show="headings", height=2)
        for key, label, width in (("severity", "判定", 105), ("where", "位置", 190),
                                  ("message", "内容", 910)):
            self.validation_tree.heading(key, text=label)
            self.validation_tree.column(key, width=width, stretch=(key == "message"))
        vs = ttk.Scrollbar(footer, orient="vertical", command=self.validation_tree.yview)
        self.validation_tree.configure(yscrollcommand=vs.set)
        self.validation_tree.pack(side="left", fill="x", expand=True)
        self._validation_scroll = vs
        vs.pack(side="right", fill="y")
        self.validation_tree.bind("<Double-1>", self.navigate_finding)
        self.validation_tree.bind("<Return>", lambda _event: self._shortcut(self.navigate_finding))
        self.validation_tree.tag_configure("error", foreground="#ad2925")
        self.validation_tree.tag_configure("reference_error", foreground="#9d5417")
        self.validation_tree.tag_configure("warning", foreground="#9d5417")
        self.validation_tree.tag_configure("unverified", foreground="#667085")
        ttk.Label(outer, textvariable=self._status_text, relief="sunken", anchor="w").grid(
            row=5, column=0, sticky="ew", pady=(5, 0))

    def _make_button(self, parent: Any, label: str, command: Callable[[], None]) -> ttk.Button:
        button = ttk.Button(parent, text=label, command=command)
        button.pack(side="left", padx=2)
        return button

    def _bind_shortcuts(self) -> None:
        bindings = {
            "<Control-s>": self.save, "<Command-s>": self.save,
            "<Control-o>": self.open_quest_dialog, "<Command-o>": self.open_quest_dialog,
            "<Control-n>": self.new_quest, "<Command-n>": self.new_quest,
            "<Control-z>": self.undo, "<Command-z>": self.undo,
            "<Control-y>": self.redo, "<Control-Shift-Z>": self.redo, "<Command-Shift-Z>": self.redo,
            "<Control-Return>": self.show_validation, "<Command-Return>": self.show_validation,
            "<Alt-n>": self.add_wave, "<F8>": self.focus_validation,
            "<Control-Prior>": lambda: self.navigate_wave(-1),
            "<Control-Next>": lambda: self.navigate_wave(1),
            "<Command-Prior>": lambda: self.navigate_wave(-1),
            "<Command-Next>": lambda: self.navigate_wave(1),
            "<Control-Shift-b>": self.toggle_quest_browser,
            "<Command-Shift-b>": self.toggle_quest_browser,
            "<Control-Shift-d>": self.bulk_drop_rates,
            "<Command-Shift-d>": self.bulk_drop_rates,
            "<Control-f>": self.focus_quest_search,
            "<Command-f>": self.focus_quest_search,
            "<Control-d>": self.duplicate_enemy, "<Command-d>": self.duplicate_enemy,
            "<F1>": self.show_help, "<Escape>": self.exit_multi_mode,
        }
        for key, fn in bindings.items():
            self.root.bind(key, lambda evt, f=fn: self._shortcut(f))
        self.root.bind("<Delete>", self._delete_key)

    def _shortcut(self, fn: Callable[[], None]) -> str:
        fn()
        return "break"

    def _delete_key(self, event: tk.Event) -> str | None:
        if event.widget in self.board_buttons.values() and self._current_mode() == "fixed":
            slot = next((n for n, button in self.board_buttons.items() if button == event.widget), None)
            enemy = self._selected_enemy()
            if slot is not None and enemy is not None and slot in enemy["multi"]:
                self._change(lambda: enemy["multi"].remove(slot))
            else:
                self.delete_enemy()
            return "break"
        return None

    def exit_multi_mode(self) -> None:
        if self.multi_mode:
            self.multi_mode = False
            self.refresh_all()

    def _focus_enemy_id(self, _event: tk.Event | None = None) -> None:
        if self._selected_enemy() is not None:
            self.enemy_entry.focus_set()
            self.enemy_entry.selection_range(0, "end")

    def _pop_context(self, menu: tk.Menu, event: tk.Event) -> None:
        try:
            menu.tk_popup(event.x_root, event.y_root)
        finally:
            menu.grab_release()

    def _board_context_menu(self, event: tk.Event, slot: int) -> None:
        if self._current_mode() != "fixed":
            return
        owner = occupied_slots(self.document[self.current_wave]).get(slot)
        self.multi_mode = False
        self.selected_slot = owner
        self.refresh_all()
        menu = tk.Menu(self.root, tearoff=False)
        if owner is None:
            menu.add_command(label=f"配置 {slot} に敵を追加", command=lambda: self._place_enemy(slot))
        else:
            menu.add_command(label="Enemy IDを変更", command=self._focus_enemy_id)
            menu.add_command(label="Drop候補を追加", command=self.add_drop)
            menu.add_command(label="追加占有マスを編集", command=self.edit_extra_slots)
            menu.add_command(label="基本配置を変更", command=self.change_primary_slot)
            menu.add_separator()
            menu.add_command(label="敵を複製", command=self.duplicate_enemy)
            menu.add_command(label="敵を削除", command=self.delete_enemy)
        self._pop_context(menu, event)

    def _wave_row_at(self, y: int) -> int | None:
        """Return an actual row only; nearest() alone also selects blank space."""
        if not 0 <= y < self.wave_list.winfo_height():
            return None
        index = self.wave_list.nearest(y)
        bounds = self.wave_list.bbox(index)
        if bounds is None or not bounds[1] <= y < bounds[1] + bounds[3]:
            return None
        return index

    def _wave_drag_press(self, event: tk.Event) -> str:
        self._clear_wave_drag()
        self._wave_drag_source = self._wave_row_at(event.y)
        self._wave_drag_press_y = event.y
        self._wave_drag_pointer_y = event.y
        self.wave_list.focus_set()
        # Suppress class bindings so refreshing on selection cannot cancel drag.
        return "break"

    def _wave_drag_motion(self, event: tk.Event) -> str:
        if self._wave_drag_source is None:
            return "break"
        self._wave_drag_pointer_y = event.y
        if not self._wave_drag_active:
            if abs(event.y - self._wave_drag_press_y) < WAVE_DRAG_THRESHOLD_PX:
                return "break"
            self._wave_drag_active = True
        self._update_wave_drag_target(event.y)
        self._schedule_wave_drag_scroll()
        return "break"

    def _wave_insertion_at(self, y: int) -> int:
        count = self.wave_list.size()
        if not count:
            return 0
        if y < 0:
            return self.wave_list.nearest(0)
        if y >= self.wave_list.winfo_height():
            return min(count, self.wave_list.nearest(self.wave_list.winfo_height() - 1) + 1)
        index = self.wave_list.nearest(y)
        bounds = self.wave_list.bbox(index)
        if bounds is None:
            return min(index, count)
        return min(count, index + int(y >= bounds[1] + bounds[3] / 2))

    def _update_wave_drag_target(self, y: int) -> None:
        if self._wave_drag_source is None:
            return
        count = self.wave_list.size()
        insertion = self._wave_insertion_at(y)
        self._wave_drag_insertion = insertion
        ordered = sorted_waves(self.document)
        if self._wave_drag_source >= len(ordered) or count != len(ordered):
            self._clear_wave_drag()
            return
        _, destination = reorder_wave_keys(ordered, self._wave_drag_source, insertion)
        self._wave_drag_hint.set(f"移動先: {destination + 1}番目")
        # An insertion line communicates before/after even with identical titles.
        marker = self._wave_drag_marker
        if marker is None or not count:
            return
        row = min(insertion, count - 1)
        bounds = self.wave_list.bbox(row)
        if bounds is None:
            marker.place_forget()
            return
        line_y = bounds[1] + (bounds[3] if insertion == count else 0)
        line_y = max(1, min(self.wave_list.winfo_height() - 3, line_y))
        marker.place(x=1, y=line_y, width=max(1, self.wave_list.winfo_width() - 2), height=3)
        marker.lift()

    def _schedule_wave_drag_scroll(self) -> None:
        if not self._wave_drag_active or self._wave_drag_scroll_after is not None:
            return
        if (self._wave_drag_pointer_y < WAVE_DRAG_AUTOSCROLL_MARGIN_PX or
                self._wave_drag_pointer_y >= self.wave_list.winfo_height() - WAVE_DRAG_AUTOSCROLL_MARGIN_PX):
            self._wave_drag_scroll_after = self.root.after(
                WAVE_DRAG_AUTOSCROLL_DELAY_MS, self._wave_drag_autoscroll)

    def _wave_drag_autoscroll(self) -> None:
        self._wave_drag_scroll_after = None
        if not self._wave_drag_active:
            return
        y = self._wave_drag_pointer_y
        first, last = self.wave_list.yview()
        if y < WAVE_DRAG_AUTOSCROLL_MARGIN_PX and first > 0:
            self.wave_list.yview_scroll(-1, "units")
        elif y >= self.wave_list.winfo_height() - WAVE_DRAG_AUTOSCROLL_MARGIN_PX and last < 1:
            self.wave_list.yview_scroll(1, "units")
        else:
            return
        self._update_wave_drag_target(y)
        self._schedule_wave_drag_scroll()

    def _clear_wave_drag(self) -> None:
        if self._wave_drag_scroll_after is not None:
            self.root.after_cancel(self._wave_drag_scroll_after)
            self._wave_drag_scroll_after = None
        if self._wave_drag_marker is not None:
            self._wave_drag_marker.place_forget()
        self._wave_drag_source = None
        self._wave_drag_insertion = None
        self._wave_drag_active = False
        self._wave_drag_hint.set("ドラッグして並べ替え")

    def _wave_drag_release(self, event: tk.Event) -> str:
        source = self._wave_drag_source
        dragging = self._wave_drag_active
        insertion = self._wave_drag_insertion
        self._clear_wave_drag()
        if source is None:
            return "break"
        names = sorted_waves(self.document)
        if source >= len(names):
            return "break"
        if not dragging:
            # Click selects; drag reorders. Do not turn one into the other.
            self.current_wave = names[source]
            self.selected_slot = None
            self.refresh_all()
            return "break"
        # Dropping outside the Wave list cancels the move. A small vertical
        # margin allows releasing after auto-scroll at the top/bottom edge.
        if (insertion is None or event.x < 0 or event.x >= self.wave_list.winfo_width() or
                event.y < -WAVE_DRAG_AUTOSCROLL_MARGIN_PX or
                event.y > self.wave_list.winfo_height() + WAVE_DRAG_AUTOSCROLL_MARGIN_PX):
            return "break"
        new_order, destination = reorder_wave_keys(names, source, insertion)
        if new_order != names:
            # The existing confirmation previews the exact renumbering. A single
            # successful drag becomes one undoable change; cancel leaves it intact.
            self._reorder(new_order, destination, "Waveをドラッグで移動")
        return "break"

    def _wave_drag_escape(self, _event: tk.Event) -> str:
        self._clear_wave_drag()
        return "break"

    def _wave_context_menu(self, event: tk.Event) -> None:
        index = self.wave_list.nearest(event.y)
        names = sorted_waves(self.document)
        if not 0 <= index < len(names):
            return
        self.current_wave = names[index]
        self.selected_slot = None
        self.refresh_all()
        menu = tk.Menu(self.root, tearoff=False)
        for label, callback in (("Waveを複製", self.duplicate_wave),
                                ("この前にWaveを挿入", self.insert_wave),
                                ("上へ移動", lambda: self.move_wave(-1)),
                                ("下へ移動", lambda: self.move_wave(1)),
                                ("Waveを削除", self.delete_wave)):
            menu.add_command(label=label, command=callback)
        self._pop_context(menu, event)

    def _auto_candidate_context_menu(self, event: tk.Event) -> None:
        if self._current_mode() != "auto":
            return
        index = self.auto_candidate_list.nearest(event.y)
        if not 0 <= index < len(self._current_auto().get("candidates", [])):
            return
        self.selected_slot = str(index)
        self.refresh_all()
        menu = tk.Menu(self.root, tearoff=False)
        menu.add_command(label="Enemy IDを変更", command=self._focus_enemy_id)
        menu.add_command(label="Drop候補を追加", command=self.add_drop)
        menu.add_separator()
        menu.add_command(label="候補を複製", command=self.duplicate_enemy)
        menu.add_command(label="候補を削除", command=self.delete_enemy)
        self._pop_context(menu, event)

    def _drop_context_menu(self, event: tk.Event) -> None:
        if self._selected_enemy() is None:
            return
        iid = self.drop_tree.identify_row(event.y)
        if iid:
            self.drop_tree.selection_set(iid)
        menu = tk.Menu(self.root, tearoff=False)
        menu.add_command(label="Drop候補を追加", command=self.add_drop)
        if self.drop_tree.selection():
            menu.add_command(label="選択した候補を編集", command=self.edit_drop,
                             state="normal" if len(self.drop_tree.selection()) == 1 else "disabled")
            menu.add_command(label="選択した候補を削除", command=self.delete_drop)
        menu.add_separator()
        menu.add_command(label="Dropをコピー", command=self.copy_drops)
        menu.add_command(label="Dropを貼り付け", command=self.paste_drops,
                         state="normal" if self.drop_clipboard is not None else "disabled")
        self._pop_context(menu, event)

    def _board_key(self, event: tk.Event, slot: int) -> str | None:
        if event.keysym in ("Up", "Down", "Left", "Right"):
            row = 0
            col = 0
            for i, r in enumerate(BOARD_ROWS):
                if slot in r:
                    row, col = i, r.index(slot)
                    break
            if event.keysym == "Up": row -= 1
            if event.keysym == "Down": row += 1
            if event.keysym == "Left": col -= 1
            if event.keysym == "Right": col += 1
            if 0 <= row < 3 and 0 <= col < 3:
                self.board_buttons[BOARD_ROWS[row][col]].focus_set()
            return "break"
        if event.keysym in ("Return", "space"):
            self.board_click(slot)
            return "break"
        return None

    def _error(self, title: str, exc: Exception) -> None:
        messagebox.showerror(title, str(exc), parent=self.root)
        self._status_text.set(f"{title}: {exc}")

    def _change(self, mutate: Callable[[], Any]) -> None:
        before = copy.deepcopy(self.document)
        try:
            mutate()
        except QuestError as exc:
            self.document = before
            self._error("編集エラー", exc)
            return
        if self.document == before:
            return
        self.undo_stack.append(before)
        if len(self.undo_stack) > 100:
            self.undo_stack.pop(0)
        self.redo_stack.clear()
        self.dirty = True
        self.refresh_all()
        self.schedule_draft()

    def undo(self) -> None:
        if not self.undo_stack:
            return
        self.redo_stack.append(copy.deepcopy(self.document))
        self.document = self.undo_stack.pop()
        self.dirty = True
        self.refresh_all()
        self.schedule_draft()

    def redo(self) -> None:
        if not self.redo_stack:
            return
        self.undo_stack.append(copy.deepcopy(self.document))
        self.document = self.redo_stack.pop()
        self.dirty = True
        self.refresh_all()
        self.schedule_draft()

    def schedule_draft(self) -> None:
        if self._autosave_after is not None:
            self.root.after_cancel(self._autosave_after)
        self._autosave_after = self.root.after(AUTOSAVE_DELAY_MS, self.autosave)

    def autosave(self) -> bool:
        self._autosave_after = None
        if not self.dirty:
            return True
        try:
            self.store.save_draft(self.workspace, self.quest_id, self.document, self.source_path, self.source_sha)
            self._status_text.set(f"下書き自動保存済み / 正式JSONは未保存 / Quest {self.quest_id}")
            return True
        except (OSError, QuestError, ValueError) as exc:
            self._status_text.set(f"下書き自動保存エラー: {exc}")
            return False

    def _reset_document(self, document: dict[str, Any], quest_id: int, path: Path | None = None, raw: bytes | None = None) -> None:
        self.document = copy.deepcopy(document)
        self.quest_id = quest_id
        self._id_var.set(str(quest_id))
        self.current_wave = sorted_waves(document)[0] if sorted_waves(document) else "wave1"
        self.selected_slot = None
        self.undo_stack.clear()
        self.redo_stack.clear()
        self.dirty = False
        self.source_path = path
        self.source_bytes = raw
        self.source_sha = file_sha256(raw) if raw is not None else None
        self.refresh_all()
        self._prompt_restore_draft()

    def _guard_unsaved(self) -> bool:
        if not self.dirty:
            return True
        choice = messagebox.askyesnocancel("未保存の変更", "正式JSONに未保存の変更があります。下書きを保存して切り替えますか？\nはい: 下書き保存して切替 / いいえ: 下書きも破棄 / キャンセル: 継続", parent=self.root)
        if choice is None:
            return False
        if choice:
            if not self.autosave():
                self._error("下書き保存", QuestError("下書きの保存に失敗しました。編集状態を維持します。"))
                return False
        else:
            self.store.discard_draft(self.workspace, self.quest_id)
        return True

    def new_quest(self) -> None:
        if not self._guard_unsaved():
            return
        raw = simpledialog.askstring("新規Quest", "Quest ID（u32）:", initialvalue=str(self.quest_id), parent=self.root)
        if raw is None:
            return
        try:
            quest_id = u32_from_text(raw)
            if self.workspace:
                target = quest_output_path(self.workspace, quest_id)
                if target.exists():
                    messagebox.showwarning("既存ID", "同じIDのQuestが存在します。Quest一覧から開くか別IDを指定してください。", parent=self.root)
                    return
            self._reset_document(empty_quest(), quest_id)
            self._status_text.set(f"新規Quest {quest_id}: Wave1に敵を配置してください。")
        except (QuestError, OSError) as exc:
            self._error("新規作成", exc)

    def duplicate_quest(self) -> None:
        raw = simpledialog.askstring("Quest複製", "新しいQuest ID:", parent=self.root)
        if raw is None:
            return
        try:
            qid = u32_from_text(raw)
            if qid == self.quest_id:
                raise QuestError("複製先は別のQuestIDを指定してください。")
            if self.workspace and quest_output_path(self.workspace, qid).exists():
                raise QuestError("複製先のQuestIDは既に存在します。")
            if not self._guard_unsaved():
                return
            doc = copy.deepcopy(self.document)
            self._reset_document(doc, qid)
            self.dirty = True
            self.schedule_draft()
        except (QuestError, OSError) as exc:
            self._error("Quest複製", exc)

    def _change_id(self) -> None:
        try:
            next_id = u32_from_text(self._id_var.get())
            if next_id == self.quest_id:
                return
            if self.workspace and quest_output_path(self.workspace, next_id).exists():
                raise QuestError("このQuest IDのファイルは既に存在します。")
            if not messagebox.askyesno("QuestID変更", f"出力ファイル名を{self.quest_id}.json → {next_id}.jsonに変更しますか？\n元ファイルは削除しません。", parent=self.root):
                self._id_var.set(str(self.quest_id))
                return
            if self.dirty:
                self.autosave()
            self.quest_id = next_id
            self.source_path = None
            self.source_bytes = None
            self.source_sha = None
            self.dirty = True
            self.refresh_all()
            self.schedule_draft()
        except (QuestError, OSError) as exc:
            self._id_var.set(str(self.quest_id))
            self._error("QuestID変更", exc)

    def _restore_last_workspace(self) -> None:
        settings = self.store.home / "settings.json"
        if not settings.is_file():
            suite_out = Path(__file__).resolve().parents[2] / "out"
            if (suite_out / "quest").is_dir():
                self.workspace = suite_out.resolve()
                self._workspace_label.set("ワークスペース: " + str(self.workspace))
                self.reload_quest_list()
            return
        try:
            obj, _ = load_json_file(settings)
            raw = obj.get("workspace") if isinstance(obj, dict) else None
            if isinstance(raw, str) and Path(raw).is_dir():
                self.workspace = Path(raw).resolve()
                self._workspace_label.set("ワークスペース: " + str(self.workspace))
                self.reload_quest_list()
        except (QuestError, OSError):
            pass

    def choose_workspace(self) -> None:
        path = filedialog.askdirectory(title="Assetsリポジトリのルートを選択", parent=self.root,
                                       initialdir=str(self.workspace or Path.home()))
        if not path:
            return
        try:
            directory = Path(path).resolve(strict=True)
            # Selecting a different workspace must not silently reinterpret current source baseline.
            if self.dirty and not self._guard_unsaved():
                return
            from quest_core import safe_quest_dir
            safe_quest_dir(directory)
            self.workspace = directory
            self._workspace_label.set("ワークスペース: " + str(directory) + " / 保存先: quest/<id>.json")
            settings = json.dumps({"workspace": str(directory)}, ensure_ascii=False).encode("utf-8")
            self.store._atomic_replace(self.store.home / "settings.json", settings)
            self.reload_quest_list()
            self._status_text.set("Assetsリポジトリ選択済み（外部アップロードなし）")
        except (QuestError, OSError) as exc:
            self._error("ワークスペース", exc)

    def _queue_quest_search(self, *_args: Any) -> None:
        if self._quest_search_after is not None:
            self.root.after_cancel(self._quest_search_after)
        self._quest_search_after = self.root.after(QUEST_SEARCH_DELAY_MS, self.reload_quest_list)

    def reload_quest_list(self) -> None:
        if self._quest_search_after is not None:
            self.root.after_cancel(self._quest_search_after)
            self._quest_search_after = None
        for row in self.quest_tree.get_children():
            self.quest_tree.delete(row)
        if self.workspace is None:
            self._quest_count_label.set("Quest 0件 / ワークスペース未選択")
            return
        try:
            count = 0
            filter_text = self._quest_filter.get().strip()
            for qid, path, updated in list_quests(self.workspace):
                if filter_text and filter_text not in str(qid):
                    continue
                stamp = datetime.fromtimestamp(updated).strftime("%Y-%m-%d %H:%M")
                self.quest_tree.insert("", "end", iid=str(qid), values=(qid, stamp))
                count += 1
            self._quest_count_label.set(f"表示 {count}件" + (" / 絞り込み中" if filter_text else ""))
        except (QuestError, OSError) as exc:
            self._error("Quest一覧", exc)

    def open_selected_quest(self) -> None:
        selection = self.quest_tree.selection()
        if not selection or self.workspace is None:
            return
        qid = int(selection[0])
        try:
            path = quest_output_path(self.workspace, qid)
            self.open_quest_path(path, qid)
        except (QuestError, OSError) as exc:
            self._error("Questを開く", exc)

    def open_quest_dialog(self) -> None:
        path = filedialog.askopenfilename(title="Quest定義JSONを開く", filetypes=[("JSON", "*.json")],
                                          initialdir=str(self.workspace or Path.home()), parent=self.root)
        if not path:
            return
        match = QUEST_FILE_RE.fullmatch(Path(path).name)
        qid = int(match.group(1)) if match else None
        if qid is None or not valid_quest_id(qid):
            raw = simpledialog.askstring("Quest ID", "元ファイル名が標準形ではありません。出力先Quest IDを入力してください。", initialvalue=str(self.quest_id), parent=self.root)
            if raw is None:
                return
            try:
                qid = u32_from_text(raw)
            except QuestError as exc:
                self._error("Quest ID", exc)
                return
        self.open_quest_path(Path(path), qid)

    def open_quest_path(self, path: Path, qid: int) -> None:
        if not self._guard_unsaved():
            return
        try:
            if path.suffix.lower() != ".json":
                raise QuestError("JSONファイルを選択してください。")
            doc, raw = load_json_file(path)
            findings = validate_quest(doc)
            errors = [f for f in findings if f.severity == "error"]
            if errors:
                self._show_text("インポートは中止しました（元データ保持）", "\n".join(f"{f.path} {f.message}" for f in errors) + "\n\n--- 元JSON ---\n" + raw.decode("utf-8", errors="replace"))
                return
            self._reset_document(doc, qid, path.resolve(), raw)
            self._status_text.set(f"読み込み: {path} / Quest {qid}")
        except (QuestError, OSError) as exc:
            # Invalid files are never auto-corrected or overwritten.
            self._error("Quest読込", exc)
            try:
                self._show_text("読込対象（元ファイルは保持）", path.read_text(encoding="utf-8", errors="replace"))
            except OSError:
                pass

    def _prompt_restore_draft(self) -> None:
        path = self.store.draft_path(self.workspace, self.quest_id)
        if not path.is_file():
            return
        try:
            draft, base_hash = self.store.load_draft(self.workspace, self.quest_id)
            if any(f.severity == "error" for f in validate_quest(draft)):
                self._status_text.set("旧形式または不正な下書きは復元できません（新版のみ対応）。")
                return
            if draft == self.document:
                self.store.discard_draft(self.workspace, self.quest_id)
                return
            try:
                new_bytes = serialize_quest(draft, validate=False)
            except (KeyError, TypeError, ValueError):
                new_bytes = "(下書きのプレビュー不可)\n".encode("utf-8")
            compare = diff_text(self.source_bytes, new_bytes, "正式JSON", "下書き")
            choice = self._choice_with_diff("下書きの復旧", "以前の下書きが見つかりました。差分を確認して選択してください。", compare,
                                            ("下書きを復元", "下書きを破棄", "保持して閉じる"))
            if choice == 0:
                self.document = draft
                self.dirty = True
                self.undo_stack.clear()
                self.redo_stack.clear()
                self.refresh_all()
                self.schedule_draft()
            elif choice == 1:
                self.store.discard_draft(self.workspace, self.quest_id)
        except (QuestError, OSError) as exc:
            self._error("下書き復旧", exc)

    def _choice_with_diff(self, title: str, description: str, detail: str, options: tuple[str, str, str]) -> int:
        window = tk.Toplevel(self.root)
        window.title(title)
        window.geometry("900x560")
        window.transient(self.root)
        window.grab_set()
        ttk.Label(window, text=description, wraplength=820).pack(anchor="w", padx=12, pady=8)
        text = tk.Text(window, font=("Courier New", 10), wrap="none")
        text.insert("1.0", detail)
        text.configure(state="disabled")
        text.pack(fill="both", expand=True, padx=12, pady=4)
        row = ttk.Frame(window)
        row.pack(pady=10)
        choice = [2]
        for i, label in enumerate(options):
            ttk.Button(row, text=label, command=lambda n=i: (choice.__setitem__(0, n), window.destroy())).pack(side="left", padx=8)
        window.protocol("WM_DELETE_WINDOW", window.destroy)
        self.root.wait_window(window)
        return choice[0]

    def toggle_quest_browser(self) -> None:
        """Give the Wave list more space, without affecting pane sizes."""
        self._quest_browser_visible = not self._quest_browser_visible
        if self._quest_browser_visible:
            self._quest_browser.pack(fill="x", pady=(2, 8), after=self.quest_browser_toggle.master)
            self.quest_browser_toggle.configure(text="一覧を閉じる")
        else:
            self._quest_browser.pack_forget()
            self.quest_browser_toggle.configure(text="一覧を開く")

    def focus_quest_search(self) -> None:
        if not self._quest_browser_visible:
            self.toggle_quest_browser()
        self.search_entry.focus_set()
        self.search_entry.selection_range(0, "end")

    def navigate_wave(self, offset: int) -> None:
        """Fast navigation independent of the ordering/drag workflow."""
        waves = sorted_waves(self.document)
        if self.current_wave not in waves:
            return
        index = waves.index(self.current_wave) + offset
        if 0 <= index < len(waves):
            self.current_wave = waves[index]
            self.selected_slot = None
            self.multi_mode = False
            self.refresh_all()

    def _wave_selected(self, event: tk.Event | None = None) -> None:
        if self._refreshing:
            return
        selected = self.wave_list.curselection()
        if not selected:
            return
        names = sorted_waves(self.document)
        if selected[0] >= len(names):
            return
        self.current_wave = names[selected[0]]
        self.selected_slot = None
        self.refresh_all()

    def _current_placements(self) -> dict[str, Any]:
        return wave_enemies(self.document.get(self.current_wave, {}))

    def _current_mode(self) -> str:
        return wave_mode(self.document.get(self.current_wave, {}))

    def _current_auto(self) -> dict[str, Any]:
        return self.document[self.current_wave]["placement"]

    def _require_fixed(self) -> bool:
        if self._current_mode() != "fixed":
            self._status_text.set("自動配置のマス位置は仕様未確定です。候補一覧から編集してください。")
            return False
        return True

    def change_wave_mode(self, _event: tk.Event | None = None) -> None:
        old_mode = self._current_mode()
        new_mode = MODE_VALUES.get(self._mode_var.get(), self._mode_var.get())
        if new_mode not in MODE_LABELS:
            self._mode_var.set(MODE_LABELS[old_mode])
            return
        if old_mode == new_mode:
            return
        if old_mode == "fixed":
            occupied_count = len(self._current_placements())
        else:
            occupied_count = len(self._current_auto().get("candidates", []))
        if occupied_count and not messagebox.askyesno("配置モード変更",
            f"{self.current_wave}の{old_mode}配置から{new_mode}配置へ変更します。\n"
            f"現在の敵・候補 {occupied_count}件とDrop設定は新しいモードへ引き継がれません。\n"
            "実行後はUndoで元に戻せます。続行しますか？", parent=self.root):
            self._mode_var.set(MODE_LABELS[old_mode])
            return
        def mutate() -> None:
            self.document[self.current_wave] = empty_fixed_wave() if new_mode == "fixed" else empty_auto_wave()
            self.selected_slot = None
        self._change(mutate)

    def apply_auto_range(self) -> None:
        if self._current_mode() != "auto":
            return
        try:
            raw_min = self._auto_min_var.get().strip()
            raw_max = self._auto_max_var.get().strip()
            if not (raw_min.isascii() and raw_min.isdecimal() and raw_max.isascii() and raw_max.isdecimal()):
                raise QuestError("出現数は1～9の整数で指定してください。")
            minimum, maximum = int(raw_min), int(raw_max)
            if not 1 <= minimum <= maximum <= 9:
                raise QuestError("1 <= 最小体数 <= 最大体数 <= 9 の範囲です。")
            def mutate() -> None:
                placement = self._current_auto()
                placement["min_count"] = minimum
                placement["max_count"] = maximum
            self._change(mutate)
        except QuestError as exc:
            self._error("自動配置", exc)

    def add_auto_candidate(self) -> None:
        if self._current_mode() != "auto":
            return
        eid = self._choose_enemy_id("自動配置候補", "候補Enemy ID（u32）:")
        if eid is None:
            return
        try:
            def mutate() -> None:
                candidates = self._current_auto()["candidates"]
                candidates.append({"id": eid, "drop": {}})
                self.selected_slot = str(len(candidates) - 1)
            self._change(mutate)
        except QuestError as exc:
            self._error("候補追加", exc)

    def _auto_candidate_selected(self, _event: tk.Event | None = None) -> None:
        if self._refreshing or self._current_mode() != "auto":
            return
        selected = self.auto_candidate_list.curselection()
        if selected:
            self.selected_slot = str(selected[0])
            self.refresh_all()

    def _selected_enemy(self) -> dict[str, Any] | None:
        if self.selected_slot is None:
            return None
        return self._current_placements().get(self.selected_slot)

    def add_wave(self) -> None:
        index = max((wave_sort_key(w) for w in sorted_waves(self.document)), default=0) + 1
        def mutate() -> None:
            self.document[f"wave{index}"] = empty_fixed_wave()
            self.current_wave = f"wave{index}"
            self.selected_slot = None
        self._change(mutate)

    def duplicate_wave(self) -> None:
        if self.current_wave not in self.document:
            return
        index = max((wave_sort_key(w) for w in sorted_waves(self.document)), default=0) + 1
        def mutate() -> None:
            self.document[f"wave{index}"] = copy.deepcopy(self.document[self.current_wave])
            self.current_wave = f"wave{index}"
            self.selected_slot = None
        self._change(mutate)

    def _reorder(self, order: list[str], selected_index: int, action_name: str) -> None:
        before = ", ".join(sorted_waves(self.document))
        mapping = ", ".join(f"{name} → wave{i}" for i, name in enumerate(order, 1))
        if not messagebox.askyesno(action_name, f"Wave番号を再採番します。\n既存Wave: {before}\n移動・番号対応: {mapping}\n実際のWave内容の並びを変更しますか？", parent=self.root):
            return
        def mutate() -> None:
            self.document = reindex_waves(self.document, order)
            self.current_wave = f"wave{selected_index+1}"
            self.selected_slot = None
        self._change(mutate)

    def insert_wave(self) -> None:
        names = sorted_waves(self.document)
        if self.current_wave not in names:
            return
        index = names.index(self.current_wave)
        # Temporary key only lives in memory within the transaction; never exported.
        if not messagebox.askyesno("Wave挿入", "選択中のWaveの直前に空Waveを挿入し、全Waveを連番に再採番しますか？", parent=self.root):
            return
        def mutate() -> None:
            ordered = [copy.deepcopy(self.document[name]) for name in names]
            ordered.insert(index, empty_fixed_wave())
            self.document = {f"wave{i+1}": wave for i, wave in enumerate(ordered)}
            self.current_wave = f"wave{index+1}"
            self.selected_slot = None
        self._change(mutate)

    def move_wave(self, offset: int) -> None:
        names = sorted_waves(self.document)
        if self.current_wave not in names:
            return
        old = names.index(self.current_wave)
        new = old + offset
        if not 0 <= new < len(names):
            return
        names[old], names[new] = names[new], names[old]
        self._reorder(names, new, "Wave移動")

    def delete_wave(self) -> None:
        names = sorted_waves(self.document)
        if len(names) <= 1:
            messagebox.showinfo("Wave削除", "Waveは少なくとも1つ必要です。", parent=self.root)
            return
        current = self.current_wave
        wave = self.document[current]
        records = wave_enemies(wave)
        drops = sum(len(enemy.get("drop", {})) for enemy in records.values())
        if not messagebox.askyesno("Wave削除", f"{current}（敵{len(records)}体、Drop候補{drops}件）を削除し、残りのWaveを連番化しますか？\nUndoで復元できます。", parent=self.root):
            return
        def mutate() -> None:
            order = [w for w in names if w != current]
            self.document = reindex_waves(self.document, order)
            self.current_wave = f"wave{min(names.index(current), len(order)-1)+1}"
            self.selected_slot = None
        self._change(mutate)

    def board_click(self, slot: int) -> None:
        if not self._require_fixed():
            return
        placements = self._current_placements()
        # occupied_slots expects the full Wave definition, not its slots map.
        # Passing only slots makes every occupied tile appear vacant here,
        # while _place_enemy subsequently rejects it as already occupied.
        owner = occupied_slots(self.document[self.current_wave]).get(slot)
        if self.multi_mode and self.selected_slot:
            if slot == int(self.selected_slot):
                self._status_text.set("基本配置は追加占有として指定できません。")
                return
            if owner is not None and owner != self.selected_slot:
                self._status_text.set(f"配置{slot}は配置{owner}の敵が占有しています。")
                self.root.bell()
                return
            def mutate() -> None:
                extras = placements[self.selected_slot]["multi"]
                if slot in extras:
                    extras.remove(slot)
                else:
                    extras.append(slot)
            self._change(mutate)
        elif owner is not None:
            self.selected_slot = owner
            self.refresh_all()
        else:
            self._place_enemy(slot)

    def _place_enemy(self, slot: int) -> None:
        if not self._require_fixed():
            return
        if slot in occupied_slots(self.document[self.current_wave]):
            self._error("配置", QuestError(f"配置{slot}は既に占有されています。"))
            return
        enemy_id = self._choose_enemy_id("敵を配置", f"配置{slot}のEnemy ID（u32）:")
        if enemy_id is None:
            return
        def mutate() -> None:
            self._current_placements()[str(slot)] = {"id": enemy_id, "multi": [], "drop": {}}
            self.selected_slot = str(slot)
        self._change(mutate)

    def add_enemy_dialog(self) -> None:
        if self._current_mode() == "auto":
            self.add_auto_candidate()
            return
        used = occupied_slots(self.document[self.current_wave])
        available = [n for n in range(1, 10) if n not in used]
        if not available:
            messagebox.showinfo("敵を配置", "空きマスがありません。", parent=self.root)
            return
        raw = simpledialog.askstring("配置番号", f"空き配置を指定してください: {available}", initialvalue=str(available[0]), parent=self.root)
        if raw is None:
            return
        if not raw.isascii() or not raw.isdigit() or int(raw) not in available:
            self._error("配置番号", QuestError("空きマスの1～9を指定してください。"))
            return
        self._place_enemy(int(raw))

    def toggle_multi_mode(self) -> None:
        if not self._require_fixed():
            return
        if self._selected_enemy() is None:
            messagebox.showinfo("追加占有", "先に敵を選択してください。", parent=self.root)
            return
        self.multi_mode = not self.multi_mode
        self.refresh_all()

    def edit_extra_slots(self) -> None:
        if not self._require_fixed():
            return
        enemy = self._selected_enemy()
        if enemy is None:
            return
        raw = simpledialog.askstring("追加占有マス", "追加する配置番号をカンマ区切りで入力してください（空文字で解除）:",
                                     initialvalue=",".join(map(str, sorted(enemy["multi"]))), parent=self.root)
        if raw is None:
            return
        try:
            tokens = [s.strip() for s in raw.split(",") if s.strip()]
            slots = [int(s) for s in tokens if s.isascii() and s.isdigit()]
            if len(slots) != len(tokens) or len(set(slots)) != len(slots) or any(s < 1 or s > 9 for s in slots):
                raise QuestError("追加マスは重複のない1～9の整数です。")
            owner = occupied_slots(self.document[self.current_wave])
            for slot in slots:
                if slot == int(self.selected_slot or "0"):
                    raise QuestError("基本配置はmultiに追加できません。")
                if slot in owner and owner[slot] != self.selected_slot:
                    raise QuestError(f"配置{slot}は配置{owner[slot]}の敵が占有しています。")
            self._change(lambda: enemy.__setitem__("multi", slots))
        except QuestError as exc:
            self._error("追加占有", exc)

    def change_primary_slot(self) -> None:
        if not self._require_fixed():
            return
        enemy = self._selected_enemy()
        if enemy is None or self.selected_slot is None:
            return
        current_slot = self.selected_slot
        occupancy = occupied_slots(self.document[self.current_wave])
        allowed = [n for n in range(1, 10) if n not in occupancy or occupancy[n] == current_slot]
        raw = simpledialog.askstring("基本配置変更", f"新しい基本配置を指定してください: {allowed}\n旧基本配置は空きになります（新基本配置が追加占有マスなら旧基本配置を追加占有へ変更）。",
                                     initialvalue=current_slot, parent=self.root)
        if raw is None:
            return
        try:
            number = int(raw) if raw.isascii() and raw.isdigit() else -1
            if number not in allowed:
                raise QuestError("新しい基本配置が不正か、他の敵に占有されています。")
            new_slot = str(number)
            if new_slot == current_slot:
                return
            def mutate() -> None:
                placement = self._current_placements().pop(current_slot)
                if number in placement["multi"]:
                    placement["multi"].remove(number)
                    placement["multi"].append(int(current_slot))
                placement["multi"].sort()
                self._current_placements()[new_slot] = placement
                self.selected_slot = new_slot
            self._change(mutate)
        except QuestError as exc:
            self._error("基本配置変更", exc)

    def apply_enemy_id(self) -> None:
        enemy = self._selected_enemy()
        if enemy is None:
            return
        try:
            new_id = u32_from_text(self._enemy_var.get())
            if new_id == enemy["id"]:
                return
            if enemy["drop"] and not messagebox.askyesno("EnemyID変更", "既存のmulti・Dropを保持してEnemyIDだけ変更しますか？", parent=self.root):
                return
            self._change(lambda: enemy.__setitem__("id", new_id))
        except QuestError as exc:
            self._error("EnemyID", exc)

    def delete_enemy(self) -> None:
        if self._selected_enemy() is None:
            return
        slot = self.selected_slot
        assert slot is not None
        noun = "候補" if self._current_mode() == "auto" else "配置"
        if not messagebox.askyesno("敵の削除", f"{noun}{slot}の敵と、そのDropを削除しますか？", parent=self.root):
            return
        def mutate() -> None:
            if self._current_mode() == "auto":
                self._current_auto()["candidates"].pop(int(slot))
            else:
                self._current_placements().pop(slot, None)
            self.selected_slot = None
        self._change(mutate)

    def duplicate_enemy(self) -> None:
        enemy = self._selected_enemy()
        if enemy is None:
            return
        if self._current_mode() == "auto":
            def mutate() -> None:
                self._current_auto()["candidates"].append(copy.deepcopy(enemy))
                self.selected_slot = str(len(self._current_auto()["candidates"]) - 1)
            self._change(mutate)
            return
        free = [n for n in range(1, 10) if n not in occupied_slots(self.document[self.current_wave])]
        if not free:
            messagebox.showinfo("敵複製", "空きマスがありません。", parent=self.root)
            return
        raw = simpledialog.askstring("敵複製", f"複製先の基本配置: {free}\nmultiは空で複製します。", initialvalue=str(free[0]), parent=self.root)
        if raw is None:
            return
        if not raw.isdigit() or int(raw) not in free:
            self._error("敵複製", QuestError("空きマスを指定してください。"))
            return
        def mutate() -> None:
            cloned = copy.deepcopy(enemy)
            cloned["multi"] = []
            self._current_placements()[raw] = cloned
            self.selected_slot = raw
        self._change(mutate)

    def _scan_sprite_catalog(self, force: bool = False) -> tuple[SpriteCatalogRow, ...]:
        """Only index exact filenames; never parse every ExportJson just for a list."""
        if self._sprite_catalog_rows is None or force:
            self._sprite_catalog_rows = scan_sprite_catalog(self.sprite_dir, self.catalogs["enemies"])
        return self._sprite_catalog_rows

    def _choose_enemy_id(self, title: str, prompt: str, initial: str = "",
                         require_catalog: bool = False) -> int | None:
        """Select an Enemy ID via sprite filenames and optional enemy master mapping.

        If no filenames exist, retain the numeric-input method. A sprite ID is
        NOT silently assumed to be an Enemy ID when the master lacks a mapping.
        """
        try:
            rows = self._scan_sprite_catalog()
        except QuestError as exc:
            self._error("スプライト一覧", exc)
            return None
        if not rows:
            if require_catalog:
                messagebox.showinfo("スプライトID一覧",
                                    "対象のExportJsonが見つかりません。\n" + str(self.sprite_dir),
                                    parent=self.root)
                return None
            raw = simpledialog.askstring(title, prompt, initialvalue=initial, parent=self.root)
            if raw is None:
                return None
            try:
                return u32_from_text(raw)
            except QuestError as exc:
                self._error("Enemy ID", exc)
                return None
        window = tk.Toplevel(self.root)
        window.title("ExportJson ID一覧 / " + title)
        window.geometry("780x575")
        window.minsize(620, 420)
        window.transient(self.root)
        window.grab_set()
        ttk.Label(window, text=("ファイル名 mini_<ID>_l.ExportJson を一覧化しています。\n"
                                "ファイルのIDはCharacter / Sprite IDです。敵マスターのcharacter_idと照合した場合だけEnemy IDが確定します。"),
                  justify="left", wraplength=735).pack(anchor="w", padx=12, pady=(9, 5))
        search_var = tk.StringVar()
        count_var = tk.StringVar()
        header = ttk.Frame(window)
        header.pack(fill="x", padx=12, pady=4)
        ttk.Label(header, text="検索（ID）").pack(side="left")
        field = ttk.Entry(header, textvariable=search_var)
        field.pack(side="left", fill="x", expand=True, padx=7)
        ttk.Label(header, textvariable=count_var).pack(side="left")
        table_wrap = ttk.Frame(window)
        table_wrap.pack(fill="both", expand=True, padx=12, pady=6)
        tree = ttk.Treeview(table_wrap, columns=("sprite", "enemy", "status", "file"), show="headings", selectmode="browse")
        for key, label, width in (("sprite", "Sprite / Character ID", 150),
                                   ("enemy", "Enemy ID", 100), ("status", "照合", 140),
                                   ("file", "ExportJson", 260)):
            tree.heading(key, text=label)
            tree.column(key, width=width, stretch=(key == "file"))
        scroll = ttk.Scrollbar(table_wrap, command=tree.yview, orient="vertical")
        tree.configure(yscrollcommand=scroll.set)
        tree.pack(side="left", fill="both", expand=True)
        scroll.pack(side="right", fill="y")
        displayed: dict[str, SpriteCatalogRow] = {}
        entries = list(rows)
        def update_rows() -> None:
            query = search_var.get().strip().casefold()
            tree.delete(*tree.get_children())
            displayed.clear()
            display_limit = 1000
            matches = 0
            for index, record in enumerate(entries):
                if query and query not in str(record.sprite_id) and (record.enemy_id is None or query not in str(record.enemy_id)):
                    continue
                matches += 1
                if matches > display_limit:
                    continue
                row_id = str(index)
                displayed[row_id] = record
                tree.insert("", "end", iid=row_id, values=(record.sprite_id,
                            str(record.enemy_id) if record.enemy_id is not None else "未照合",
                            record.source, record.path.name))
            count_var.set(f"表示 {len(displayed)} / 該当 {matches} / 全 {len(entries)}件（多数の場合は検索）")
        search_var.trace_add("write", lambda *_: update_rows())
        update_rows()
        manual_var = tk.StringVar(value=initial)
        bottom = ttk.Frame(window)
        bottom.pack(fill="x", padx=12, pady=6)
        ttk.Label(bottom, text="Enemy ID直接入力").pack(side="left")
        manual = ttk.Entry(bottom, width=15, textvariable=manual_var)
        manual.pack(side="left", padx=6)
        result: list[int | None] = [None]
        def commit(value: int, unverified: bool = False) -> None:
            if unverified and not messagebox.askyesno(
                "IDの対応関係を確認",
                f"Sprite / Character ID {value} に対応するEnemy IDは敵マスターで確認できていません。\n"
                "この数値をEnemy IDとして仮入力しますか？（敵マスター未取込なら未検証、取込済みでIDが存在しなければ参照エラーとなります）",
                parent=window):
                return
            result[0] = value
            window.destroy()
        def use_selection(_event: tk.Event | None = None) -> None:
            selected = tree.selection()
            if not selected:
                return
            record = displayed[selected[0]]
            if record.enemy_id is not None:
                commit(record.enemy_id)
            else:
                commit(record.sprite_id, unverified=True)
        def use_manual() -> None:
            try:
                commit(u32_from_text(manual_var.get()))
            except QuestError as exc:
                messagebox.showerror("Enemy ID", str(exc), parent=window)
        ttk.Button(bottom, text="手入力IDを使う", command=use_manual).pack(side="left", padx=4)
        controls = ttk.Frame(window)
        controls.pack(fill="x", padx=12, pady=(2, 10))
        ttk.Button(controls, text="選択したEnemy IDを使う", command=use_selection).pack(side="left", padx=3)
        def rescan() -> None:
            nonlocal entries
            try:
                entries = list(self._scan_sprite_catalog(force=True))
                update_rows()
            except QuestError as exc:
                messagebox.showerror("一覧を再取得", str(exc), parent=window)
        ttk.Button(controls, text="ファイル一覧を再取得", command=rescan).pack(side="left", padx=3)
        ttk.Button(controls, text="キャンセル", command=window.destroy).pack(side="right", padx=3)
        tree.bind("<Double-1>", use_selection)
        field.focus_set()
        self.root.wait_window(window)
        return result[0]

    def select_enemy_from_catalog(self) -> None:
        """Browse ExportJson IDs, and apply a chosen ID to the selected enemy."""
        current = self._selected_enemy()
        value = self._choose_enemy_id("Enemy IDの選択", "Enemy ID（直接入力も可能）:",
                                      str(current["id"]) if current is not None else "",
                                      require_catalog=True)
        if value is None:
            return
        if current is None:
            self._status_text.set(f"Enemy ID {value} を選択しました。配置する場合は空きマスをクリックしてください。")
            return
        self._enemy_var.set(str(value))
        self.apply_enemy_id()

    def bulk_drop_rates(self) -> None:
        """Preview, confirm, and apply one bulk rate change as a single Undo unit."""
        win = tk.Toplevel(self.root)
        win.title("ドロップ率を一括設定")
        win.geometry("820x610")
        win.minsize(650, 480)
        win.transient(self.root)
        win.grab_set()
        ttk.Label(win, text="現在のWave、またはQuest全Waveの敵に対して確率をまとめて変更します。\n"
                  "自動配置は候補エントリ単位で設定します（抽選された個体の確率を変更）。既存の個数は維持されます。",
                  justify="left", wraplength=775).pack(anchor="w", padx=12, pady=(10, 6))
        options = ttk.Frame(win)
        options.pack(fill="x", padx=12, pady=6)
        scope_var = tk.StringVar(value=SCOPE_WAVE)
        ttk.Label(options, text="対象範囲").grid(row=0, column=0, sticky="w", pady=4)
        ttk.Radiobutton(options, text=f"現在のWave ({self.current_wave})", variable=scope_var, value=SCOPE_WAVE).grid(row=0, column=1, sticky="w")
        ttk.Radiobutton(options, text="Quest全体", variable=scope_var, value=SCOPE_QUEST).grid(row=0, column=2, sticky="w")
        item_var = tk.StringVar()
        pct_var = tk.StringVar(value="50")
        count_var = tk.StringVar(value="1")
        add_var = tk.BooleanVar(value=False)
        ttk.Label(options, text="Item ID").grid(row=1, column=0, sticky="w", pady=4)
        ttk.Entry(options, textvariable=item_var, width=17).grid(row=1, column=1, sticky="w")
        ttk.Label(options, text="空欄: 全Itemの既存Dropを変更", foreground="#475467").grid(row=1, column=2, sticky="w")
        ttk.Label(options, text="新しい確率(%)").grid(row=2, column=0, sticky="w", pady=4)
        ttk.Entry(options, textvariable=pct_var, width=17).grid(row=2, column=1, sticky="w")
        ttk.Checkbutton(options, text="Item ID未登録の敵にもDropを追加", variable=add_var).grid(row=3, column=0, columnspan=3, sticky="w", pady=3)
        ttk.Label(options, text="新規追加時の個数").grid(row=4, column=0, sticky="w", pady=4)
        ttk.Entry(options, textvariable=count_var, width=17).grid(row=4, column=1, sticky="w")
        ttk.Label(options, text="個数は追加時のみ使用。既存Dropの個数は変更しません。", foreground="#475467").grid(row=4, column=2, sticky="w")
        preview_text = tk.StringVar(value="内容を入力して「変更内容を確認」を押してください。")
        ttk.Label(win, textvariable=preview_text, wraplength=770, justify="left").pack(anchor="w", padx=12, pady=5)
        panel = ttk.Frame(win)
        panel.pack(fill="both", expand=True, padx=12, pady=5)
        tree = ttk.Treeview(panel, columns=("wave", "location", "enemy", "item", "action", "before"), show="headings")
        for key, label, width in (("wave", "Wave", 80), ("location", "基本配置/候補", 110),
                                   ("enemy", "Enemy ID", 90), ("item", "Item ID", 90),
                                   ("action", "操作", 65), ("before", "変更前(%)", 90)):
            tree.heading(key, text=label)
            tree.column(key, width=width, stretch=False)
        bar = ttk.Scrollbar(panel, orient="vertical", command=tree.yview)
        tree.configure(yscrollcommand=bar.set)
        tree.pack(side="left", fill="both", expand=True)
        bar.pack(side="right", fill="y")
        plan: tuple[Any, ...] = ()
        probability: Decimal | None = None
        count = 1
        snapshot: tuple[Any, ...] | None = None
        def inputs() -> tuple[Any, ...]:
            return (scope_var.get(), item_var.get(), pct_var.get(), add_var.get(), count_var.get(), self.current_wave)
        def recalc() -> None:
            nonlocal plan, probability, count, snapshot
            tree.delete(*tree.get_children())
            plan, probability, count = plan_drop_rates(
                self.document, scope_var.get(), self.current_wave,
                item_var.get(), pct_var.get(), add_var.get(), count_var.get())
            snapshot = inputs()
            for index, change in enumerate(plan[:1000]):
                mode = self.document[change.wave]["placement"]["mode"]
                position = ("基本配置 " if mode == "fixed" else "候補 ") + (
                    change.placement if mode == "fixed" else str(int(change.placement) + 1))
                tree.insert("", "end", iid=str(index), values=(change.wave, position,
                            change.enemy_id, change.item_id, change.action, change.old_percent))
            preview_text.set(f"変更予定 {len(plan)}件（確率 {pct_var.get()}%） / うち新規追加 "
                             f"{sum(x.action == '追加' for x in plan)}件。表示は最大1000件です。")
        def commit() -> None:
            nonlocal plan, probability, count
            try:
                if snapshot != inputs():
                    recalc()
                if not plan or probability is None:
                    messagebox.showinfo("一括設定", "変更対象はありません。", parent=win)
                    return
                proposed = copy.deepcopy(self.document)
                apply_drop_rates(proposed, plan, probability, count)
                baseline = {(f.code, f.path) for f in validate_quest(self.document) if f.severity == "error"}
                fresh = [f for f in validate_quest(proposed) if f.severity == "error" and (f.code, f.path) not in baseline]
                extra = ("\n\n新しく発生する検証エラー:\n" + "\n".join(f.message for f in fresh[:4]) +
                         "\n正式保存は検証エラーの解消までできません。" if fresh else "")
                prior_warnings = {(f.code, f.path) for f in validate_quest(self.document)
                                  if f.severity == "warning"}
                new_warnings = [f for f in validate_quest(proposed)
                                if f.severity == "warning" and (f.code, f.path) not in prior_warnings
                                and f.code in ("QUEST_AUTO_DROP_BOUND_UNVERIFIED", "QUEST_AUTO_ROUTE_BOUND_UNVERIFIED")]
                if new_warnings:
                    extra += "\n\n自動配置のドロップ枠数に関する新しい注意:\n" +                              "\n".join(f.message for f in new_warnings[:3])
                if not messagebox.askyesno("一括変更の確認",
                    f"{len(plan)}件のDropを{pct_var.get()}%に設定します。\n"
                    f"うち新規追加: {sum(x.action == '追加' for x in plan)}件。\n"
                    "全変更をUndoで1回で取り消せます。" + extra + "\n反映しますか？", parent=win):
                    return
                self._change(lambda: apply_drop_rates(self.document, plan, probability, count))
                win.destroy()
            except (QuestError, ValueError, TypeError) as exc:
                messagebox.showerror("一括設定", str(exc), parent=win)
        actions = ttk.Frame(win)
        actions.pack(fill="x", padx=12, pady=(6, 12))
        def preview() -> None:
            try:
                recalc()
            except (QuestError, ValueError, TypeError) as exc:
                preview_text.set(str(exc))
                tree.delete(*tree.get_children())
        ttk.Button(actions, text="変更内容を確認", command=preview).pack(side="left", padx=3)
        ttk.Button(actions, text="一括反映（Undo対応）", command=commit).pack(side="left", padx=3)
        ttk.Button(actions, text="キャンセル", command=win.destroy).pack(side="right", padx=3)

    def apply_drop_preset(self, percentage: int) -> None:
        """Apply a frequently used probability to selected items in one Undo step."""
        if percentage not in DROP_PRESETS:
            raise ValueError("未対応の確率値です。")
        enemy = self._selected_enemy()
        item_ids = self._selected_drop_keys()
        if enemy is None or not item_ids:
            return
        probability = percent_from_text(str(percentage))
        # Validation belongs to the domain; never silently change counts.
        def mutate() -> None:
            for item_id in item_ids:
                enemy["drop"][item_id]["probability"] = probability
        self._change(mutate)
        self._status_text.set(f"選択した{len(item_ids)}件のDrop確率を{percentage}%に設定しました（Undo対応）。")

    def _drop_double_click(self, event: tk.Event) -> None:
        """Edit probability/count in-place; other columns use full editor."""
        region = self.drop_tree.identify_region(event.x, event.y)
        if region != "cell":
            return
        iid = self.drop_tree.identify_row(event.y)
        column = self.drop_tree.identify_column(event.x)
        names = tuple(self.drop_tree["columns"])
        try:
            name = names[int(column.removeprefix("#")) - 1]
        except (ValueError, IndexError):
            return
        if not iid or not self.drop_tree.exists(iid):
            return
        self.drop_tree.selection_set(iid)
        if name in INLINE_EDITABLE_DROP_COLUMNS:
            self._begin_drop_inline_edit(iid, name)
        else:
            self.edit_drop()

    def _begin_drop_inline_edit(self, item_id: str, column_name: str) -> None:
        if column_name not in INLINE_EDITABLE_DROP_COLUMNS or not self.drop_tree.exists(item_id):
            return
        self._cancel_drop_inline_edit()
        column = f"#{tuple(self.drop_tree['columns']).index(column_name) + 1}"
        bbox = self.drop_tree.bbox(item_id, column)
        if not bbox or bbox[2] <= 0 or bbox[3] <= 0:
            return
        enemy = self._selected_enemy()
        if enemy is None or item_id not in enemy["drop"]:
            return
        value = (format_percent(enemy["drop"][item_id]["probability"])
                 if column_name == "percent" else str(enemy["drop"][item_id]["count"]))
        field = ttk.Entry(self.drop_tree, width=11, font=("", 10))
        field.insert(0, value)
        field.place(x=bbox[0]+1, y=bbox[1]+1, width=max(10, bbox[2]-2), height=max(12, bbox[3]-2))
        self._inline_drop_editor = field
        self._inline_drop_edit_state = {"item": item_id, "column": column_name, "original": value,
                                        "wave": self.current_wave, "slot": self.selected_slot}
        field.focus_set()
        field.selection_range(0, "end")
        field.bind("<Return>", lambda _event: self._commit_drop_inline_edit())
        field.bind("<Escape>", lambda _event: self._cancel_drop_inline_edit())
        field.bind("<FocusOut>", lambda _event: self._commit_drop_inline_edit(on_blur=True))

    def _cancel_drop_inline_edit(self) -> None:
        field = self._inline_drop_editor
        self._inline_drop_editor = None
        self._inline_drop_edit_state = None
        if field is not None:
            field.destroy()

    def _commit_drop_inline_edit(self, on_blur: bool = False) -> str:
        field, state = self._inline_drop_editor, self._inline_drop_edit_state
        if field is None or state is None:
            return "break"
        raw = field.get().strip()
        if raw == state["original"]:
            self._cancel_drop_inline_edit()
            return "break"
        if (self.current_wave, self.selected_slot) != (state["wave"], state["slot"]):
            self._cancel_drop_inline_edit()
            return "break"
        try:
            parsed = (percent_from_text(raw) if state["column"] == "percent"
                      else count_from_text(raw))
        except QuestError:
            if on_blur:
                # Do not trap keyboard focus when the user moves to a new task.
                self._cancel_drop_inline_edit()
                self._status_text.set("入力が不正なため変更は反映しませんでした。確率0～100%／個数1以上の整数です。")
            else:
                self._status_text.set("Drop入力を確認してください。確率は0～100%、個数は1以上の整数です。Escで取消できます。")
                field.configure(foreground="#b42318")
                field.focus_set()
            return "break"
        item_id = state["item"]
        key = "probability" if state["column"] == "percent" else "count"
        self._cancel_drop_inline_edit()
        enemy = self._selected_enemy()
        if enemy is not None and item_id in enemy["drop"]:
            self._change(lambda: enemy["drop"][item_id].__setitem__(key, parsed))
            if self.drop_tree.exists(item_id):
                self.drop_tree.selection_set(item_id)
        return "break"

    def _refresh_drop_controls(self) -> None:
        if not hasattr(self, "_drop_operation_buttons"):
            return
        has_enemy = self._selected_enemy() is not None
        selected = len(self.drop_tree.selection())
        for control in self._drop_preset_buttons:
            control.state(["!disabled"] if has_enemy and selected > 0 else ["disabled"])
        if has_enemy and selected == 1:
            key = self._selected_drop_keys()[0]
            entry = self._selected_enemy()["drop"].get(key)
            if entry is not None:
                self._drop_detail_var.set(
                    f"Item {key}  /  JSON保存値 {format_decimal(entry['probability'])}  /  "
                    f"f32値 {format(ensure_f32(entry['probability']), '.9g')}")
        elif selected > 1:
            self._drop_detail_var.set(f"{selected}行を選択中：下の確率ボタンで一括変更できます。")
        else:
            self._drop_detail_var.set("ダブルクリックで編集（確率・個数は直接入力）。")
        for index, control in enumerate(self._drop_operation_buttons):
            # add, edit, delete, copy, paste, TSV
            enabled = has_enemy
            if index == 1:
                enabled = has_enemy and selected == 1
            elif index == 2:
                enabled = has_enemy and selected > 0
            elif index == 4:
                enabled = has_enemy and self.drop_clipboard is not None
            control.state(["!disabled"] if enabled else ["disabled"])

    def _selected_drop_keys(self) -> list[str]:
        return [str(self.drop_tree.item(row, "values")[0]) for row in self.drop_tree.selection()]

    def _drop_editor(self, current: tuple[str, dict[str, Any]] | None = None) -> tuple[str, dict[str, Any]] | None:
        enemy = self._selected_enemy()
        if enemy is None:
            self._status_text.set("先に敵か自動配置の候補を選択してください。")
            return None
        item_id = current[0] if current else ""
        percent = format_percent(current[1]["probability"]) if current else "50"
        count = str(current[1]["count"]) if current else "1"
        return edit_drop_dialog(self.root, item_id, percent, count,
                                self.catalogs["items"], set(enemy["drop"]),
                                item_id if current else None)

    def add_drop(self) -> None:
        enemy = self._selected_enemy()
        if enemy is None:
            return
        value = self._drop_editor()
        if value is None:
            return
        item, entry = value
        if item in enemy["drop"]:
            self._error("Drop追加", QuestError(f"ItemID {item} は既に追加されています。"))
            return
        self._change(lambda: enemy["drop"].__setitem__(item, entry))

    def edit_drop(self) -> None:
        enemy = self._selected_enemy()
        keys = self._selected_drop_keys()
        if enemy is None or len(keys) != 1:
            return
        old = keys[0]
        value = self._drop_editor((old, enemy["drop"][old]))
        if value is None:
            return
        item, entry = value
        if item != old and item in enemy["drop"]:
            self._error("Drop編集", QuestError("ItemIDが重複します。"))
            return
        def mutate() -> None:
            del enemy["drop"][old]
            enemy["drop"][item] = entry
        self._change(mutate)
        if self.drop_tree.exists(item):
            self.drop_tree.selection_set(item)

    def delete_drop(self) -> None:
        enemy = self._selected_enemy()
        keys = self._selected_drop_keys()
        if enemy is None or not keys:
            return
        self._change(lambda: [enemy["drop"].pop(item, None) for item in keys])

    def clear_drops(self) -> None:
        enemy = self._selected_enemy()
        if enemy is None or not enemy["drop"]:
            return
        if messagebox.askyesno("Drop全削除", "選択敵のDrop候補をすべて削除しますか？", parent=self.root):
            self._change(lambda: enemy.__setitem__("drop", {}))

    def copy_drops(self) -> None:
        enemy = self._selected_enemy()
        if enemy is None:
            return
        keys = self._selected_drop_keys()
        source = enemy["drop"]
        self.drop_clipboard = copy.deepcopy({key: source[key] for key in keys} if keys else source)
        self._status_text.set(f"Drop {len(self.drop_clipboard)}件を内部クリップボードにコピーしました。")
        self._refresh_drop_controls()

    def paste_drops(self) -> None:
        enemy = self._selected_enemy()
        if enemy is None or self.drop_clipboard is None:
            return
        overlaps = set(enemy["drop"]) & set(self.drop_clipboard)
        if overlaps and not messagebox.askyesno("Drop貼付", f"既存のItemID {sorted(overlaps, key=int)} を明示的に置換しますか？", parent=self.root):
            return
        self._change(lambda: enemy["drop"].update(copy.deepcopy(self.drop_clipboard)))

    def paste_tsv(self) -> None:
        enemy = self._selected_enemy()
        if enemy is None:
            return
        window = tk.Toplevel(self.root)
        window.title("Drop TSV貼付")
        window.geometry("590x360")
        ttk.Label(window, text="1行ずつ ItemID<TAB>確率(%)<TAB>個数 を入力します。\n例: 301    12.5    2\n既存ItemIDと重複する行は一括登録しません。", justify="left").pack(anchor="w", padx=10, pady=8)
        field = tk.Text(window, height=10)
        field.pack(fill="both", expand=True, padx=10)
        def commit() -> None:
            try:
                imported: dict[str, Any] = {}
                for num, row in enumerate(field.get("1.0", "end-1c").splitlines(), 1):
                    if not row.strip():
                        continue
                    cells = row.split("\t")
                    if len(cells) != 3:
                        raise QuestError(f"{num}行: 3列のTSVが必要です。")
                    item = str(u32_from_text(cells[0]))
                    if item in imported or item in enemy["drop"]:
                        raise QuestError(f"{num}行: ItemID {item} が重複します。")
                    imported[item] = {"probability": percent_from_text(cells[1]), "count": count_from_text(cells[2])}
                if not imported:
                    raise QuestError("貼付データが空です。")
                self._change(lambda: enemy["drop"].update(imported))
                window.destroy()
            except QuestError as exc:
                messagebox.showerror("TSV入力", str(exc), parent=window)
        ttk.Button(window, text="一括追加", command=commit).pack(pady=8)

    def load_catalog(self, kind: str) -> None:
        label = {"enemies": "敵", "items": "Item", "quest_rewards": "固定報酬"}[kind]
        path = filedialog.askopenfilename(title=label + "の参照JSON", filetypes=[("JSON", "*.json")], parent=self.root)
        if not path:
            return
        try:
            data, _ = load_json_file(Path(path))
            entries = validate_catalog(data, kind)
            self.catalogs[kind] = entries
            if kind == "enemies":
                self._sprite_catalog_rows = None
            self.catalog_paths[kind] = Path(path).resolve()
            self.refresh_all()
            self._status_text.set(f"{label}参照: {path} / {len(entries)}件")
        except (QuestError, OSError) as exc:
            self._error("参照取込", exc)

    def reload_catalogs(self) -> None:
        if not self.catalog_paths:
            messagebox.showinfo("参照再読込", "参照JSONは未取込です。", parent=self.root)
            return
        errors = []
        loaded = 0
        for kind, path in self.catalog_paths.items():
            try:
                doc, _ = load_json_file(path)
                self.catalogs[kind] = validate_catalog(doc, kind)
                loaded += 1
            except (OSError, QuestError) as exc:
                self.catalogs[kind] = None
                errors.append(f"{kind}: {exc}")
        self._sprite_catalog_rows = None
        self.refresh_all()
        self._status_text.set(f"参照再読込: {loaded}件成功 / {len(errors)}件失敗")
        if errors:
            messagebox.showwarning("参照再読込", "\n".join(errors), parent=self.root)

    def _sync_sprite_selection(self) -> None:
        enemy = self._selected_enemy()
        enemy_id = enemy.get("id") if enemy else None
        catalog = self.catalogs["enemies"]
        entry = catalog.get(str(enemy_id)) if catalog is not None and enemy else None
        character_id = entry.get("character_id") if isinstance(entry, dict) else None
        key = (self.current_wave, self.selected_slot, enemy_id, character_id, self.sprite_dir)
        if key == self._sprite_selection_key:
            return
        self._sprite_selection_key = key
        self._sprite_request_serial += 1
        self._sprite_preview_photo = None
        self.sprite_image_label.configure(image="", text="タブを選択するとプレビューを表示します")
        self._sprite_details_var.set("")
        if enemy is None:
            self._sprite_id_var.set("")
            self._sprite_source_var.set("敵を選択してください")
        else:
            reference = find_sprite(self.sprite_dir, enemy_id, catalog)
            self._sprite_id_var.set(str(reference.sprite_id) if reference.sprite_id is not None else "")
            self._sprite_source_var.set(reference.id_source + " / " + reference.message)
        if self.enemy_tabs.select() == str(self.sprite_panel):
            self._schedule_sprite_preview()

    def _sprite_tab_changed(self, _event: tk.Event | None = None) -> None:
        if self.enemy_tabs.select() == str(self.sprite_panel):
            self._schedule_sprite_preview()

    def _schedule_sprite_preview(self) -> None:
        if self._sprite_preview_after is not None:
            self.root.after_cancel(self._sprite_preview_after)
        self._sprite_preview_after = self.root.after(80, lambda: self.refresh_sprite_preview())

    def _stop_sprite_thumbnail(self) -> None:
        if self._sprite_preview_after is not None:
            self.root.after_cancel(self._sprite_preview_after)
            self._sprite_preview_after = None
        self._sprite_request_serial += 1

    def show_sprite_tab(self) -> None:
        if self._selected_enemy() is None:
            messagebox.showinfo("スプライト", "先に敵を選択してください。", parent=self.root)
            return
        self.enemy_tabs.select(self.sprite_panel)
        self._schedule_sprite_preview()

    def _chosen_sprite_path(self) -> Path | None:
        if self._selected_enemy() is None:
            self._sprite_source_var.set("敵が未選択です")
            return None
        try:
            sprite_id = u32_from_text(self._sprite_id_var.get().strip())
        except QuestError as exc:
            self._sprite_source_var.set(f"スプライトID: {exc}")
            return None
        reference = find_sprite(self.sprite_dir, sprite_id)
        assert reference.path is not None
        if not reference.exists:
            self._sprite_source_var.set(f"ファイルなし: {reference.path}")
            return None
        return reference.path

    def refresh_sprite_preview(self, force: bool = False) -> None:
        """Show cached sprite or queue a single isolated renderer subprocess."""
        self._stop_sprite_thumbnail()
        serial = self._sprite_request_serial
        self._sprite_preview_photo = None
        self.sprite_image_label.configure(image="", text="")
        self._sprite_details_var.set("")
        path = self._chosen_sprite_path()
        if path is None:
            self.sprite_image_label.configure(text="表示可能なスプライトがありません")
            return
        enemy = self._selected_enemy()
        assert enemy is not None
        inferred = find_sprite(self.sprite_dir, enemy["id"], self.catalogs["enemies"])
        source = inferred.id_source if str(inferred.sprite_id) == self._sprite_id_var.get().strip() else "手動指定ID"
        self._sprite_source_var.set(f"{source} / 読込: {path.name}\n{path}")
        self.sprite_image_label.configure(text="スプライト準備中…（同一素材はキャッシュを再利用）")
        def display(outcome: ThumbnailOutcome) -> None:
            if serial != self._sprite_request_serial:
                return
            if outcome.error:
                self.sprite_image_label.configure(text="プレビューを表示できませんでした")
                self._sprite_details_var.set(outcome.error)
                return
            try:
                from PIL import Image, ImageTk
                assert outcome.png is not None
                with Image.open(io.BytesIO(outcome.png)) as image:
                    bitmap = image.convert("RGBA")
                self._sprite_preview_photo = ImageTk.PhotoImage(bitmap, master=self.root)
                self.sprite_image_label.configure(image=self._sprite_preview_photo, text="")
                self._sprite_details_var.set(outcome.details)
            except (ImportError, OSError, ValueError, TypeError, MemoryError) as exc:
                self.sprite_image_label.configure(text="プレビューを表示できませんでした")
                self._sprite_details_var.set(str(exc))
        try:
            self._sprite_cache.request(path, display, force=force)
        except OSError as exc:
            display(ThumbnailOutcome(None, error=str(exc)))

    def show_formation_preview(self) -> None:
        """9-cell read-only layout. Never invent slot assignment for auto mode."""
        wave_name = self.current_wave
        wave = self.document[wave_name]
        mode = wave_mode(wave)
        win = tk.Toplevel(self.root)
        win.title(f"{wave_name} / 9マス配置プレビュー")
        win.geometry("920x760")
        win.minsize(610, 570)
        self._board_preview_windows = [w for w in self._board_preview_windows if w.winfo_exists()]
        self._board_preview_windows.append(win)
        ttk.Label(win, text=f"{wave_name}  /  {mode}  /  奥 9・8・7 → 手前 3・2・1",
                  font=("", 13, "bold")).pack(anchor="w", padx=12, pady=8)
        ttk.Label(win, text=("敵画像は基本配置に1回だけ表示します。マスをクリックすると編集画面で対応する敵を選択します。"
                             if mode == "fixed" else "自動配置は具体的なマス番号が未確定です。候補を盤面に割り付けません。"),
                  wraplength=830).pack(anchor="w", padx=12, pady=5)
        container = ttk.Frame(win, padding=8)
        container.pack(fill="both", expand=True)
        board = ttk.Frame(container)
        board.pack(fill="both", expand=True)
        for i in range(3):
            board.grid_rowconfigure(i, weight=1)
            board.grid_columnconfigure(i, weight=1)
        occupants = occupied_slots(wave) if mode == "fixed" else {}
        tiles: dict[int, ttk.Label] = {}
        photos: dict[int, Any] = {}
        win._sprite_photos = photos
        win._preview_tiles = tiles
        for row_idx, row in enumerate(BOARD_ROWS):
            for col_idx, slot in enumerate(row):
                owner = occupants.get(slot)
                content = (f"配置{slot}\n未配置" if owner is None and mode == "fixed" else
                           f"配置{slot}\n（自動・未確定）" if mode != "fixed" else
                           f"配置{slot}\n追加占有 → {owner}" if int(owner) != slot else
                           f"配置{slot}\nEnemy #{wave_enemies(wave)[owner]['id']}\n画像準備中")
                frame = ttk.LabelFrame(board, text=f"Slot {slot}", padding=3)
                frame.grid(row=row_idx, column=col_idx, sticky="nsew", padx=4, pady=4)
                tile = ttk.Label(frame, text=content, anchor="center", justify="center", compound="top")
                tile.pack(fill="both", expand=True)
                tiles[slot] = tile
                if owner is not None and mode == "fixed":
                    def focus_enemy(_event: tk.Event, owner=owner) -> None:
                        if not self.root.winfo_exists():
                            return
                        if wave_name not in self.document:
                            return
                        self.current_wave = wave_name
                        self.selected_slot = owner
                        self.multi_mode = False
                        self.refresh_all()
                        self.root.lift()
                        self._focus_enemy_id()
                    for target in (frame, tile):
                        target.bind("<Button-1>", focus_enemy)
                        target.configure(cursor="hand2")
        # Fixed slots: load only primary enemy images, never one image per occupied cell.
        if mode == "fixed":
            for base, enemy in wave_enemies(wave).items():
                if not isinstance(enemy, dict) or not valid_quest_id(enemy.get("id")):
                    continue
                slot = int(base)
                ref = find_sprite(self.sprite_dir, enemy["id"], self.catalogs["enemies"])
                if not ref.exists or ref.path is None:
                    tiles[slot].configure(text=f"配置{slot}\nEnemy #{enemy['id']}\n画像なし")
                    continue
                def ready(outcome: ThumbnailOutcome, slot=slot, eid=enemy["id"]) -> None:
                    if not win.winfo_exists():
                        return
                    if outcome.png is None:
                        tiles[slot].configure(text=f"配置{slot}\nEnemy #{eid}\n{outcome.error[:60]}")
                        return
                    try:
                        from PIL import Image, ImageTk
                        with Image.open(io.BytesIO(outcome.png)) as data:
                            bitmap = data.convert("RGBA")
                        bitmap.thumbnail((185, 155))
                        photos[slot] = ImageTk.PhotoImage(bitmap, master=win)
                        tiles[slot].configure(image=photos[slot], text=f"#{eid}")
                    except (OSError, ImportError, ValueError) as exc:
                        tiles[slot].configure(text=f"配置{slot}\n{exc}")
                try:
                    self._sprite_cache.request(ref.path, ready)
                except OSError as exc:
                    tiles[slot].configure(text=f"配置{slot}\n{exc}")
        else:
            placement = wave["placement"]
            candidates = placement.get("candidates", [])
            ttk.Label(win, text=f"自動配置：{placement.get('min_count')}～{placement.get('max_count')}体 / 候補{len(candidates)}件（各回同確率・復元抽出）").pack(anchor="w", padx=12)
            listing = ttk.Frame(win)
            listing.pack(fill="x", padx=12, pady=6)
            win._candidate_photos = []
            for index, candidate in enumerate(candidates):
                if not isinstance(candidate, dict):
                    continue
                label = ttk.Label(listing, text=f"候補{index + 1}  Enemy #{candidate.get('id')}", compound="left")
                label.grid(row=index // 4, column=index % 4, padx=7, pady=3, sticky="w")
                eid = candidate.get("id")
                if not valid_quest_id(eid):
                    continue
                ref = find_sprite(self.sprite_dir, eid, self.catalogs["enemies"])
                if not ref.exists or ref.path is None:
                    continue
                def show_candidate(outcome: ThumbnailOutcome, label=label, eid=eid, index=index) -> None:
                    if not win.winfo_exists() or outcome.png is None:
                        return
                    try:
                        from PIL import Image, ImageTk
                        with Image.open(io.BytesIO(outcome.png)) as data:
                            bitmap = data.convert("RGBA")
                        bitmap.thumbnail((65, 55))
                        photo = ImageTk.PhotoImage(bitmap, master=win)
                        win._candidate_photos.append(photo)
                        label.configure(image=photo, text=f"#{eid}  [{index + 1}]")
                    except (OSError, ImportError, ValueError):
                        pass
                try:
                    self._sprite_cache.request(ref.path, show_candidate)
                except OSError:
                    pass
        ttk.Button(win, text="閉じる", command=win.destroy).pack(pady=8)

    def open_sprite_viewer(self) -> None:
        path = self._chosen_sprite_path()
        if path is None:
            messagebox.showinfo("スプライト", self._sprite_source_var.get(), parent=self.root)
            return
        self._viewer_processes = [p for p in self._viewer_processes if p.poll() is None]
        if len(self._viewer_processes) >= MAX_VIEWER_WINDOWS:
            messagebox.showinfo("スプライト", f"詳細ビューアーは同時に{MAX_VIEWER_WINDOWS}個まで起動できます。", parent=self.root)
            return
        try:
            script = Path(__file__).resolve().with_name("sprite_viewer.py")
            process = launch_detail_viewer(path, script)
            self._viewer_processes.append(process)
            self._status_text.set(f"詳細ビューアーを別プロセスで起動しました: {path.name}")
        except OSError as exc:
            self._error("詳細ビューアーの起動", exc)

    def show_rewards(self) -> None:
        rewards = self.catalogs["quest_rewards"]
        if rewards is None:
            self._show_text("固定報酬（別JSON）", "quest_rewardsマスターは未取込です。\nQuest JSONに固定報酬は保存しません。")
            return
        value = rewards.get(str(self.quest_id), "未定義（固定報酬なしとは断定しません）")
        self._show_text("固定報酬（読取専用）", "quest_rewards[" + str(self.quest_id) + "]\n\n" +
                        json.dumps(value, ensure_ascii=False, indent=2, default=str))

    def _all_findings(self) -> list[Finding]:
        return validate_quest(self.document) + validate_references(self.document, self.quest_id, self.catalogs)

    def show_validation(self) -> None:
        self.refresh_validation()
        if not self._validation_expanded:
            self.toggle_validation_size()
        self.focus_validation()

    def toggle_validation_size(self) -> None:
        self._validation_expanded = not self._validation_expanded
        self.validation_tree.configure(height=5 if self._validation_expanded else 2)
        self._update_footer_visibility()

    def _on_root_resize(self, event: tk.Event) -> None:
        if event.widget is self.root:
            self._update_footer_visibility()
            self._update_compact_actions()

    def _update_compact_actions(self) -> None:
        """Prioritize the Drop table at small heights.

        Advanced commands remain available from the persistent "その他" menu.
        We only change layout when *window size* changes, never with the
        selected wave or fixed/auto mode.
        """
        compact = self.root.winfo_height() < 820
        if getattr(self, "_compact_drop_actions", None) == compact:
            return
        self._compact_drop_actions = compact
        self._enemy_header.configure(height=143 if compact else 200)
        if compact:
            self._multi_info_label.grid_remove()
            self._enemy_actions.grid_remove()
        else:
            self._multi_info_label.grid()
            self._enemy_actions.grid()
        for index in range(3, len(self._drop_operation_buttons)):
            widget = self._drop_operation_buttons[index]
            if compact:
                widget.grid_remove()
            else:
                widget.grid()


    def _update_footer_visibility(self) -> None:
        # Validation counts remain visible in the header; start with the issue
        # list collapsed, reserving the majority of the window for editing.
        compact = not self._validation_expanded
        if compact != self._validation_compact:
            if compact:
                self._finding_tools.pack_forget()
                self.validation_tree.pack_forget()
                self._validation_scroll.pack_forget()
            else:
                self._finding_tools.pack(fill="x", padx=5, pady=(2, 3))
                self.validation_tree.pack(side="left", fill="x", expand=True)
                self._validation_scroll.pack(side="right", fill="y")
            self._validation_compact = compact
        self._validation_toggle.configure(
            text="一覧を閉じる" if self._validation_expanded else
                 "検証結果を表示" if compact else "一覧を展開")

    def focus_validation(self) -> None:
        self.validation_tree.focus_set()
        rows = self.validation_tree.get_children()
        if rows:
            self.validation_tree.selection_set(rows[0])
            self.validation_tree.see(rows[0])

    def refresh_validation(self) -> None:
        self._findings = self._all_findings()
        for item in self.validation_tree.get_children():
            self.validation_tree.delete(item)
        severity_filter = self._validation_filter.get()
        self._visible_findings = [finding for finding in self._findings if (
            severity_filter == "すべて" or
            (severity_filter == "書出し不可" and finding.severity == "error") or
            (severity_filter == "警告・参照エラー" and finding.severity in ("warning", "reference_error")) or
            (severity_filter == "未検証" and finding.severity == "unverified")
        )]
        titles = {"error": "書出し不可", "warning": "警告", "unverified": "未検証", "reference_error": "参照エラー"}
        for i, finding in enumerate(self._visible_findings):
            self.validation_tree.insert("", "end", iid=str(i),
                values=(titles.get(finding.severity, finding.severity), finding.path, finding.message),
                tags=(finding.severity,))
        hard = sum(f.severity == "error" for f in self._findings)
        warn = sum(f.severity in ("warning", "reference_error") for f in self._findings)
        unchecked = sum(f.severity == "unverified" for f in self._findings)
        self.root.title(f"{'● ' if self.dirty else ''}{APP_TITLE} — Quest {self.quest_id} ({self.current_wave})")
        self.undo_button.state(["!disabled"] if self.undo_stack else ["disabled"])
        self.redo_button.state(["!disabled"] if self.redo_stack else ["disabled"])
        self._validation_summary_var.set(
            f"要修正 {hard}件  ·  注意 {warn}件  ·  未照合 {unchecked}件" if hard or warn
            else f"構造OK  ·  未照合 {unchecked}件")
        prefix = ("正式JSONは未保存" if self.dirty else
                  "新規Quest（正式保存前）" if self.source_path is None else "変更なし")
        self._status_text.set(f"{prefix}   │   Quest {self.quest_id} / {self.current_wave}   │   "
                              f"Ctrl+S 保存 · Ctrl+PgUp/PgDn Wave移動 · F1 ヘルプ")

    def navigate_finding(self, event: tk.Event | None = None) -> None:
        selected = self.validation_tree.selection()
        if not selected:
            return
        f = self._visible_findings[int(selected[0])]
        if f.wave in self.document:
            self.current_wave = f.wave
        if f.slot and f.slot in self._current_placements():
            self.selected_slot = f.slot
        self.refresh_all()
        if f.item and self.drop_tree.exists(f.item):
            self.drop_tree.selection_set(f.item)
            self.drop_tree.see(f.item)
            self.drop_tree.focus_set()
        elif f.slot:
            self.enemy_entry.focus_set()
        else:
            self.wave_list.focus_set()

    def _show_text(self, title: str, content: str) -> None:
        win = tk.Toplevel(self.root)
        win.title(title)
        win.geometry("960x650")
        frame = ttk.Frame(win, padding=6)
        frame.pack(fill="both", expand=True)
        text = tk.Text(frame, font=("Courier New", 10), wrap="none", undo=False)
        ybar = ttk.Scrollbar(frame, orient="vertical", command=text.yview)
        xbar = ttk.Scrollbar(frame, orient="horizontal", command=text.xview)
        text.config(yscrollcommand=ybar.set, xscrollcommand=xbar.set)
        text.grid(row=0, column=0, sticky="nsew")
        ybar.grid(row=0, column=1, sticky="ns")
        xbar.grid(row=1, column=0, sticky="ew")
        frame.grid_rowconfigure(0, weight=1)
        frame.grid_columnconfigure(0, weight=1)
        text.insert("1.0", content)
        text.configure(state="disabled")
        btn = ttk.Frame(win)
        btn.pack(pady=4)
        def copy_all() -> None:
            self.root.clipboard_clear()
            self.root.clipboard_append(content)
        ttk.Button(btn, text="コピー", command=copy_all).pack(side="left", padx=5)
        ttk.Button(btn, text="閉じる", command=win.destroy).pack(side="left", padx=5)

    def show_preview(self) -> None:
        try:
            content = serialize_quest(self.document, validate=False).decode("utf-8")
            self._show_text("Quest JSONプレビュー（正式保存には検証が必要）", content)
        except (QuestError, ValueError, TypeError) as exc:
            self._error("プレビュー", exc)

    def show_diff(self) -> None:
        try:
            content = serialize_quest(self.document, validate=False)
            self._show_text("読込/最後の正式保存との差分", diff_text(self.source_bytes, content))
        except (QuestError, ValueError, TypeError) as exc:
            self._error("差分", exc)

    def save(self) -> None:
        try:
            desired = u32_from_text(self._id_var.get())
            if desired != self.quest_id:
                raise QuestError("Quest ID入力欄を変更した場合は「IDを変更」で確定してください。")
            if self.workspace is None:
                self.choose_workspace()
                if self.workspace is None:
                    return
            structural = [f for f in validate_quest(self.document) if f.severity == "error"]
            if structural:
                self.refresh_validation()
                self.focus_validation()
                raise QuestError(f"正式保存できません: {structural[0].message}（全{len(structural)}件）")
            target = quest_output_path(self.workspace, self.quest_id)
            expected = self.source_sha if self.source_path is not None and self.source_path.resolve() == target.resolve() else None
            try:
                path, digest, backup = self.store.save_quest(self.workspace, self.quest_id, self.document, expected)
            except ConflictError:
                disk_raw = target.read_bytes() if target.is_file() else None
                proposed = serialize_quest(self.document)
                difference = diff_text(disk_raw, proposed, "現在の保存先", "保存予定")
                choice = self._choice_with_diff("保存競合", "既存ファイルと保存予定内容が異なります。無断上書きは行いません。", difference,
                                                ("既存を再読込", "別IDで複製", "キャンセル"))
                if choice == 0 and target.is_file():
                    self.open_quest_path(target, self.quest_id)
                elif choice == 1:
                    self.duplicate_quest()
                return
            self.source_path = path
            self.source_bytes = path.read_bytes()
            self.source_sha = digest
            self.dirty = False
            self.store.discard_draft(self.workspace, self.quest_id)
            self.reload_quest_list()
            self.refresh_all()
            ref_errors = sum(f.severity == "reference_error" for f in validate_references(self.document, self.quest_id, self.catalogs))
            extra = f" / バックアップ: {backup}" if backup else ""
            msg = f"正式保存完了: {path}\nSHA-256: {digest}{extra}\n参照エラー: {ref_errors}件（Level A合格と参照整合は別判定）"
            self._status_text.set(f"正式保存完了: {path} / SHA-256 {digest[:14]}…")
            messagebox.showinfo("保存完了", msg, parent=self.root)
        except (QuestError, OSError) as exc:
            self._error("正式保存", exc)

    def restore_backup(self) -> None:
        if self.workspace is None:
            messagebox.showinfo("バックアップ", "ワークスペースを指定してください。", parent=self.root)
            return
        try:
            target = quest_output_path(self.workspace, self.quest_id)
            files = self.store.backup_files(target)
            if not files:
                messagebox.showinfo("バックアップ", "このQuestのバックアップはありません。", parent=self.root)
                return
            win = tk.Toplevel(self.root)
            win.title("バックアップから編集状態を復元")
            win.geometry("760x350")
            ttk.Label(win, text="復元先は編集中の下書きです。正式JSONへの反映は再度「正式保存」で確定します。", wraplength=700).pack(anchor="w", padx=10, pady=8)
            lst = tk.Listbox(win)
            lst.pack(fill="both", expand=True, padx=10)
            for item in files:
                lst.insert("end", item.name)
            def restore() -> None:
                choice = lst.curselection()
                if not choice:
                    return
                try:
                    doc, _ = load_json_file(files[choice[0]])
                    errors = [f for f in validate_quest(doc) if f.severity == "error"]
                    if errors:
                        raise QuestError(errors[0].message)
                    self._change(lambda: self.document.clear() or self.document.update(copy.deepcopy(doc)))
                    self.current_wave = sorted_waves(self.document)[0]
                    self.selected_slot = None
                    self.refresh_all()
                    win.destroy()
                except QuestError as exc:
                    self._error("バックアップ", exc)
            ttk.Button(win, text="選択したバックアップを編集状態へ復元", command=restore).pack(pady=8)
        except (QuestError, OSError) as exc:
            self._error("バックアップ", exc)

    def save_report(self) -> None:
        path = filedialog.asksaveasfilename(title="検証レポートを書出し", defaultextension=".txt",
                                            filetypes=[("Text", "*.txt")], initialfile=f"{self.quest_id}-validation.txt", parent=self.root)
        if not path:
            return
        try:
            findings = self._all_findings()
            content = [f"Quest ID: {self.quest_id}", f"Level A: {'invalid' if any(f.severity=='error' for f in findings) else 'valid'}",
                       "Level B: " + ("error" if any(f.severity == 'reference_error' for f in findings) else
                                       "unverified" if any(f.severity == 'unverified' for f in findings) else "verified"),
                       "Level C: unverified（配布Manifest/Client Readyは本ツールでは検証しません）", ""]
            content.extend(f"[{f.severity}] {f.code} {f.path} {f.message}" for f in findings)
            Path(path).write_text("\n".join(content) + "\n", encoding="utf-8", newline="\n")
            messagebox.showinfo("レポート", f"書出しました: {path}", parent=self.root)
        except OSError as exc:
            self._error("レポート", exc)

    def refresh_all(self) -> None:
        if self._inline_drop_editor is not None:
            self._cancel_drop_inline_edit()
        if self._wave_drag_active:
            self._clear_wave_drag()
        self._refreshing = True
        try:
            waves = sorted_waves(self.document)
            if self.current_wave not in waves:
                self.current_wave = waves[0] if waves else "wave1"
            current = self._current_placements()
            mode = self._current_mode()
            self._mode_var.set(MODE_LABELS[mode])
            # Both mode pages stay gridded: only stacking changes, not dimensions.
            (self.auto_panel if mode == "auto" else self._fixed_panel).tkraise()
            self.add_enemy_button.configure(text="候補を追加" if mode == "auto" else "敵を配置")
            self.remove_enemy_button.configure(text="候補を削除" if mode == "auto" else "選択敵を削除")
            self.multi_button.configure(state="disabled" if mode == "auto" or self._selected_enemy() is None else "normal")
            for control in self._fixed_only_buttons:
                control.configure(state="disabled" if mode == "auto" else "normal")
            if mode == "auto":
                placement = self._current_auto()
                self._auto_min_var.set(str(placement.get("min_count", 1)))
                self._auto_max_var.set(str(placement.get("max_count", 1)))
                self.auto_candidate_list.delete(0, "end")
                for i, candidate in enumerate(placement.get("candidates", [])):
                    self.auto_candidate_list.insert("end", f"候補{i + 1}: Enemy #{candidate.get('id')} / Drop {len(candidate.get('drop', {}))}件")
                if self.selected_slot is not None and self.selected_slot in current:
                    self.auto_candidate_list.selection_set(int(self.selected_slot))
            if self.selected_slot not in current:
                self.selected_slot = None
                self.multi_mode = False
            self._board_title.set(f"{self.current_wave} / {len(waves)} Wave / {'固定' if mode == 'fixed' else '自動'}配置")
            self.wave_list.delete(0, "end")
            for wave in waves:
                definition = self.document[wave]
                n = len(wave_enemies(definition))
                wmode = wave_mode(definition)
                description = (f"敵{n}体 / 占有{len(occupied_slots(definition))}マス" if wmode == "fixed"
                               else f"候補{n}種 / 出現{definition['placement'].get('min_count')}～{definition['placement'].get('max_count')}体")
                self.wave_list.insert("end", f"{wave} [{MODE_LABELS[wmode]}] {description}")
            if self.current_wave in waves:
                index = waves.index(self.current_wave)
                self._wave_position_label.set(f"{index + 1} / {len(waves)}")
                self.previous_wave_button.state(["disabled"] if index == 0 else ["!disabled"])
                self.next_wave_button.state(["disabled"] if index == len(waves) - 1 else ["!disabled"])
                self.wave_list.selection_set(index)
                self.wave_list.see(index)
            occupied = occupied_slots(self.document[self.current_wave])
            for slot, btn in self.board_buttons.items():
                owner = occupied.get(slot)
                if owner is None:
                    label = f"{slot}\n" + ("配置未確定" if mode == "auto" else "空き")
                    background = "#f3f4f6"
                else:
                    enemy = current[owner]
                    primary = int(owner) == slot
                    role = "基本" if primary else "追加"
                    label = f"{slot}\nEnemy #{enemy['id']}\n{role}配置 {owner}"
                    background = "#b8d4f5" if owner == self.selected_slot else "#e6eef7"
                if self.multi_mode and self.selected_slot and owner == self.selected_slot:
                    background = "#c7ebd7"
                if owner == self.selected_slot and int(self.selected_slot or 0) == slot:
                    background = "#78b6ef"
                btn.configure(text=label, bg=background, activebackground=background)
            self._counts_label.set(f"敵 {len(current)}体 / 占有 {len(occupied)}マス" if mode == "fixed"
                                   else f"自動候補 {len(current)}件 / 最大出現 {self._current_auto().get('max_count')}体 / マス番号は未確定")
            stats = drop_statistics(self.document)
            any_auto = any(wave_mode(self.document[w]) == "auto" for w in waves)
            count_label = "獲得個数（安全側の計算）" if any_auto else "獲得個数（全候補合計）"
            self._bounds_label.set(
                f"最大ドロップ枠数（安全側の計算）：このWave {stats.wave_max.get(self.current_wave, 0)}枠 / "
                f"Quest全体 {stats.quest_upper}/4枠\n"
                f"最終Wave前 {stats.route_upper}枠（最終Waveで確定ドロップがある場合は3枠まで） / "
                f"最終Waveの確定候補 {stats.last_wave_guaranteed}件 / {count_label} {stats.count_total}個")
            self._bounds_summary_label.set(
                f"最大枠数: Wave {stats.wave_max.get(self.current_wave, 0)}枠 / 全体 {stats.quest_upper}/4枠")
            self.multi_button.configure(text="追加占有 " + ("ON" if self.multi_mode else "OFF"))
            enemy = self._selected_enemy()
            self._hint_label.set(
                "敵を選択中：右側でID・Dropを編集 ／ 空きマスは新規配置 ／ 右クリックでその他の操作"
                if mode == "fixed" and enemy else
                "空きマスをクリックして敵を配置 ／ 配置済みのマスをクリックして選択"
                if mode == "fixed" else
                "候補を選んで右側でID・Dropを編集 ／ ダブルクリックでEnemy ID欄へ")
            self.apply_id_button.configure(state="normal" if enemy else "disabled")
            self.id_catalog_button.configure(state="normal" if enemy else "disabled")
            self.remove_enemy_button.configure(state="normal" if enemy else "disabled")
            self.duplicate_enemy_button.configure(state="normal" if enemy else "disabled")
            for control in self._enemy_action_buttons:
                is_fixed = control in self._fixed_only_buttons
                control.configure(state="normal" if enemy and (mode == "fixed" or not is_fixed) else "disabled")
            self.enemy_entry.configure(state="normal" if enemy else "disabled")
            if enemy:
                self._selection_label.set(f"{self.current_wave} / " + (f"基本配置 {self.selected_slot}" if mode == "fixed" else f"候補 {int(self.selected_slot) + 1}"))
                self._enemy_var.set(str(enemy["id"]))
                self._multi_label.set("追加占有: " + str(sorted(enemy["multi"])) if mode == "fixed" else "自動配置候補: multiは未対応")
                catalog = self.catalogs["enemies"]
                if catalog is None:
                    self._reference_label.set("Enemy参照: 未検証（敵マスター未取込）")
                elif str(enemy["id"]) not in catalog:
                    self._reference_label.set("Enemy参照: エラー（IDなし）")
                else:
                    entry = catalog[str(enemy["id"])]
                    extras = [f"{k}={entry[k]}" for k in ("character_id", "attribute", "hp", "attack", "defense", "speed") if k in entry]
                    self._reference_label.set("Enemy参照: 解決済み / " + ", ".join(extras))
            else:
                self._selection_label.set("敵を選択してください")
                self._enemy_var.set("")
                self._multi_label.set("追加占有: []")
                self._reference_label.set("Enemy参照: 未選択")
            self._sync_sprite_selection()
            owner_key = (self.current_wave, self.selected_slot)
            kept_drops = self._selected_drop_keys() if self._drop_selection_owner == owner_key else []
            for item in self.drop_tree.get_children():
                self.drop_tree.delete(item)
            self._drop_selection_owner = owner_key
            if enemy:
                items = self.catalogs["items"]
                for item_id in sorted(enemy["drop"], key=int):
                    entry = enemy["drop"][item_id]
                    title = (str(items[item_id].get("display_name", "")) if items is not None and item_id in items else "")
                    self.drop_tree.insert("", "end", iid=item_id, values=(item_id, title,
                                         format_percent(entry["probability"]), entry["count"]))
                for kept_item in kept_drops:
                    if self.drop_tree.exists(kept_item):
                        self.drop_tree.selection_add(kept_item)
            self._refresh_drop_controls()
            rewards = self.catalogs["quest_rewards"]
            if rewards is None:
                self._reward_label.set("固定報酬: 参照未検証（別JSON。Quest本体には含めません）")
            elif str(self.quest_id) not in rewards:
                self._reward_label.set("固定報酬: このQuestIDは未定義（別JSON）")
            else:
                entry = rewards[str(self.quest_id)]
                self._reward_label.set(f"固定報酬: {len(entry) if isinstance(entry,list) else '不正型'}件（別JSON・読取専用）")
            self.refresh_validation()
        finally:
            self._refreshing = False

    def _on_close(self) -> None:
        self._clear_wave_drag()
        if self._quest_search_after is not None:
            self.root.after_cancel(self._quest_search_after)
            self._quest_search_after = None
        if self.dirty and not self.autosave():
            if not messagebox.askyesno("下書き保存の確認", "下書きの更新に失敗しました。保存せず終了しますか？", parent=self.root):
                return
        self._stop_sprite_thumbnail()
        self._sprite_cache.close()
        # The dedicated viewer windows are independent and remain open.
        self.root.destroy()


def main() -> None:
    root = tk.Tk()
    QuestEditorApp(root)
    root.mainloop()


if __name__ == "__main__":
    main()
