"""Offline desktop timeline editor. Tkinter + optional Pillow reference thumbnails."""
from __future__ import annotations
from copy import deepcopy
import json
import math
import os
from pathlib import Path
import shutil
import sys
import time
import tkinter as tk
from tkinter import filedialog, messagebox, simpledialog, ttk

from .assets import load_asset, extract_diagnostic_sprite, read_plist, classify_plist
from .animation.preview import AnimationPreview, choose_poses, orientation_warning
from .presets import (activate_preview, add_preset, commit_preview, effective_preset,
                      ensure_library, export_library, project_for_storage,
                      validate_character_id, validate_library, migrate_legacy_project)
from .core import (ACTIONS, CUSTOM_ACTION, EVIDENCE_STATUSES, EVENT_TYPES, Issue, MAX_TICKS,
                   apply_left_back_enemy_origins, stage_world_position,
                   MOTIONS, TICKS_PER_SECOND, assert_distinct_output, atomic_json_save,
                   find_item, make_export, motion_info, new_actor, new_marker, new_project,
                   new_sequence, prepare_relative_timing, insert_stage, remove_stage,
                   reorder_stage, set_stage_wait, set_stage_movement, actor_world_at_tick, relative_when_for_tick,
                   resolve_timeline, safe_json_load, validate_project)

try:
    from PIL import Image, ImageTk
except ImportError:
    Image = ImageTk = None

COLORS = {
    'bg': '#111a29', 'panel': '#182538', 'alt': '#20314a', 'surface': '#253750',
    'text': '#e7eef9', 'muted': '#9db0c9', 'line': '#3e5473', 'blue': '#70b4f7',
    'teal': '#68d2c4', 'amber': '#f0c37a', 'red': '#ee8b92', 'white': '#ffffff',
}
EVENT_LABELS = {
    'hit_visual': '命中ガイド', 'damage_number': 'ダメージ表示',
    'reaction_motion': '被弾モーション', 'movement_start': '移動開始',
    'movement_end': '移動終了', 'cutin_show': 'カットイン表示',
    'cutin_hide': 'カットイン終了', 'particle_show': 'パーティクル表示',
    'particle_hide': 'パーティクル終了', 'voice_request': 'Voice要求',
    'se_request': 'SE要求', 'camera_shake': '画面揺れ', 'annotation': '注釈',
}
EVIDENCE_LABELS = {'unverified': '未確認', 'provisional': '仮置き',
                   'observed': '観測済み', 'adopted': '採用済み'}
POSE_SOURCE_LABELS = {'sequence': '攻撃', 'sequence_end': '終了姿勢',
                      'reaction_marker': '被弾指定', 'inspection': '単独確認',
                      'idle_still': '待機静止', 'first_still': '静止'}
MAX_UNDO = 80
AUTOSAVE_DELAY_MS = 1800
PLAY_REFRESH_MS = 24
DAMAGE_PREVIEW_FRAMES = 18
VOICE_PREVIEW_FRAMES = 10
DEFAULT_PREVIEW_DAMAGE = '100'


class ScrollableContent(ttk.Frame):
    """Scroll controls without allowing long forms to hide the event list."""

    def __init__(self, master):
        super().__init__(master)
        self.canvas = tk.Canvas(self, bg=COLORS['panel'], highlightthickness=0,
                                borderwidth=0)
        self.scrollbar = ttk.Scrollbar(self, orient='vertical', command=self.canvas.yview)
        self.canvas.configure(yscrollcommand=self.scrollbar.set)
        self.scrollbar.pack(side='right', fill='y')
        self.canvas.pack(side='left', fill='both', expand=True)
        self.inner = ttk.Frame(self.canvas, padding=(6, 5))
        self.window_id = self.canvas.create_window((0, 0), anchor='nw', window=self.inner)
        self.inner.bind('<Configure>', self._resize_content)
        self.canvas.bind('<Configure>', self._resize_canvas)
        self.canvas.bind('<MouseWheel>', self._wheel)
        self.canvas.bind('<Button-4>', lambda event: self._scroll(-3))
        self.canvas.bind('<Button-5>', lambda event: self._scroll(3))

    def _resize_content(self, _event=None):
        self.canvas.configure(scrollregion=self.canvas.bbox('all'))

    def _resize_canvas(self, event):
        self.canvas.itemconfigure(self.window_id, width=event.width)

    def _scroll(self, units):
        self.canvas.yview_scroll(units, 'units')
        return 'break'

    def _wheel(self, event):
        return self._scroll(-3 if event.delta > 0 else 3)


class BattleMotionApp(tk.Tk):
    def __init__(self):
        super().__init__()
        self.title('戦闘モーション・演出タイミング調整ツール | v0.7.0')
        screen_width = self.winfo_screenwidth()
        screen_height = self.winfo_screenheight()
        self.minsize(960, 640)
        self.geometry(f'{max(960, min(1440, screen_width - 80))}x'
                      f'{max(640, min(900, screen_height - 85))}')
        self.configure(bg=COLORS['bg'])
        self.protocol('WM_DELETE_WINDOW', self.on_exit)
        self.project = new_project()
        activate_preview(self.project, 'normal_attack')
        self.project_path: Path | None = None
        self.history: list[dict] = []
        self.future: list[dict] = []
        self.dirty = False
        self.actor_id = None
        self.marker_ids = set()
        self.current_tick = 0
        self.inspection_motion = None
        self.inspection_override = False
        self.show_animation = tk.BooleanVar(value=True)
        self.hair_layer = tk.StringVar(value='original')
        self.render_status_var = tk.StringVar(value='骨格描画: 素材の読み込み前')
        self.animation_preview = AnimationPreview()
        self.render_backend = tk.StringVar(value='gpu')
        self._timing_syncing = False
        self._sequence_syncing = False
        self._selected_stage_id = None
        self._playhead_target = None
        self._focused_editor = False
        self._focused_stage = False
        self.timing_stage_keys = []
        self.stage_photos = []
        self.playing = False
        self.play_clock = 0.0
        self.speed = tk.StringVar(value='1')
        self.speed.trace_add('write', lambda *_: self._rebase_clock())
        self.seek_tick_var = tk.StringVar(value='0')
        self.loop = tk.BooleanVar(value=False)
        self.loop_start_var = tk.StringVar(value='0')
        self.loop_end_var = tk.StringVar(value='120')
        self.reference_mode = tk.StringVar(value='座標照合')
        self.reference_opacity = tk.DoubleVar(value=0.4)
        self.stage_zoom = 1.0
        self.stage_pan = [0.0, 0.0]
        self.drag_state = None
        self.is_applying = False
        self.autosave_job = None
        self.thumbnails = {}
        self.reference_photo = None
        self.reference_cache_key = None
        self.pick_movement_target = False
        self.move_dialog_vars = None
        self.stage_cursor_var = tk.StringVar(value='画面座標：—')
        self.config_dir = Path.home() / '.battle_motion_timing_tool'
        self.config_dir.mkdir(parents=True, exist_ok=True)
        self.recovery_path = self.config_dir / 'session.autosave.json'
        self.preferences_path = self.config_dir / 'ui_preferences.json'
        self._ui_preferences = self._read_ui_preferences()
        self._setup_style()
        self._build_ui()
        self._bind_shortcuts()
        self.refresh_all()
        self._restore_window_size()
        self.update_idletasks()
        self._set_initial_panes()
        self.after(120, self._try_recovery)
        self.clock_job = self.after(PLAY_REFRESH_MS, self._clock)
        self.poll_job = self.after(100, self._poll_animation)

    def _set_initial_panes(self):
        # Restore proportions, not pixel positions: safe after DPI or resolution changes.
        height = self.main_split.winfo_height()
        if height > 250:
            ratio = self._ui_preferences.get('main_split_ratio', 0.48)
            if type(ratio) not in (int, float) or not .2 <= ratio <= .8:
                ratio = .48
            self.main_split.sashpos(0, int(height * ratio))
        upper_width = self.upper_split.winfo_width()
        shares = self._ui_preferences.get('upper_split_ratios', [.21, .72])
        if (upper_width > 400 and isinstance(shares, list) and len(shares) == 2 and
                all(type(v) in (int,float) for v in shares) and
                .12 <= shares[0] <= .45 and .5 <= shares[1] <= .86 and
                shares[1] - shares[0] >= .3):
            self.upper_split.sashpos(0, int(upper_width * shares[0]))
            self.upper_split.sashpos(1, int(upper_width * shares[1]))

    def _read_ui_preferences(self):
        try:
            if self.preferences_path.is_file():
                saved = safe_json_load(self.preferences_path, limit=24 * 1024)
                return saved if isinstance(saved, dict) else {}
        except (OSError, ValueError, TypeError, json.JSONDecodeError):
            pass
        return {}

    def _restore_window_size(self):
        sizes = self._ui_preferences.get('window_size')
        if not isinstance(sizes, list) or len(sizes) != 2:
            return
        if any(type(v) is not int for v in sizes):
            return
        w = max(960, min(sizes[0], self.winfo_screenwidth()-40, 2200))
        h = max(640, min(sizes[1], self.winfo_screenheight()-60, 1400))
        self.geometry(f'{w}x{h}')

    def _save_ui_preferences(self):
        def ratio(pane, index, total):
            return round(pane.sashpos(index) / total, 4) if total > 50 else None
        main = ratio(self.main_split, 0, self.main_split.winfo_height())
        upper_width = self.upper_split.winfo_width()
        upper = [ratio(self.upper_split, index, upper_width) for index in (0, 1)]
        current = {
            'window_size': [self.winfo_width(), self.winfo_height()],
            'main_split_ratio': main if main is not None else .48,
            'upper_split_ratios': upper if all(x is not None for x in upper) else [.21,.72],
        }
        try:
            atomic_json_save(current, self.preferences_path)
        except (OSError, ValueError) as exc:
            self.status_var.set(f'画面配置設定を保存できませんでした: {exc}')

    def _setup_style(self):
        """Use readable foreground/background pairs in ALL widget states.

        Clam's readonly combobox and unselected tree/list items have distinct
        color paths; set both explicitly rather than relying on OS defaults.
        """
        style = ttk.Style(self)
        style.theme_use('clam')
        text = COLORS['text']
        field = '#25374e'
        selected = '#28729f'
        disabled_bg = '#1d2b3a'
        disabled_fg = '#afc0d5'
        style.configure('.', font=('Yu Gothic UI', 10), foreground=text,
                        background=COLORS['panel'])
        style.configure('TFrame', background=COLORS['panel'])
        style.configure('TLabel', background=COLORS['panel'], foreground=text)
        style.configure('TButton', background=COLORS['surface'], foreground=text,
                        bordercolor=COLORS['line'], padding=(10, 6))
        style.map('TButton', background=[('disabled', disabled_bg),
                                         ('pressed', selected), ('active', COLORS['line'])],
                  foreground=[('disabled', disabled_fg), ('active', '#ffffff'),
                              ('!disabled', text)])
        style.configure('Accent.TButton', background='#25679d', foreground='#ffffff', padding=(14, 8))
        style.configure('Compact.TButton', background=COLORS['surface'], foreground=text,
                        padding=(5, 4), bordercolor=COLORS['line'])
        style.map('Accent.TButton', background=[('active', '#317cb5')],
                  foreground=[('disabled', disabled_fg), ('!disabled', '#ffffff')])
        for widget in ('TCombobox', 'TEntry', 'TSpinbox'):
            style.configure(widget, fieldbackground=field, background=field,
                            foreground=text, arrowcolor=text, insertcolor=text,
                            selectbackground=selected, selectforeground='#ffffff',
                            bordercolor=COLORS['line'])
            style.map(widget,
                      foreground=[('disabled', disabled_fg), ('readonly', text), ('!disabled', text)],
                      fieldbackground=[('disabled', disabled_bg), ('readonly', field),
                                       ('!disabled', field)],
                      background=[('disabled', disabled_bg), ('readonly', field), ('!disabled', field)],
                      selectforeground=[('readonly', '#ffffff')],
                      selectbackground=[('readonly', selected)])
        style.configure('TCheckbutton', background=COLORS['panel'], foreground=text)
        style.map('TCheckbutton', foreground=[('disabled', disabled_fg), ('!disabled', text)])
        style.configure('TNotebook', background=COLORS['panel'])
        style.configure('TNotebook.Tab', padding=(11, 6), background=COLORS['surface'],
                        foreground=text)
        style.map('TNotebook.Tab', background=[('selected', COLORS['panel']),
                                               ('active', COLORS['line'])],
                  foreground=[('selected', '#ffffff'), ('!selected', text)])
        style.configure('Treeview', background=field, foreground=text,
                        fieldbackground=field, rowheight=26,
                        bordercolor=COLORS['line'])
        style.map('Treeview', background=[('selected', selected), ('!selected', field)],
                  foreground=[('selected', '#ffffff'), ('!selected', text)])
        style.configure('Treeview.Heading', background=COLORS['surface'], foreground=text)
        style.configure('SelectedStage.Treeview', background=field, foreground=text, fieldbackground=field, rowheight=28)
        style.map('Treeview.Heading', background=[('active', COLORS['line'])],
                  foreground=[('active', '#ffffff')])
        style.configure('TPanedwindow', background=COLORS['bg'])
        self.option_add('*TCombobox*Listbox.background', field)
        self.option_add('*TCombobox*Listbox.foreground', text)
        self.option_add('*TCombobox*Listbox.selectBackground', selected)
        self.option_add('*TCombobox*Listbox.selectForeground', '#ffffff')

    def _build_ui(self):
        menubar = tk.Menu(self)
        menus = [
            ('ファイル', [('新しい調整', self.new_document), ('ExportJsonを追加', self.add_exportjson),
                        ('プロジェクトを開く', self.open_document), ('素材Rootを指定して読み込む', self.add_exportjson_with_root), ('保存', self.save_document),
                        ('名前を付けて保存', self.save_as), ('素材を再指定', self.relink_asset),
                        ('検証して書き出す', self.export_document), ('終了', self.on_exit)]),
            ('編集', [('元に戻す', self.undo), ('やり直し', self.redo), ('Markerを追加', self.add_annotation),
                      ('Markerを複製', self.duplicate_marker), ('Markerを削除', self.remove_marker),
                      ('Character IDを変更', self.rename_character_override),
                      ('共通Presetを複製', self.clone_base_preset)]),
            ('表示', [('全体表示', self.fit_stage), ('アトラス画像を診断', self.diagnose_atlas), ('問題を確認', self.show_issues)]),
            ('ヘルプ', [('操作方法・ショートカット', self.show_help), ('未対応・留意事項', self.show_limitations)]),
        ]
        for title, actions in menus:
            menu = tk.Menu(menubar, tearoff=False)
            for label, command in actions:
                menu.add_command(label=label, command=command)
            menubar.add_cascade(label=title, menu=menu)
        self.config(menu=menubar)

        top = ttk.Frame(self, padding=(10, 7))
        top.pack(fill='x')
        ttk.Label(top, text='MOTION / TIMING', font=('Segoe UI', 13, 'bold'),
                  foreground=COLORS['teal']).pack(side='left', padx=(0, 12))
        ttk.Button(top, text='素材を開く', command=self.add_exportjson).pack(side='left', padx=2)
        ttk.Button(top, text='合成デモ', command=self.open_demo).pack(side='left', padx=2)
        self.template_var = tk.StringVar(value='通常攻撃')
        self.template_options = {'通常攻撃': 'normal_attack', '特殊攻撃': 'special_attack',
                                 '自由編集': CUSTOM_ACTION}
        self.preset_combo = ttk.Combobox(top, textvariable=self.template_var, values=tuple(self.template_options),
                     state='readonly', width=16)
        self.preset_combo.pack(side='left', padx=(10, 2))
        ttk.Button(top, text='Presetを選択', command=self.add_selected_template).pack(side='left', padx=2)
        ttk.Button(top, text='保存', command=self.save_document).pack(side='right', padx=2)
        ttk.Button(top, text='検証して書き出す', style='Accent.TButton', command=self.export_document).pack(side='right', padx=2)
        # Preset ownership is NOT tied to the selected sample Actor.
        preset_bar = ttk.Frame(self, padding=(10, 3))
        preset_bar.pack(fill='x')
        ttk.Label(preset_bar, text='編集対象').pack(side='left', padx=(0, 5))
        self.edit_scope_var = tk.StringVar(value='共通Preset')
        self.scope_combo = ttk.Combobox(preset_bar, state='readonly', width=12,
                      values=('共通Preset', '個別Override'), textvariable=self.edit_scope_var)
        self.scope_combo.pack(side='left', padx=(0, 7))
        ttk.Label(preset_bar, text='Character ID').pack(side='left')
        self.character_key_var = tk.StringVar()
        self.character_combo = ttk.Combobox(preset_bar, textvariable=self.character_key_var, width=19)
        self.character_combo.pack(side='left', padx=5)
        ttk.Button(preset_bar, text='切替', style='Accent.TButton',
                   command=self.switch_preset_scope).pack(side='left', padx=3)
        ttk.Button(preset_bar, text='差分を解除',
                   command=self.remove_character_override).pack(side='left', padx=3)
        self.preset_status_var = tk.StringVar(value='共通Preset編集中')
        # Active preset is visible in the selector; status bar holds full details.
        self.title_var = tk.StringVar(value='新しい調整 / 未保存')
        ttk.Label(top, textvariable=self.title_var, foreground=COLORS['muted']).pack(side='right', padx=9)

        self.main_split = ttk.Panedwindow(self, orient='vertical')
        self.main_split.pack(fill='both', expand=True, padx=9, pady=(0, 7))
        upper = ttk.Panedwindow(self.main_split, orient='horizontal')
        self.upper_split = upper
        self.main_split.add(upper, weight=5)
        lower = ttk.Frame(self.main_split)
        self.main_split.add(lower, weight=7)

        left = ttk.Frame(upper, padding=10)
        upper.add(left, weight=2)
        ttk.Label(left, text='プレビューActor / ASSETS', font=('Segoe UI', 11, 'bold')).pack(anchor='w', pady=(0, 8))
        self.actor_list = tk.Listbox(left, font=('Yu Gothic UI', 10), selectbackground='#246f98',
                                     bg=COLORS['alt'], fg=COLORS['text'], selectforeground='#ffffff',
                                     relief='flat', exportselection=False, height=7,
                                     highlightthickness=1, highlightbackground=COLORS['line'])
        self.actor_list.pack(fill='both', expand=True)
        self.actor_list.bind('<<ListboxSelect>>', self._on_actor_selected)
        buttons = ttk.Frame(left)
        buttons.pack(fill='x', pady=(6, 8))
        ttk.Button(buttons, text='Actor追加', command=self.add_actor).pack(side='left', padx=(0, 5))
        ttk.Button(buttons, text='削除', command=self.delete_actor).pack(side='left')
        ttk.Button(left, text='選択Actorでモーションを再生', command=self.set_preview_actor).pack(fill='x', pady=(0,5))
        ttk.Label(left, text='選択ActorのMotion', font=('Segoe UI', 10, 'bold')).pack(anchor='w')
        self.motion_list = tk.Listbox(left, font=('Consolas', 9), height=6, bg=COLORS['alt'],
                                      fg=COLORS['text'], selectbackground='#246f98', selectforeground='#ffffff',
                                      exportselection=False, relief='flat')
        self.motion_list.pack(fill='both', expand=True, pady=(4, 10))
        self.motion_list.bind('<<ListboxSelect>>', self._on_motion_selected)
        ttk.Button(left, text='攻撃Sequenceの再生に戻る', command=self.return_to_sequence).pack(fill='x', pady=(0, 8))
        ttk.Label(left, text='読み込み素材', font=('Segoe UI', 10, 'bold')).pack(anchor='w')
        self.asset_list = tk.Listbox(left, font=('Consolas', 9), height=3, bg=COLORS['alt'],
                                     fg=COLORS['text'], relief='flat', selectbackground='#246f98',
                                     selectforeground='#ffffff', exportselection=False)
        self.asset_list.pack(fill='both', expand=True, pady=6)
        ttk.Button(left, text='アトラスの画像を確認', command=self.diagnose_atlas).pack(fill='x', pady=(2, 8))
        ttk.Label(left, text='素材はローカル参照のみ。元ファイルへ書き込みません。',
                  foreground=COLORS['muted'], wraplength=225).pack(anchor='w')

        center = ttk.Frame(upper, padding=(5, 10))
        upper.add(center, weight=7)
        center_head = ttk.Frame(center)
        center_head.pack(fill='x', pady=(0, 7))
        ttk.Label(center_head, text='ステージプレビュー', font=('Segoe UI', 11, 'bold')).pack(side='left')
        ttk.Button(center_head, text='Stageを拡大', command=self.toggle_stage_focus,
                   style='Compact.TButton').pack(side='left', padx=(8,1))
        ttk.Label(center_head, textvariable=self.render_status_var,
                  foreground=COLORS['teal']).pack(side='right')
        coordinate_bar = ttk.Frame(center)
        coordinate_bar.pack(fill='x', pady=(0, 4))
        ttk.Label(coordinate_bar, text='画面解像度').pack(side='left')
        self.screen_width_var = tk.StringVar(value='800')
        self.screen_height_var = tk.StringVar(value='500')
        ttk.Entry(coordinate_bar, textvariable=self.screen_width_var, width=5).pack(side='left', padx=(4,1))
        ttk.Label(coordinate_bar, text='×').pack(side='left')
        ttk.Entry(coordinate_bar, textvariable=self.screen_height_var, width=5).pack(side='left', padx=1)
        ttk.Button(coordinate_bar, text='適用', command=self.apply_viewport_size,
                   style='Compact.TButton').pack(side='left', padx=3)
        ttk.Button(coordinate_bar, text='画像サイズを使用', command=self.use_reference_dimensions,
                   style='Compact.TButton').pack(side='left', padx=3)
        self.show_coordinates = tk.BooleanVar(value=True)
        ttk.Checkbutton(coordinate_bar, text='座標線', variable=self.show_coordinates,
                        command=self.draw_stage).pack(side='right')
        self.stage_canvas = tk.Canvas(center, background='#101b2b', highlightthickness=1,
                                      highlightbackground=COLORS['line'])
        self.stage_canvas.pack(fill='both', expand=True)
        self.stage_canvas.bind('<Configure>', lambda _: self.draw_stage())
        self.stage_canvas.bind('<Motion>', self._stage_mouse_coordinate)
        self.stage_canvas.bind('<ButtonPress-1>', self._stage_mouse_down)
        self.stage_canvas.bind('<B1-Motion>', self._stage_mouse_move)
        self.stage_canvas.bind('<ButtonRelease-1>', self._stage_mouse_up)
        self.stage_canvas.bind('<ButtonPress-2>', self._stage_pan_begin)
        self.stage_canvas.bind('<B2-Motion>', self._stage_pan_move)
        self.stage_canvas.bind('<MouseWheel>', self._stage_wheel)
        self.stage_canvas.bind('<Button-4>', lambda _: self._stage_wheel_delta(1))
        self.stage_canvas.bind('<Button-5>', lambda _: self._stage_wheel_delta(-1))
        cmpbar = ttk.Frame(center)
        cmpbar.pack(fill='x', pady=(7, 0))
        ttk.Button(cmpbar, text='参考画像を選択', command=self.load_reference).pack(side='left', padx=3)
        ttk.Combobox(cmpbar, textvariable=self.reference_mode, values=('座標照合', '並列', '重ね合わせ'),
                     width=11, state='readonly').pack(side='left', padx=3)
        ttk.Label(cmpbar, text='不透明度').pack(side='left', padx=3)
        tk.Scale(cmpbar, from_=0, to=1, resolution=.1, orient='horizontal',
                 variable=self.reference_opacity, length=92, showvalue=False,
                 bg=COLORS['panel'], fg=COLORS['text'], troughcolor=COLORS['alt'],
                 highlightthickness=0, command=lambda _: self.draw_stage()).pack(side='left')
        ttk.Button(cmpbar, text='全体表示 (F)', command=self.fit_stage).pack(side='right')
        ttk.Label(cmpbar, textvariable=self.stage_cursor_var, foreground=COLORS['muted']).pack(side='right', padx=4)
        self.reference_mode.trace_add('write', lambda *_: self.draw_stage())

        right = ttk.Frame(upper, padding=(8, 10))
        upper.add(right, weight=3)
        ttk.Label(right, text='選択中の設定', font=('Segoe UI', 11, 'bold')).pack(anchor='w', pady=(0, 6))
        self.property_tabs = ttk.Notebook(right)
        self.property_tabs.pack(fill='both', expand=True)
        actor_page = ScrollableContent(self.property_tabs)
        marker_page = ScrollableContent(self.property_tabs)
        detail_page = ScrollableContent(self.property_tabs)
        self.property_tabs.add(actor_page, text='Actor')
        self.property_tabs.add(marker_page, text='イベント情報')
        self.property_tabs.add(detail_page, text='詳細')
        actor_tab = actor_page.inner
        marker_tab = marker_page.inner
        detail_tab = detail_page.inner
        self.actor_vars = {}
        fields = [
            ('label', '表示名', 'entry', None), ('team', '陣営', 'combo', ('味方','敵')),
            ('formation_slot', '配置マス (1～9)', 'entry', None),
            ('orientation', '向き', 'combo', ('左','右')),
            ('offset_x', '位置X (px)', 'entry', None), ('offset_y', '位置Y (px)', 'entry', None),
            ('scale', '倍率', 'entry', None),
        ]
        for key, label, kind, values in fields:
            row = ttk.Frame(actor_tab)
            row.pack(fill='x', pady=3)
            ttk.Label(row, text=label, width=16).pack(side='left')
            v = tk.StringVar()
            self.actor_vars[key] = v
            if kind == 'combo':
                ttk.Combobox(row, textvariable=v, values=values, state='readonly', width=14).pack(side='left', fill='x', expand=True)
            else:
                ttk.Entry(row, textvariable=v, width=16).pack(side='left', fill='x', expand=True)
        ttk.Label(actor_tab, text='画面上の初期足元位置（X/Y px）', foreground=COLORS['teal']).pack(anchor='w', pady=(8,2))
        coord_row = ttk.Frame(actor_tab)
        coord_row.pack(fill='x')
        self.actor_screen_x_var = tk.StringVar(value='')
        self.actor_screen_y_var = tk.StringVar(value='')
        ttk.Label(coord_row, text='X').pack(side='left')
        ttk.Entry(coord_row, textvariable=self.actor_screen_x_var, width=10).pack(side='left', padx=3)
        ttk.Label(coord_row, text='Y').pack(side='left')
        ttk.Entry(coord_row, textvariable=self.actor_screen_y_var, width=10).pack(side='left', padx=3)
        ttk.Button(actor_tab, text='指定した画面位置へ配置', command=self.apply_actor_screen_position,
                   style='Accent.TButton').pack(fill='x', pady=(3,7))
        ttk.Label(actor_tab, text='論理Formation番号は維持します。プレビュー用の個別座標です。',
                  foreground=COLORS['muted'], wraplength=260).pack(anchor='w', pady=(0,5))
        ttk.Button(actor_tab, text='Actor設定を反映', command=self.apply_actor).pack(fill='x', pady=8)
        self.sequence_var = tk.StringVar(value='なし')
        self.start_var = tk.StringVar(value='0')
        self.seq_approved = tk.BooleanVar(value=False)
        self._property(actor_tab, '攻撃', self.sequence_var, 'label')
        self._property(actor_tab, '開始Tick', self.start_var)
        ttk.Checkbutton(actor_tab, text='攻撃Sequenceを採用する', variable=self.seq_approved).pack(anchor='w', pady=3)
        ttk.Button(actor_tab, text='Sequence設定を反映', command=self.apply_sequence).pack(fill='x', pady=7)

        self.marker_vars = {}
        marker_specs = [
            ('label','表示名',None), ('type','イベント種類',tuple(EVENT_LABELS.values())),
            ('motion','反応Motion',MOTIONS), ('evidence_status','根拠状態',tuple(EVIDENCE_LABELS.values())),
        ]
        for key, label, opts in marker_specs:
            v = tk.StringVar()
            self.marker_vars[key] = v
            self._property(marker_tab, label, v, 'combo' if opts else 'entry', opts)
        self.marker_approved = tk.BooleanVar(value=False)
        self.marker_exception = tk.BooleanVar(value=False)
        ttk.Checkbutton(marker_tab, text='書出し承認', variable=self.marker_approved).pack(anchor='w', pady=2)
        ttk.Checkbutton(marker_tab, text='範囲外を例外承認', variable=self.marker_exception).pack(anchor='w', pady=2)
        ttk.Label(marker_tab, text='観測根拠・メモ').pack(anchor='w')
        self.marker_note = tk.Text(marker_tab, height=3, bg=COLORS['alt'], fg=COLORS['text'],
                                  insertbackground=COLORS['text'], relief='flat', wrap='word')
        self.marker_note.pack(fill='x', pady=3)
        ttk.Button(marker_tab, text='Marker設定を反映', style='Accent.TButton',
                   command=self.apply_marker).pack(fill='x', pady=7)
        ttk.Label(marker_tab, text='時刻は下部「表示イベント」でMotionの開始／終了＋Offsetを設定します。',
                  foreground=COLORS['muted'], wraplength=250).pack(anchor='w')

        self.layout_status = tk.StringVar(value=EVIDENCE_LABELS['unverified'])
        self.snap_var = tk.StringVar(value='1')
        self._property(detail_tab, 'Stage配置の根拠', self.layout_status, 'combo', tuple(EVIDENCE_LABELS.values()))
        ttk.Button(detail_tab, text='Stage根拠を反映', command=self.apply_layout).pack(fill='x', pady=6)
        self._property(detail_tab, 'Snap (Frame)', self.snap_var, 'combo', ('なし','1','5','10','Marker/境界'))
        self._property(detail_tab, 'タイムライン倍率', tk.StringVar(value='ホイールまたは+ / -'), 'label')
        ttk.Checkbutton(detail_tab, text='骨格アニメーションをStageに表示',
                        variable=self.show_animation, command=self.draw_stage).pack(anchor='w', pady=(7, 3))
        self._property(detail_tab, '描画方式 (GPU優先)', self.render_backend, 'combo', ('gpu', 'cpu'))
        self.render_backend.trace_add('write', lambda *_: self.change_render_backend())
        ttk.Button(detail_tab, text='GPU動作診断', command=self.show_gpu_diagnostics).pack(fill='x', pady=4)
        self._property(detail_tab, '重なり補正 (表示専用)', self.hair_layer, 'combo',
                       ('original', 'swap', 'front', 'back'))
        self.hair_layer.trace_add('write', lambda *_: self.draw_stage())
        ttk.Label(detail_tab, text='GPUはModernGL/OpenGL 3.3を使用。GPUが使用不可ならCPUに切替。\n'
                  '表示補正はClient書出しへ含めません。原作との画素一致は未確認です。',
                  wraplength=260, foreground=COLORS['amber']).pack(fill='x', pady=8)
        ttk.Button(detail_tab, text='敵を左奥・味方を右手前に配置',
                   command=self.reset_stage_orientation).pack(fill='x', pady=5)
        ttk.Button(detail_tab, text='Stage配置の数値を編集', command=self.edit_stage_layout).pack(fill='x', pady=5)
        ttk.Button(detail_tab, text='未解決・検証レポート', command=self.show_issues).pack(fill='x', pady=5)
        ttk.Button(detail_tab, text='ループ終端を指定', command=self.set_loop_end).pack(fill='x', pady=5)

        transport = ttk.Frame(lower, padding=(7, 4))
        transport.pack(fill='x')
        playbar = ttk.Frame(transport)
        playbar.pack(fill='x')
        ttk.Button(playbar, text='|◀', command=lambda: self.seek(0)).pack(side='left', padx=1)
        ttk.Button(playbar, text='−1f', command=lambda: self.step(-1)).pack(side='left', padx=1)
        self.play_btn = ttk.Button(playbar, text='▶ 再生', command=self.toggle_play)
        self.play_btn.pack(side='left', padx=4)
        ttk.Button(playbar, text='+1f', command=lambda: self.step(1)).pack(side='left', padx=1)
        ttk.Button(playbar, text='前のMarker', command=lambda: self.seek_marker(-1)).pack(side='left', padx=2)
        ttk.Button(playbar, text='次のMarker', command=lambda: self.seek_marker(1)).pack(side='left', padx=2)
        ttk.Label(playbar, text='Frame:').pack(side='left', padx=(8, 2))
        ttk.Entry(playbar, textvariable=self.seek_tick_var, width=7).pack(side='left')
        ttk.Button(playbar, text='移動', command=self.seek_from_entry).pack(side='left', padx=(2, 6))
        self.tick_var = tk.StringVar()
        settingsbar = ttk.Frame(transport)
        settingsbar.pack(fill='x', pady=(3,0))
        ttk.Checkbutton(settingsbar, text='区間ループ', variable=self.loop).pack(side='left', padx=(2,3))
        ttk.Label(settingsbar, text='開始').pack(side='left')
        ttk.Entry(settingsbar, textvariable=self.loop_start_var, width=6).pack(side='left', padx=2)
        ttk.Label(settingsbar, text='終了').pack(side='left')
        ttk.Entry(settingsbar, textvariable=self.loop_end_var, width=6).pack(side='left', padx=(2,7))
        ttk.Combobox(settingsbar, textvariable=self.speed, values=('0.25', '0.5', '1', '2'),
                     state='readonly', width=5).pack(side='left', padx=2)
        ttk.Label(settingsbar, text='倍速（表示専用）').pack(side='left', padx=3)
        ttk.Label(settingsbar, textvariable=self.tick_var, font=('Consolas', 10, 'bold'),
                  foreground=COLORS['teal']).pack(side='left', padx=(18,4))
        ttk.Button(settingsbar, text='Timelineを全体表示', command=self.fit_timeline).pack(side='right', padx=2)
        self.focus_editor_button = ttk.Button(settingsbar, text='Timelineを拡大', command=self.toggle_editor_focus)
        self.focus_editor_button.pack(side='right', padx=2)
        editor_split = ttk.Panedwindow(lower, orient='horizontal')
        editor_split.pack(fill='both', expand=True, padx=8, pady=(0, 6))
        timeline_area = ttk.Frame(editor_split)
        editor_split.add(timeline_area, weight=7)
        timing_area = ttk.Frame(editor_split, padding=(8, 3))
        editor_split.add(timing_area, weight=3)
        markerbar = ttk.Frame(timeline_area, padding=(2, 0))
        self.markerbar = markerbar
        markerbar.pack(fill='x')
        common_events = ttk.Frame(markerbar)
        common_events.pack(fill='x')
        ttk.Label(common_events, text='現在位置へ:', foreground=COLORS['muted']).pack(side='left', padx=(1, 3))
        ttk.Button(common_events, text='+ ダメージ', style='Compact.TButton', width=10,
                   command=lambda: self.add_event_at_playhead('damage_number')).pack(side='left', padx=1)
        ttk.Button(common_events, text='+ Voice', style='Compact.TButton', width=8,
                   command=lambda: self.add_event_at_playhead('voice_request')).pack(side='left', padx=1)
        more_events = ttk.Frame(markerbar)
        more_events.pack(fill='x', pady=(2,0))
        ttk.Label(more_events, text='その他:', foreground=COLORS['muted']).pack(side='left', padx=(1, 3))
        self.quick_event_kind = tk.StringVar(value='SE要求')
        self.quick_event_combo = ttk.Combobox(more_events, textvariable=self.quick_event_kind,
                         values=tuple(EVENT_LABELS.values()), state='readonly', width=13)
        self.quick_event_combo.pack(side='left', padx=(1,2))
        ttk.Button(more_events, text='+ 追加', style='Compact.TButton', width=7,
                   command=self.add_quick_event_type).pack(side='left', padx=1)
        ttk.Button(more_events, text='削除', style='Compact.TButton', width=6,
                   command=self.remove_marker).pack(side='right', padx=1)
        timeline_box = ttk.Frame(timeline_area, padding=(2, 6))
        timeline_box.pack(fill='both', expand=True)
        self.timeline = tk.Canvas(timeline_box, bg='#101b2b', highlightthickness=1,
                                  highlightbackground=COLORS['line'], height=230)
        self.timeline.pack(fill='both', expand=True, side='left')
        self.timeline_scroll_y = ttk.Scrollbar(timeline_box, orient='vertical', command=self.timeline.yview)
        self.timeline_scroll_y.pack(side='right', fill='y')
        self.timeline.configure(yscrollcommand=self.timeline_scroll_y.set)
        self.timeline_scroll = ttk.Scrollbar(timeline_area, orient='horizontal', command=self.timeline.xview)
        self.timeline_scroll.pack(fill='x', padx=2)
        self.timeline.configure(xscrollcommand=self.timeline_scroll.set)
        self.timeline.bind('<Configure>', lambda _: self.draw_timeline())
        self.timeline.bind('<ButtonPress-1>', self._timeline_down)
        self.timeline.bind('<B1-Motion>', self._timeline_move)
        self.timeline.bind('<ButtonRelease-1>', self._timeline_up)
        self.timeline.bind('<Double-Button-1>', self._timeline_double)
        self.timeline.bind('<MouseWheel>', self._timeline_wheel)
        self.timeline.bind('<Button-4>', lambda _: self.zoom_timeline(1.15))
        self.timeline.bind('<Button-5>', lambda _: self.zoom_timeline(1/1.15))
        self._build_timing_editor(timing_area)

        self.status_var = tk.StringVar(value='新しい調整 / 保存されていません')
        footer = ttk.Frame(self, padding=(10, 6))
        footer.pack(fill='x')
        ttk.Label(footer, textvariable=self.status_var, foreground=COLORS['muted']).pack(side='left')
        ttk.Button(footer, text='問題を確認', command=self.show_issues).pack(side='right')

    def _build_timing_editor(self, parent):
        """Motion arrangement and event offsets are separate, visible tabs."""
        self.timing_tabs = ttk.Notebook(parent)
        self.timing_tabs.pack(fill='both', expand=True)
        motions_tab = ScrollableContent(self.timing_tabs)
        events_tab = ttk.Frame(self.timing_tabs, padding=6)
        self.timing_tabs.add(motions_tab, text='Motion / 移動 / 待機')
        self.timing_tabs.add(events_tab, text='表示イベント')
        self._build_sequence_editor(motions_tab.inner)
        # Keep the event list visible while the offset/settings form scrolls below.
        list_header = ttk.Frame(events_tab)
        list_header.pack(fill='x', padx=6, pady=(3, 1))
        ttk.Label(list_header, text='表示イベント（選択で時刻へ移動）',
                  foreground=COLORS['teal']).pack(side='left')
        ttk.Label(list_header, text='複数選択可', foreground=COLORS['muted']).pack(side='right')
        table_frame = ttk.Frame(events_tab)
        table_frame.pack(fill='x', padx=6, pady=(0, 4))
        self.timing_event_tree = ttk.Treeview(table_frame, show='headings',
                                              columns=('kind', 'base', 'offset', 'tick'),
                                              selectmode='extended', height=4)
        for key, title, width in [('kind','イベント',110), ('base','基準Motion',135),
                                  ('offset','差分',55), ('tick','時刻',55)]:
            self.timing_event_tree.heading(key, text=title)
            self.timing_event_tree.column(key, width=width, minwidth=35, stretch=key=='base',
                                          anchor='w' if key in ('kind','base') else 'center')
        scroller = ttk.Scrollbar(table_frame, orient='vertical', command=self.timing_event_tree.yview)
        self.timing_event_tree.configure(yscrollcommand=scroller.set)
        self.timing_event_tree.pack(side='left', fill='x', expand=True)
        scroller.pack(side='right', fill='y')
        self.timing_event_tree.bind('<<TreeviewSelect>>', self._on_timing_event_selected)
        self.timing_event_tree.bind('<Double-1>', self.open_event_editor)
        self.timing_event_tree.bind('<Return>', self.open_event_editor)
        quickbar = ttk.Frame(events_tab)
        quickbar.pack(fill='x', padx=6, pady=(0, 4))
        ttk.Label(quickbar, text='調整:', foreground=COLORS['muted']).pack(side='left', padx=(0,2))
        for delta in (-10, -1, 1, 10):
            ttk.Button(quickbar, text=f'{delta:+d}f', style='Compact.TButton', width=5,
                       command=lambda value=delta: self.nudge_timing_marker(value)).pack(side='left', padx=1)
        ttk.Button(quickbar, text='詳細編集…', style='Compact.TButton', width=10,
                   command=self.open_event_editor).pack(side='right', padx=1)
        event_form = ScrollableContent(events_tab)
        event_form.pack(fill='both', expand=True)
        parent = event_form.inner
        ttk.Label(parent, text='モーションとのタイミング調整',
                  font=('Segoe UI', 11, 'bold'), foreground=COLORS['teal']).pack(anchor='w', pady=(0, 5))
        self.timing_stage_var = tk.StringVar()
        self.timing_anchor_var = tk.StringVar(value='開始')
        self.timing_offset_var = tk.StringVar(value='0')
        self.timing_damage_var = tk.StringVar(value=DEFAULT_PREVIEW_DAMAGE)
        self.timing_voice_var = tk.StringVar()
        self.timing_new_kind_var = tk.StringVar(value='ダメージ表示')
        self.timing_preview_var = tk.StringVar(value='Motionを選択してください')
        line = ttk.Frame(parent)
        line.pack(fill='x', pady=(0,3))
        ttk.Label(line, text='追加するイベント').pack(side='left', padx=(0,5))
        self.timing_kind_combo = ttk.Combobox(line, textvariable=self.timing_new_kind_var,
                         values=list(EVENT_LABELS.values()), state='readonly')
        self.timing_kind_combo.pack(side='left', fill='x', expand=True)
        line = ttk.Frame(parent)
        line.pack(fill='x', pady=2)
        ttk.Label(line, text='基準Motion').pack(side='left', padx=(0, 4))
        self.timing_stage_combo = ttk.Combobox(line, textvariable=self.timing_stage_var,
                                                state='readonly', width=26)
        self.timing_stage_combo.pack(side='left', fill='x', expand=True)
        self.timing_stage_combo.bind('<<ComboboxSelected>>', self._on_timing_stage_selected)
        line = ttk.Frame(parent)
        line.pack(fill='x', pady=2)
        ttk.Label(line, text='基準').pack(side='left')
        anchor = ttk.Combobox(line, textvariable=self.timing_anchor_var,
                              values=('開始', '終了'), state='readonly', width=5)
        anchor.pack(side='left', padx=4)
        anchor.bind('<<ComboboxSelected>>', lambda _: self._update_timing_preview())
        ttk.Label(line, text='Offset (f)').pack(side='left', padx=(5, 3))
        offset = ttk.Spinbox(line, from_=-999999, to=999999,
                             textvariable=self.timing_offset_var, width=7)
        offset.pack(side='left')
        offset.bind('<Return>', lambda _: self.apply_timing_offset())
        self.timing_offset_var.trace_add('write', lambda *_: self._update_timing_preview())
        ttk.Label(parent, textvariable=self.timing_preview_var,
                  foreground=COLORS['amber']).pack(anchor='w', pady=(1, 3))
        line = ttk.Frame(parent)
        line.pack(fill='x', pady=(1, 3))
        ttk.Button(line, text='現在フレームを基準にする', command=self.use_playhead_offset).pack(side='left', fill='x', expand=True)
        ttk.Button(line, text='計算位置を確認', command=self.seek_to_offset_preview).pack(side='left', fill='x', expand=True, padx=(4,0))
        line = ttk.Frame(parent)
        line.pack(fill='x', pady=2)
        ttk.Label(line, text='ダメージ数値 (確認用)').pack(side='left')
        ttk.Entry(line, textvariable=self.timing_damage_var, width=12).pack(side='right')
        line = ttk.Frame(parent)
        line.pack(fill='x', pady=2)
        ttk.Label(line, text='Voice名 / 番号').pack(side='left')
        ttk.Entry(line, textvariable=self.timing_voice_var, width=20).pack(side='right', fill='x', expand=True)
        line = ttk.Frame(parent)
        line.pack(fill='x', pady=(2, 4))
        ttk.Button(line, text='基準とOffsetを反映', style='Accent.TButton',
                   command=self.apply_timing_offset).pack(side='left', fill='x', expand=True, padx=(0, 3))
        ttk.Button(line, text='この位置に新規追加', command=self.add_timing_selected_type).pack(side='left', fill='x', expand=True)
        ttk.Button(parent, text='表示内容を反映（選択イベント）', command=self.apply_event_details).pack(fill='x', pady=(0, 3))
        ttk.Label(parent, text='全イベントはMotion開始・終了を基準にした整数Frameです。'
                          '実ゲームのHPやVoice選択条件には影響しません。',
                  foreground=COLORS['muted'], wraplength=340).pack(anchor='w', pady=3)

    def _build_sequence_editor(self, parent):
        """Edit motion order and inter-stage wait times in integer 60 Hz frames."""
        ttk.Label(parent, text='Motionの順序・間の待機時間',
                  font=('Segoe UI', 11, 'bold'), foreground=COLORS['teal']).pack(anchor='w', pady=(0, 5))
        self.seq_editor_summary = tk.StringVar(value='先に素材とSequenceを追加してください')
        ttk.Label(parent, textvariable=self.seq_editor_summary, wraplength=330,
                  foreground=COLORS['muted']).pack(anchor='w', pady=(0, 5))
        self.movement_button_top = ttk.Button(parent, text='選択Motionの移動条件を編集…',
                                               style='Accent.TButton', command=self.edit_stage_movement)
        self.movement_button_top.pack(fill='x', pady=(0,5))
        area = ttk.Frame(parent)
        area.pack(fill='x')
        self.seq_stage_tree = ttk.Treeview(area, columns=('order','motion','duration','move','wait','start'),
                                           show='headings', selectmode='browse', height=5)
        for key, title, width in (('order','順',34),('motion','Motion',100),('duration','長さ',47),
                                  ('move','到着待ち',65),('wait','待機',47),('start','開始f',55)):
            self.seq_stage_tree.heading(key, text=title)
            self.seq_stage_tree.column(key, width=width, minwidth=30,
                                       stretch=key=='motion', anchor='w' if key=='motion' else 'center')
        scroll = ttk.Scrollbar(area, orient='vertical', command=self.seq_stage_tree.yview)
        self.seq_stage_tree.configure(yscrollcommand=scroll.set)
        self.seq_stage_tree.pack(side='left', fill='both', expand=True)
        scroll.pack(side='right', fill='y')
        self.seq_stage_tree.bind('<<TreeviewSelect>>', self._on_sequence_stage_selected)
        self.seq_stage_tree.bind('<Double-1>', self.seek_selected_stage)
        self.seq_stage_tree.bind('<Return>', self.seek_selected_stage)
        self.seq_motion_var = tk.StringVar()
        self.seq_wait_var = tk.StringVar(value='0')
        form = ttk.Frame(parent)
        form.pack(fill='x', pady=(6, 2))
        ttk.Label(form, text='Motion').pack(side='left')
        self.seq_motion_combo = ttk.Combobox(form, textvariable=self.seq_motion_var,
                                              state='readonly', width=17)
        self.seq_motion_combo.pack(side='left', fill='x', expand=True, padx=(4, 6))
        self.seq_add_button = ttk.Button(form, text='末尾に追加', command=self.insert_selected_motion)
        self.seq_add_button.pack(side='right')
        form = ttk.Frame(parent)
        form.pack(fill='x', pady=3)
        self.seq_up_button = ttk.Button(form, text='↑ 上へ', command=lambda: self.move_selected_stage(-1))
        self.seq_up_button.pack(side='left', expand=True, fill='x', padx=1)
        self.seq_down_button = ttk.Button(form, text='↓ 下へ', command=lambda: self.move_selected_stage(1))
        self.seq_down_button.pack(side='left', expand=True, fill='x', padx=1)
        self.seq_change_button = ttk.Button(form, text='Motion変更', command=self.change_selected_motion)
        self.seq_change_button.pack(side='left', expand=True, fill='x', padx=1)
        self.seq_delete_button = ttk.Button(form, text='削除', command=self.delete_selected_stage)
        self.seq_delete_button.pack(side='left', padx=1)
        form = ttk.Frame(parent)
        form.pack(fill='x', pady=(5, 3))
        ttk.Label(form, text='このMotion終了後の待機').pack(side='left')
        self.seq_wait_spin = ttk.Spinbox(form, from_=0, to=MAX_TICKS, textvariable=self.seq_wait_var, width=7)
        self.seq_wait_spin.pack(side='left', padx=4)
        self.seq_wait_spin.bind('<Return>', lambda _: self.apply_stage_wait())
        ttk.Label(form, text='f').pack(side='left')
        self.seq_wait_button = ttk.Button(form, text='待機を反映', style='Accent.TButton',
                   command=self.apply_stage_wait)
        self.seq_wait_button.pack(side='right', fill='x', expand=True, padx=(5, 0))
        self.movement_summary_var = tk.StringVar(value='移動なし / 次のMotionは終了後に開始')
        self.movement_button = ttk.Button(parent, text='移動完了後に次のMotionへ…',
                                         style='Accent.TButton', command=self.edit_stage_movement)
        self.movement_button.pack(fill='x', pady=(4,2))
        ttk.Label(parent, textvariable=self.movement_summary_var, foreground=COLORS['amber'],
                  wraplength=330).pack(fill='x', pady=(0,3))
        self.seq_convert_button = ttk.Button(parent, text='自由編集へ切替（攻撃Presetから独立）',
                   command=self.convert_sequence_to_custom)
        self.seq_convert_button.pack(fill='x', pady=(5, 2))
        ttk.Label(parent, text='通常/特殊攻撃の順序は固定です。自由編集は表示用Sequenceです。'
                  '待機中は直前のMotion最終姿勢を保持します。',
                  foreground=COLORS['muted'], wraplength=330).pack(anchor='w', pady=2)

    def _update_scope_indicators(self):
        if not hasattr(self, 'preset_status_var'):
            return
        editor = self.project.get('editor', {})
        scope = editor.get('edit_scope', 'base')
        character_id = editor.get('character_id', '')
        key = editor.get('preset_key', 'normal_attack')
        self.edit_scope_var.set('個別Override' if scope == 'override' else '共通Preset')
        self.character_key_var.set(character_id)
        self.preset_status_var.set(f'{key} / ' + (f'個別: {character_id}' if scope == 'override' else '共通'))
        if hasattr(self, 'character_combo'):
            self.character_combo.configure(values=tuple(sorted(self.project.get('character_overrides', {}))))
        if hasattr(self, 'template_var'):
            for preset_id in self.project.get('base_presets', {}):
                if preset_id not in self.template_options.values():
                    self.template_options[preset_id] = preset_id
            self.preset_combo.configure(values=tuple(self.template_options))
            matched = next((label for label, action in self.template_options.items() if action == key), None)
            if matched:
                self.template_var.set(matched)

    def _switch_active_preset(self, key: str, character_id: str | None = None):
        try:
            if character_id:
                validate_character_id(character_id)
            if key not in self.project['base_presets']:
                raise ValueError('共通Presetが見つかりません。')
            if (self.project['editor'].get('preset_key') == key and
                    self.project['editor'].get('character_id', '') == (character_id or '') and
                    self.project['editor'].get('edit_scope', 'base') == ('override' if character_id else 'base')):
                return
            # Persist edits to the previously active authoring context first.
            commit_preview(self.project)
            activate_preview(self.project, key, character_id)
            self._update_scope_indicators()
            self.marker_ids.clear()
            self._selected_stage_id = None
            self.inspection_override = False
            self.pause()
            self.seek(0)
            self.refresh_all()
        except (ValueError, KeyError, TypeError) as exc:
            messagebox.showerror('編集対象を変更できません', str(exc), parent=self)
            self._update_scope_indicators()

    def switch_preset_scope(self):
        scope = self.edit_scope_var.get()
        character_id = self.character_key_var.get().strip() if scope == '個別Override' else None
        if scope == '個別Override' and not character_id:
            messagebox.showinfo('Character ID', '個別設定を作るキャラクターの識別子を入力してください。\n'
                                'プレビュー用素材のファイル名からは自動推定しません。', parent=self)
            return
        self._switch_active_preset(self.project['editor']['preset_key'], character_id)

    def rename_character_override(self):
        editor = self.project['editor']
        old = editor.get('character_id') if editor.get('edit_scope') == 'override' else None
        if not old or old not in self.project['character_overrides']:
            messagebox.showinfo('個別設定', '変更する個別設定を先に選択してください。', parent=self)
            return
        new = simpledialog.askstring('Character IDを変更', '新しいCharacter IDを指定してください。',
                                     initialvalue=old, parent=self)
        if new is None:
            return
        try:
            new = validate_character_id(new.strip())
            if new == old:
                return
            if new in self.project['character_overrides']:
                raise ValueError('変更先のCharacter IDはすでに登録されています。')
            commit_preview(self.project)
            self.snapshot()
            self.project['character_overrides'][new] = self.project['character_overrides'].pop(old)
            activate_preview(self.project, editor['preset_key'], new)
            self.changed()
        except ValueError as exc:
            messagebox.showerror('個別ID変更', str(exc), parent=self)

    def clone_base_preset(self):
        key = simpledialog.askstring('共通Presetを追加',
            '新しいPreset IDを英語で指定してください。\n現在の共通設定を複製します。', parent=self)
        if key is None:
            return
        key = key.strip()
        try:
            if not key:
                raise ValueError('Preset IDを入力してください。')
            commit_preview(self.project)
            self.snapshot()
            add_preset(self.project, key, clone_from=self.project['editor']['preset_key'])
            activate_preview(self.project, key)
            self._update_scope_indicators()
            self.changed()
        except ValueError as exc:
            messagebox.showerror('Presetの追加', str(exc), parent=self)

    def remove_character_override(self):
        editor = self.project['editor']
        character_id = editor.get('character_id') if editor.get('edit_scope') == 'override' else None
        if not character_id:
            messagebox.showinfo('個別設定', '先に個別設定を選択してください。', parent=self)
            return
        key = editor['preset_key']
        if key not in self.project['character_overrides'].get(character_id, {}):
            messagebox.showinfo('個別設定', 'このキャラクターには共通設定との差分がありません。', parent=self)
            return
        if not messagebox.askyesno('個別差分を解除',
                f'{character_id} / {key} の個別差分を削除し、共通設定へ戻しますか？\n'
                '元の共通設定は変更しません。Ctrl+Zで復元できます。', parent=self):
            return
        self.snapshot()
        self.project['character_overrides'][character_id].pop(key, None)
        if not self.project['character_overrides'][character_id]:
            self.project['character_overrides'].pop(character_id)
        activate_preview(self.project, key, character_id)
        self.changed()

    def add_selected_template(self):
        """Create the sequence selected in the compact main toolbar."""
        action = self.template_options.get(self.template_var.get())
        if action is not None:
            self.add_template(action)

    def toggle_editor_focus(self):
        """Temporarily give the timeline and editor most of the window height."""
        self._focused_editor = not self._focused_editor
        height = self.main_split.winfo_height()
        if height > 250:
            self.main_split.sashpos(0, int(height * (0.27 if self._focused_editor else 0.48)))
        self.focus_editor_button.configure(
            text='通常の画面に戻す' if self._focused_editor else 'Timelineを拡大')

    def fit_timeline(self):
        """Fit authored duration without modifying integer timing or export."""
        usable = max(160, self.timeline.winfo_width() - 138)
        duration = max(1, self.max_tick())
        self.project['editor']['zoom'] = max(2.5, min(42.0, usable / duration))
        self.draw_timeline()
        self.timeline.xview_moveto(0)

    def _ensure_tick_visible(self, tick: int):
        width = self._timeline_width()
        view = max(1, self.timeline.winfo_width())
        start = self.timeline.canvasx(0)
        x = self.tx(tick)
        pad = min(80, max(18, view // 8))
        if x < start + pad or x > start + view - pad:
            target = max(0, x - view * .38)
            self.timeline.xview_moveto(min(1.0, target / max(width, 1)))

    def open_event_editor(self, _event=None):
        """Single-window editor for marker timing and important metadata."""
        selected = sorted(self.marker_ids)
        if len(selected) != 1:
            if self.timing_event_tree.selection():
                selected = list(self.timing_event_tree.selection())
            if len(selected) != 1:
                messagebox.showinfo('イベント編集', '編集するイベントを1件選択してください。', parent=self)
                return
        marker = find_item(self.project['markers'], selected[0])
        if not marker:
            return
        intervals, _, _ = resolve_timeline(self.project)
        if not intervals:
            seq = self._current_sequence()
            if not seq:
                messagebox.showwarning('基準Motion', '有効なMotionがありません。', parent=self)
                return
            intervals = [dict(sequence_id=seq['id'], actor_id=seq.get('actor_id'),
                              stage_index=i, stage_id=sid, motion=seq['stages'][i],
                              start_tick=None, end_tick=None)
                         for i, sid in enumerate(seq['stage_ids'])]
        names = []
        for item in intervals:
            actor = find_item(self.project['actors'], item['actor_id'])
            names.append(f'{actor.get("label", "Actor") if actor else "Actor"} / '
                         f'{item["stage_index"] + 1}: {item["motion"]} '
                         f'({item["start_tick"]}-{item["end_tick"]}f)' if item['start_tick'] is not None else
                         f'{item["stage_index"] + 1}: {item["motion"]} (素材未指定)')
        when = marker['when']
        index = next((i for i, item in enumerate(intervals)
                      if item['sequence_id'] == when.get('sequence_id') and
                      item['stage_id'] == when.get('stage_id')), 0)
        actors = self.project['actors']
        actor_names = [a.get('label', a['id']) + f' [{a["team"]}]' for a in actors]
        target_ix = next((i for i, a in enumerate(actors)
                          if a['id'] == marker.get('actor_id')), -1)

        dlg = tk.Toplevel(self)
        dlg.title('表示イベントを編集')
        dlg.geometry('565x565')
        dlg.minsize(480, 520)
        dlg.transient(self)
        dlg.grab_set()
        container = ttk.Frame(dlg, padding=15)
        container.pack(fill='both', expand=True)
        name_var = tk.StringVar(value=marker.get('label', marker['type']))
        kind_var = tk.StringVar(value=EVENT_LABELS.get(marker['type'], marker['type']))
        stage_var = tk.StringVar(value=names[index])
        anchor_var = tk.StringVar(value='開始' if when['anchor'] == 'stage_start' else '終了')
        offset_var = tk.StringVar(value=str(when['offset_ticks']))
        target_var = tk.StringVar(value=actor_names[target_ix] if target_ix >= 0 else 'なし')
        evidence_var = tk.StringVar(value=EVIDENCE_LABELS.get(marker.get('evidence_status', 'unverified'), '未確認'))
        reaction_var = tk.StringVar(value=marker.get('settings', {}).get('motion', 'damage'))
        number_var = tk.StringVar(value=str(marker.get('settings', {}).get('preview_number', DEFAULT_PREVIEW_DAMAGE)))
        voice_var = tk.StringVar(value=str(marker.get('settings', {}).get('voice_identifier', '')))
        approved_var = tk.BooleanVar(value=bool(marker.get('approved')))
        frame_var = tk.StringVar()

        def row(label, var, options=None):
            line = ttk.Frame(container)
            line.pack(fill='x', pady=3)
            ttk.Label(line, text=label, width=18).pack(side='left')
            if options is None:
                field = ttk.Entry(line, textvariable=var)
            else:
                field = ttk.Combobox(line, textvariable=var, values=options, state='readonly')
            field.pack(side='left', fill='x', expand=True)
            return field

        ttk.Label(container, text='イベント時刻をMotion基準で編集します',
                  font=('Yu Gothic UI', 11, 'bold'), foreground=COLORS['teal']).pack(anchor='w', pady=(0,6))
        row('表示名', name_var)
        row('種類', kind_var, tuple(EVENT_LABELS.values()))
        row('基準Motion', stage_var, names)
        row('基準位置', anchor_var, ('開始', '終了'))
        row('Offset (f)', offset_var)
        row('対象Actor', target_var, ('なし',) + tuple(actor_names))
        settings_header = ttk.Label(container, text='イベント固有の表示設定', foreground=COLORS['teal'])
        settings_header.pack(anchor='w', pady=(8,2))
        reaction_row = row('反応Motion', reaction_var, MOTIONS)
        damage_row = row('表示する数値（仮）', number_var)
        voice_row = row('Voice / SE名', voice_var)
        settings_end = ttk.Frame(container)
        settings_end.pack(fill='x')

        def update_settings_visibility(*_args):
            kind = next((code for code, label in EVENT_LABELS.items() if label == kind_var.get()), None)
            for widget, visible in ((reaction_row, kind == 'reaction_motion'),
                                    (damage_row, kind == 'damage_number'),
                                    (voice_row, kind in ('voice_request', 'se_request'))):
                if visible:
                    widget.master.pack(fill='x', pady=3, before=settings_end)
                else:
                    widget.master.pack_forget()
        kind_var.trace_add('write', update_settings_visibility)
        update_settings_visibility()

        timing_line = ttk.Frame(container)
        timing_line.pack(fill='x', pady=(6,3))
        ttk.Label(timing_line, textvariable=frame_var, foreground=COLORS['amber']).pack(side='left')

        def selected_baseline():
            pos = names.index(stage_var.get())
            stage = intervals[pos]
            baseline = stage['start_tick'] if anchor_var.get() == '開始' else stage['end_tick']
            return pos, stage, baseline

        def recompute(*_args):
            try:
                _, _, baseline = selected_baseline()
                tick = baseline + int(offset_var.get()) if baseline is not None else None
                frame_var.set(f'確定予定: {tick} f  /  {tick / TICKS_PER_SECOND:.3f} 秒'
                              if baseline is not None else '基準MotionからのOffsetで保存（素材未指定）')
            except (ValueError, IndexError):
                frame_var.set('基準MotionとOffsetを確認してください。')
        for variable in (stage_var, anchor_var, offset_var):
            variable.trace_add('write', recompute)
        recompute()
        buttons = ttk.Frame(container)
        buttons.pack(fill='x', pady=(1,5))
        def current_offset():
            _, _, baseline = selected_baseline()
            offset_var.set(str(self.current_tick - baseline))
        ttk.Button(buttons, text='再生位置をOffsetに反映', command=current_offset).pack(side='left', fill='x', expand=True)
        def preview_position():
            try:
                tick = selected_baseline()[2] + int(offset_var.get())
                if tick is None:
                    return
                if not 0 <= tick <= MAX_TICKS:
                    raise ValueError('プレビュー位置がFrame範囲外です。')
                self.seek(tick, reveal=True)
            except (ValueError, IndexError) as exc:
                messagebox.showerror('フレームを確認', str(exc), parent=dlg)
        ttk.Button(buttons, text='予定位置をプレビュー',
                   command=preview_position).pack(side='left', fill='x', expand=True, padx=(6,0))
        row('根拠状態', evidence_var, tuple(EVIDENCE_LABELS.values()))
        ttk.Checkbutton(container, text='Client書き出し承認', variable=approved_var).pack(anchor='w', pady=3)
        ttk.Label(container, text='根拠・メモ').pack(anchor='w')
        notes = tk.Text(container, height=3, bg=COLORS['alt'], fg=COLORS['text'],
                        insertbackground=COLORS['text'], wrap='word', relief='flat')
        notes.pack(fill='both', expand=True, pady=(2,4))
        notes.insert('1.0', marker.get('note', ''))
        def apply():
            try:
                pos, stage, baseline = selected_baseline()
                offset = int(offset_var.get())
                if baseline is not None and not 0 <= baseline + offset <= MAX_TICKS:
                    raise ValueError('解決後の時刻が有効なFrame範囲外です。')
                kind = next((key for key, label in EVENT_LABELS.items()
                             if label == kind_var.get()), None)
                evidence = next((key for key, label in EVIDENCE_LABELS.items()
                                 if label == evidence_var.get()), None)
                if kind is None or evidence is None:
                    raise ValueError('イベント種類と根拠状態を選択してください。')
                if len(name_var.get()) > 128 or len(voice_var.get()) > 128 or len(number_var.get()) > 16:
                    raise ValueError('表示名・Voice名・ダメージ数値の入力が長すぎます。')
                target = actors[actor_names.index(target_var.get())]['id'] if target_var.get() in actor_names else None
                new_when = {'anchor': 'stage_start' if anchor_var.get() == '開始' else 'stage_end',
                            'sequence_id': stage['sequence_id'], 'stage_id': stage['stage_id'],
                            'stage_index': stage['stage_index'], 'offset_ticks': offset}
                # Event-type-specific payloads must not leak when switching type.
                settings = {key: deepcopy(value) for key, value in marker.get('settings', {}).items()
                            if key not in ('preview_number', 'voice_identifier', 'motion')}
                if kind == 'reaction_motion':
                    settings['motion'] = reaction_var.get()
                if kind == 'damage_number':
                    settings['preview_number'] = number_var.get().strip()
                if kind in ('voice_request', 'se_request'):
                    settings['voice_identifier'] = voice_var.get().strip()
                change = (new_when != marker['when'] or kind != marker['type'] or
                          settings != marker.get('settings', {}) or target != marker.get('actor_id'))
                approval = approved_var.get() if not change else False
                target_role = ('attacker' if target == self._current_sequence().get('actor_id') else
                               next((a.get('role', 'defender') for a in actors if a['id'] == target),
                                    marker.get('target_role', 'attacker')))
                updated = dict(label=name_var.get(), type=kind, track=kind, actor_id=target,
                               target_role=target_role,
                               when=new_when, settings=settings, evidence_status=evidence,
                               approved=approval, note=notes.get('1.0','end-1c'))
                if any(marker.get(key) != value for key, value in updated.items()):
                    self.snapshot()
                    marker.update(updated)
                    self.marker_ids = {marker['id']}
                    self.changed()
                dlg.destroy()
                if baseline is not None:
                    self.seek(baseline + offset, reveal=True)
            except (ValueError, IndexError) as exc:
                messagebox.showerror('イベント設定', str(exc), parent=dlg)
        ttk.Button(container, text='変更を反映', style='Accent.TButton',
                   command=apply).pack(fill='x', pady=(4,0))
        dlg.bind('<Escape>', lambda _event: dlg.destroy())

    def add_quick_event_type(self):
        kind = next((key for key, label in EVENT_LABELS.items()
                     if label == self.quick_event_kind.get()), None)
        if kind:
            self.add_event_at_playhead(kind)

    def add_timing_selected_type(self):
        label = self.timing_new_kind_var.get()
        kind = next((key for key, value in EVENT_LABELS.items() if value == label), None)
        if kind is not None:
            self.add_timing_event(kind)

    def _event_default_target(self, kind: str, source_actor_id: str | None) -> str | None:
        """Use the opposing actor for preview-only reactions when one exists."""
        if kind in ('damage_number', 'reaction_motion') and source_actor_id:
            source = find_item(self.project['actors'], source_actor_id)
            if source is not None:
                target = next((a for a in self.project['actors']
                               if a['team'] != source['team']), None)
                if target:
                    return target['id']
        return source_actor_id

    def add_event_at_playhead(self, kind: str):
        """One-click authoring uses the actual playhead, not stale editor offset text."""
        if kind not in EVENT_TYPES:
            raise ValueError('未対応のイベント種類です。')
        intervals, _, _ = resolve_timeline(self.project)
        if not intervals:
            messagebox.showinfo('Motion Sequenceが必要です',
                                '素材を追加し、通常攻撃・特殊攻撃・自由編集のいずれかを設定してください。',
                                parent=self)
            return
        source = self.actor_id
        when = relative_when_for_tick(intervals, self.current_tick, source)
        stage = next((i for i in intervals if i['sequence_id'] == when['sequence_id']
                      and i['stage_id'] == when['stage_id']), None)
        if stage is None:
            return
        target_id = self._event_default_target(kind, stage['actor_id'])
        self.snapshot()
        marker = new_marker(self.project, self.current_tick, kind, target_id)
        marker['target_role'] = 'defender' if kind in ('damage_number', 'reaction_motion') else 'attacker'
        marker['when'] = when
        marker['label'] = EVENT_LABELS.get(kind, kind)
        if kind == 'damage_number':
            marker['settings']['preview_number'] = self.timing_damage_var.get().strip() or DEFAULT_PREVIEW_DAMAGE
        elif kind in ('voice_request', 'se_request'):
            marker['settings']['voice_identifier'] = self.timing_voice_var.get().strip()
        elif kind == 'reaction_motion':
            marker['settings']['motion'] = 'damage'
        self.marker_ids = {marker['id']}
        self.timing_tabs.select(1)
        self.changed()
        self.status_var.set(
            f'{EVENT_LABELS.get(kind, kind)}: {self.current_tick}fに追加。'
            f' {stage["motion"]}{"開始" if when["anchor"] == "stage_start" else "終了"}'
            f' {when["offset_ticks"]:+d}f（Motion相対）')

    def use_playhead_offset(self):
        """Recalculate offset for a chosen motion boundary without changing timing."""
        stage = self._timing_selected_stage()
        if stage is None:
            messagebox.showinfo('基準Motion', '先にSequenceを作成し、基準Motionを選択してください。', parent=self)
            return
        baseline = stage['start_tick'] if self.timing_anchor_var.get() == '開始' else stage['end_tick']
        if baseline is None:
            messagebox.showinfo('フレーム未確定', '素材を読み込むまでは現在フレームとの差を計算できません。\nOffsetを直接入力してください。', parent=self)
            return
        self.timing_offset_var.set(str(self.current_tick - baseline))

    def seek_to_offset_preview(self):
        try:
            stage = self._timing_selected_stage()
            if stage is None:
                raise ValueError('基準Motionを選択してください。')
            baseline = stage['start_tick'] if self.timing_anchor_var.get() == '開始' else stage['end_tick']
            if baseline is None:
                raise ValueError('素材未読込のため実Frameは未計算です。相対Offsetは編集できます。')
            tick = baseline + int(self.timing_offset_var.get())
            if not 0 <= tick <= MAX_TICKS:
                raise ValueError('計算後のフレームが範囲外です。')
            self.seek(tick, reveal=True)
        except ValueError as exc:
            messagebox.showerror('タイミングのプレビュー', str(exc), parent=self)

    def seek_selected_stage(self, _event=None):
        seq = self._current_sequence()
        ix = self._selected_stage_index()
        if seq is None or ix is None:
            return
        intervals, _, _ = resolve_timeline(self.project)
        stage = next((x for x in intervals if x['sequence_id'] == seq['id']
                      and x['stage_id'] == seq['stage_ids'][ix]), None)
        if stage:
            self.inspection_override = False
            self.seek(stage['start_tick'], reveal=True)

    def seek_selected_event(self, _event=None):
        selection = self.timing_event_tree.selection()
        if not selection:
            return
        _, markers, _ = resolve_timeline(self.project)
        marker = next((x for x in markers if x['id'] == selection[0]), None)
        if marker:
            self.seek(marker['tick'], reveal=True)

    def _current_sequence(self):
        # Active sequence is a derived preview, not owned by the selected Actor.
        return self.project.get('sequences', [None])[0] if self.project.get('sequences') else None

    def _selected_stage_index(self):
        selection = self.seq_stage_tree.selection()
        if not selection:
            return None
        seq = self._current_sequence()
        if not seq:
            return None
        return next((i for i, sid in enumerate(seq.get('stage_ids', [])) if sid == selection[0]), None)

    def refresh_sequence_editor(self):
        if not hasattr(self, 'seq_stage_tree'):
            return
        seq = self._current_sequence()
        selected = self.seq_stage_tree.selection()
        sid = selected[0] if selected else None
        self._sequence_syncing = True
        try:
            self.seq_stage_tree.delete(*self.seq_stage_tree.get_children())
            actor = find_item(self.project['actors'], self.actor_id)
            motions = (self.project['assets'][actor['source_ref']]['armatures'].get(actor['armature_name'], {})
                       if actor and actor['source_ref'] in self.project['assets'] else {})
            self.seq_motion_combo.configure(values=list(motions) if motions else list(MOTIONS))
            if motions and self.seq_motion_var.get() not in motions:
                self.seq_motion_var.set(next(iter(motions)))
            if not seq:
                self.seq_editor_summary.set('上部からSequenceを設定してください。')
                return
            intervals, _, _ = resolve_timeline(self.project)
            intervals = [i for i in intervals if i['sequence_id'] == seq['id']]
            if not intervals:
                intervals = [dict(sequence_id=seq['id'], actor_id=seq.get('actor_id'),
                                  stage_index=i, stage_id=sid, motion=seq['stages'][i],
                                  start_tick=None, end_tick=None,
                                  wait_after_ticks=seq['wait_after_ticks'][i],
                                  movement_target=None, movement_ticks=0)
                             for i, sid in enumerate(seq['stage_ids'])]
            for stage in intervals:
                ix = stage['stage_index']
                self.seq_stage_tree.insert('', 'end', iid=seq['stage_ids'][ix],
                                           values=(ix+1, stage['motion'],
                                                   (stage['end_tick']-stage['start_tick']) if stage['end_tick'] is not None else '素材未指定',
                                                   (str(stage.get('movement_ticks', 0))+'f' if stage.get('movement_target') else '—'),
                                                   stage['wait_after_ticks'] if ix < len(seq['stages'])-1 else '—',
                                                   stage['start_tick'] if stage['start_tick'] is not None else '—'))
            if sid and self.seq_stage_tree.exists(sid):
                self.seq_stage_tree.selection_set(sid)
            elif intervals:
                self.seq_stage_tree.selection_set(seq['stage_ids'][0])
            count = len(seq['stages'])
            wait_total = sum(seq.get('wait_after_ticks', []))
            move_total = sum(i.get('movement_ticks', 0) for i in intervals)
            length = intervals[-1].get('next_start_tick', 0) - seq['start_tick'] if intervals else 0
            action = '自由編集' if seq['action']==CUSTOM_ACTION else '通常攻撃' if seq['action']=='normal_attack' else '特殊攻撃'
            self.seq_editor_summary.set(f'{action} / {count} Motion / 移動 {move_total}f + 待機 {wait_total}f / 全体 {length}f')
        finally:
            self._sequence_syncing = False
        self._on_sequence_stage_selected()
        self._set_sequence_button_states()

    def _set_sequence_button_states(self):
        seq = self._current_sequence()
        ix = self._selected_stage_index()
        editable = bool(seq and seq['action'] == CUSTOM_ACTION)
        count = len(seq['stages']) if seq else 0
        states = ((self.seq_add_button, editable),
                  (self.seq_change_button, editable and ix is not None),
                  (self.seq_up_button, editable and ix is not None and ix > 0),
                  (self.seq_down_button, editable and ix is not None and ix < count - 1),
                  (self.seq_delete_button, editable and ix is not None and count > 1),
                  (self.seq_convert_button, bool(seq and not editable)),
                  (self.seq_wait_button, bool(seq and ix is not None and ix < count - 1)),
                  (self.seq_wait_spin, bool(seq and ix is not None and ix < count - 1)),
                  (self.movement_button, bool(seq and ix is not None and ix < count - 1)),
                  (self.movement_button_top, bool(seq and ix is not None and ix < count - 1)))
        for widget, enabled in states:
            widget.configure(state='normal' if enabled else 'disabled')

    def _on_sequence_stage_selected(self, _event=None):
        if self._sequence_syncing:
            return
        ix = self._selected_stage_index()
        seq = self._current_sequence()
        if ix is None or not seq:
            self._set_sequence_button_states()
            return
        self._selected_stage_id = seq['stage_ids'][ix]
        self.seq_motion_var.set(seq['stages'][ix])
        self.seq_wait_var.set(str(seq['wait_after_ticks'][ix]))
        move = seq.get('movement_after', [None]*len(seq['stages']))[ix]
        if move:
            self.movement_summary_var.set(f'移動先 ({move["target"][0]:g}, {move["target"][1]:g})px / {move["speed_px_per_tick"]:g}px/f / {"開始と同時" if move.get("start_on")=="motion_start" else "終了後"}')
        else:
            self.movement_summary_var.set('移動なし：Motion終了後に待機時間を適用')
        for j, stage in enumerate(self.timing_stage_keys):
            if stage['sequence_id']==seq['id'] and stage['stage_id']==seq['stage_ids'][ix]:
                self.timing_stage_combo.current(j)
                self._update_timing_preview()
                break
        self._set_sequence_button_states()
        self.draw_timeline()

    def _editable_sequence(self):
        seq = self._current_sequence()
        if not seq:
            messagebox.showinfo('Sequence', 'まずMotion Sequenceを作成してください。', parent=self)
            return None
        if seq['action'] != CUSTOM_ACTION:
            messagebox.showinfo('Motion順序', '確定済み攻撃の順序は固定です。順序を変更する場合は「自由編集へ切替」を押してください。', parent=self)
            return None
        return seq

    def convert_sequence_to_custom(self):
        seq = self._current_sequence()
        if not seq or seq['action'] == CUSTOM_ACTION:
            return
        if not messagebox.askyesno('自由編集へ切替', '通常/特殊攻撃Presetから独立した表示用Sequenceに切り替えます。\n'
                                     'ゲーム内の攻撃順序を変更するものではありません。よろしいですか？', parent=self):
            return
        self.snapshot()
        seq['action'] = CUSTOM_ACTION
        seq['approved'] = False
        self.changed()

    def insert_selected_motion(self):
        seq = self._editable_sequence()
        if not seq:
            return
        motion = self.seq_motion_var.get()
        try:
            self.snapshot()
            insert_stage(self.project, seq['id'], motion)
            self.changed()
            self.seq_stage_tree.selection_set(seq['stage_ids'][-1])
        except ValueError as exc:
            if self.history and self.history[-1] == self.project:
                self.history.pop()
            messagebox.showerror('Motion追加', str(exc), parent=self)

    def change_selected_motion(self):
        seq = self._editable_sequence()
        ix = self._selected_stage_index()
        if seq is None or ix is None:
            return
        motion = self.seq_motion_var.get()
        if motion not in MOTIONS or (seq.get('actor_id') and not motion_info(self.project, seq['actor_id'], motion)):
            messagebox.showerror('Motion変更', '素材に存在するMotionを選択してください。', parent=self)
            return
        self.snapshot()
        seq['stages'][ix] = motion
        seq.get('loop_ends', {}).pop(str(ix), None)
        seq['approved'] = False
        self.changed()

    def move_selected_stage(self, direction):
        seq = self._editable_sequence()
        ix = self._selected_stage_index()
        if seq is None or ix is None or not 0 <= ix + direction < len(seq['stages']):
            return
        sid = seq['stage_ids'][ix]
        self.snapshot()
        reorder_stage(self.project, seq['id'], ix, ix + direction)
        self.changed()
        self.seq_stage_tree.selection_set(sid)
        self.seq_stage_tree.see(sid)

    def delete_selected_stage(self):
        seq = self._editable_sequence()
        ix = self._selected_stage_index()
        if seq is None or ix is None:
            return
        try:
            # Check references before storing undo state.
            sid = seq['stage_ids'][ix]
            if any(m.get('when', {}).get('stage_id') == sid for m in self.project['markers']):
                raise ValueError('このMotionを基準にするイベントがあります。基準Motionを変更してから削除してください。')
            self.snapshot()
            remove_stage(self.project, seq['id'], ix)
            self.changed()
        except ValueError as exc:
            messagebox.showerror('Motion削除', str(exc), parent=self)

    def edit_stage_movement(self):
        seq = self._current_sequence()
        index = self._selected_stage_index()
        if seq is None or index is None or index >= len(seq['stages']) - 1:
            messagebox.showinfo('移動設定', '次のMotionがある段階を選択してください。', parent=self)
            return
        current = seq.get('movement_after', [None]*len(seq['stages']))[index]
        actor = find_item(self.project['actors'], seq.get('actor_id', ''))
        source = actor_world_at_tick(self.project, actor['id'], self.current_tick) if actor else [0.0, 0.0]
        x_var = tk.StringVar(value=str(current['target'][0] if current else round(source[0], 1)))
        y_var = tk.StringVar(value=str(current['target'][1] if current else round(source[1], 1)))
        speed_var = tk.StringVar(value=str(current['speed_px_per_tick'] if current else 4.0))
        start_var = tk.StringVar(value='Motion開始と同時' if current and current.get('start_on') == 'motion_start' else 'Motion終了後')
        dialog = tk.Toplevel(self)
        dialog.title('次のMotionへの移動条件')
        dialog.geometry('450x355')
        dialog.transient(self)
        dialog.configure(bg=COLORS['panel'])
        body = ttk.Frame(dialog, padding=14)
        body.pack(fill='both', expand=True)
        ttk.Label(body, text=f'{seq["stages"][index]} → 移動完了 → {seq["stages"][index+1]}',
                  font=('Segoe UI', 11, 'bold')).pack(anchor='w', pady=(0,12))
        for label, variable in [('移動先 X（画面px）', x_var), ('移動先 Y（画面px）', y_var),
                                ('移動速度（px/frame）', speed_var)]:
            line = ttk.Frame(body)
            line.pack(fill='x', pady=3)
            ttk.Label(line, text=label, width=24).pack(side='left')
            ttk.Entry(line, textvariable=variable, width=12).pack(side='left', fill='x', expand=True)
        line = ttk.Frame(body)
        line.pack(fill='x', pady=3)
        ttk.Label(line, text='移動開始条件', width=24).pack(side='left')
        ttk.Combobox(line, textvariable=start_var, state='readonly', width=19,
                     values=('Motion開始と同時', 'Motion終了後')).pack(side='left')
        ttk.Label(body, text='Motion再生と移動の双方が終了した時点で待機時間を適用します。\n'
                               '元Motion長や移動距離に応じて次の開始Frameが変わります。',
                  foreground=COLORS['muted'], wraplength=425).pack(anchor='w', pady=9)
        def pick():
            self.move_dialog_vars = (x_var, y_var)
            self.pick_movement_target = True
            dialog.lift()
            self.status_var.set('プレビューで移動先をクリックし、このダイアログで確定してください。')
        ttk.Button(body, text='プレビューをクリックして移動先を指定', command=pick).pack(fill='x', pady=3)
        controls = ttk.Frame(body)
        controls.pack(fill='x', pady=(8,0))
        def complete(enabled):
            try:
                move = ({'target':[float(x_var.get()), float(y_var.get())],
                         'speed_px_per_tick':float(speed_var.get()),
                         'start_on':'motion_start' if start_var.get()=='Motion開始と同時' else 'motion_end'} if enabled else None)
                # Validate before recording undo and dirty state.
                from .core import valid_movement
                if not valid_movement(move):
                    raise ValueError('移動先X/Yは有限数、速度は0より大きい数値を指定してください。')
                self.snapshot()
                set_stage_movement(seq, index, move)
                self.pick_movement_target = False
                self.move_dialog_vars = None
                dialog.destroy()
                self.changed()
            except (ValueError, OverflowError) as exc:
                messagebox.showerror('移動設定', str(exc), parent=dialog)
        ttk.Button(controls, text='移動なし', command=lambda: complete(False)).pack(side='left')
        ttk.Button(controls, text='移動を確定', style='Accent.TButton',
                   command=lambda: complete(True)).pack(side='right')
        def close():
            self.pick_movement_target = False
            self.move_dialog_vars = None
            dialog.destroy()
        dialog.protocol('WM_DELETE_WINDOW', close)

    def apply_stage_wait(self):
        seq = self._current_sequence()
        ix = self._selected_stage_index()
        if not seq or ix is None:
            return
        try:
            ticks = int(self.seq_wait_var.get())
            if not 0 <= ticks <= MAX_TICKS or ix >= len(seq['stages'])-1:
                raise ValueError('待機フレームは最後以外のMotionに0以上の整数で設定します。')
            self.snapshot()
            set_stage_wait(seq, ix, ticks)
            self.changed()
        except ValueError as exc:
            messagebox.showerror('待機時間', str(exc), parent=self)

    def _timing_selected_stage(self):
        value = self.timing_stage_var.get()
        index = self.timing_stage_combo.current()
        return self.timing_stage_keys[index] if 0 <= index < len(self.timing_stage_keys) and value else None

    def _on_timing_stage_selected(self, _event=None):
        stage = self._timing_selected_stage()
        self._selected_stage_id = stage['stage_id'] if stage else None
        self._update_timing_preview()
        self.draw_timeline()

    def _update_timing_preview(self):
        if not hasattr(self, 'timing_preview_var'):
            return
        info = self._timing_selected_stage()
        if info is None:
            self._playhead_target = None
            self.timing_preview_var.set('先にSequenceを配置してください')
            return
        try:
            offset = int(self.timing_offset_var.get())
            baseline = info['start_tick'] if self.timing_anchor_var.get() == '開始' else info['end_tick']
            if baseline is None:
                self._playhead_target = None
                self.timing_preview_var.set(f'{info["motion"]} {self.timing_anchor_var.get()} {offset:+d}f（素材を読み込むと実時刻を表示）')
                return
            resolved = baseline + offset
            self._playhead_target = resolved if 0 <= resolved <= MAX_TICKS else None
            self.timing_preview_var.set(f'基準 {baseline}f  {offset:+d}f  →  {resolved}f')
            self.draw_timeline()
        except ValueError:
            self._playhead_target = None
            self.timing_preview_var.set('Offsetには整数フレームを指定してください')

    def refresh_timing_editor(self):
        if not hasattr(self, 'timing_event_tree'):
            return
        selected_stage = self._timing_selected_stage()
        stage_key = (selected_stage['sequence_id'], selected_stage['stage_id']) if selected_stage else None
        intervals, markers, _ = resolve_timeline(self.project)
        seq = self._current_sequence()
        if not intervals and seq:
            intervals = [dict(sequence_id=seq['id'], actor_id=seq.get('actor_id'),
                              stage_index=i, stage_id=sid, motion=seq['stages'][i],
                              start_tick=None, end_tick=None)
                         for i, sid in enumerate(seq['stage_ids'])]
        self.timing_stage_keys = intervals
        names = []
        for item in intervals:
            actor = find_item(self.project['actors'], item['actor_id'])
            name = actor.get('label', 'Actor') if actor else 'Actor'
            clock = (f'{item["start_tick"]}–{item["end_tick"]}f'
                     if item['start_tick'] is not None else '素材未指定')
            names.append(f'{name[:9]} : {item["motion"]} [{clock}]')
        self.timing_stage_combo.configure(values=names)
        if names:
            wanted = next((j for j, stage in enumerate(intervals)
                           if (stage['sequence_id'], stage['stage_id']) == stage_key), None)
            self.timing_stage_combo.current(wanted if wanted is not None else (1 if len(names)>1 else 0))
        else:
            self.timing_stage_var.set('')
        self._timing_syncing = True
        try:
            for node in self.timing_event_tree.get_children():
                self.timing_event_tree.delete(node)
            if not markers and not self.project.get('actors'):
                markers = [{'tick': None, 'id': m['id'], 'marker': m}
                           for m in self.project['markers']]
            for item in sorted(markers, key=lambda x: (x['tick'] is None, x['tick'] or 0, x['id'])):
                m = item['marker']
                when = m['when']
                stage = next((i for i in intervals if i['sequence_id']==when.get('sequence_id')
                              and i['stage_id']==when.get('stage_id')), None)
                base = stage['motion'] + ('開始' if when.get('anchor')=='stage_start' else '終了') if stage else '未解決'
                offset = f'{when["offset_ticks"]:+d}f' if stage else '—'
                self.timing_event_tree.insert('', 'end', iid=m['id'],
                    values=(EVENT_LABELS.get(m['type'], m['type']), base, offset,
                            f'{item["tick"]}f' if item['tick'] is not None else '素材未指定'))
                if m['id'] in self.marker_ids:
                    self.timing_event_tree.selection_set(m['id'])
                    self.timing_event_tree.see(m['id'])
        finally:
            self._timing_syncing = False
        self._update_timing_preview()
        if self.marker_ids:
            self._sync_selected_timing_fields()

    def _sync_selected_timing_fields(self):
        m = next((m for m in self.project['markers'] if m['id'] in self.marker_ids), None)
        if m is None:
            return
        when = m['when']
        if when.get('anchor') in ('stage_start', 'stage_end'):
            self.timing_anchor_var.set('開始' if when['anchor'] == 'stage_start' else '終了')
            self.timing_offset_var.set(str(when['offset_ticks']))
            for i, stage in enumerate(self.timing_stage_keys):
                if (stage['sequence_id'], stage['stage_id']) == (when['sequence_id'], when.get('stage_id')):
                    self.timing_stage_combo.current(i)
                    break
        else:
            self.timing_preview_var.set('旧形式イベントです。基準MotionとOffsetを指定して反映してください。')
        self.timing_damage_var.set(str(m.get('settings', {}).get('preview_number', DEFAULT_PREVIEW_DAMAGE)))
        self.timing_voice_var.set(str(m.get('settings', {}).get('voice_identifier', '')))
        self._update_timing_preview()

    def _on_timing_event_selected(self, _event=None):
        if self._timing_syncing:
            return
        selection = self.timing_event_tree.selection()
        if not selection:
            return
        self.marker_ids = set(selection)
        self.update_properties()
        if len(selection) == 1:
            self._sync_selected_timing_fields()
            _, resolved, _ = resolve_timeline(self.project)
            selected_tick = next((x['tick'] for x in resolved if x['id'] == selection[0]), None)
            if selected_tick is not None:
                self.seek(selected_tick, reveal=True)
        self.draw_timeline()

    def add_timing_event(self, kind: str):
        if kind not in EVENT_TYPES:
            raise ValueError('未対応のイベント種類です')
        stage = self._timing_selected_stage()
        try:
            offset = int(self.timing_offset_var.get())
        except ValueError:
            messagebox.showerror('Offsetの入力', '整数フレームを入力してください。', parent=self)
            return
        if stage is None:
            messagebox.showwarning('基準Motion', '最初にMotion Sequenceを作成してください。', parent=self)
            return
        anchor = 'stage_start' if self.timing_anchor_var.get() == '開始' else 'stage_end'
        baseline = stage['start_tick'] if anchor == 'stage_start' else stage['end_tick']
        tick = baseline + offset if baseline is not None else None
        if tick is not None and not 0 <= tick <= MAX_TICKS:
            messagebox.showerror('タイミング', '計算後のフレームは0以上で指定してください。', parent=self)
            return
        target_id = self._event_default_target(kind, stage['actor_id'])
        self.snapshot()
        if tick is None:
            from .core import uid
            marker = dict(id=uid('marker'), type=kind, actor_id=target_id,
                          target_role='defender' if kind in ('damage_number', 'reaction_motion') else 'attacker',
                          track=kind, label=kind, when={}, evidence_status='unverified',
                          approved=False, note='', settings={})
            self.project['markers'].append(marker)
        else:
            marker = new_marker(self.project, tick, kind, target_id)
        marker['target_role'] = 'defender' if kind in ('damage_number', 'reaction_motion') else 'attacker'
        marker['label'] = EVENT_LABELS.get(kind, kind)
        marker['when'] = {'anchor': anchor, 'sequence_id': stage['sequence_id'],
                          'stage_index': stage['stage_index'], 'stage_id': stage['stage_id'], 'offset_ticks': offset}
        if kind == 'damage_number':
            marker['settings']['preview_number'] = self.timing_damage_var.get()
        elif kind in ('voice_request', 'se_request'):
            marker['settings']['voice_identifier'] = self.timing_voice_var.get().strip()
        elif kind == 'reaction_motion':
            marker['settings']['motion'] = 'damage'
        self.marker_ids = {marker['id']}
        self.changed()
        if tick is not None:
            self.seek(tick)

    def apply_timing_offset(self):
        if not self.marker_ids:
            messagebox.showinfo('イベント選択', 'イベント一覧から編集するイベントを選択してください。', parent=self)
            return
        stage = self._timing_selected_stage()
        if stage is None:
            messagebox.showwarning('基準Motion', '先に攻撃Sequenceを配置してください。', parent=self)
            return
        try:
            offset = int(self.timing_offset_var.get())
            anchor = 'stage_start' if self.timing_anchor_var.get() == '開始' else 'stage_end'
            baseline = stage['start_tick'] if anchor == 'stage_start' else stage['end_tick']
            tick = baseline + offset if baseline is not None else None
            if tick is not None and not 0 <= tick <= MAX_TICKS:
                raise ValueError('計算後のフレームが範囲外です。')
        except ValueError as exc:
            messagebox.showerror('Offset設定', str(exc), parent=self)
            return
        updated_when = {'anchor': anchor, 'sequence_id': stage['sequence_id'],
                        'stage_index': stage['stage_index'], 'stage_id': stage['stage_id'], 'offset_ticks': offset}
        changed_markers = [m for m in self.project['markers']
                           if m['id'] in self.marker_ids and m.get('when') != updated_when]
        if not changed_markers:
            if tick is not None:
                self.seek(tick, reveal=True)
            return
        self.snapshot()
        for marker in changed_markers:
            marker['when'] = dict(updated_when)
            marker['approved'] = False
        self.changed()
        if tick is not None:
            self.seek(tick, reveal=True)

    def nudge_timing_marker(self, delta: int):
        if not self.marker_ids:
            return
        _, resolved, _ = resolve_timeline(self.project)
        tick_map = {item['id']: item['tick'] for item in resolved}
        if tick_map and not all(0 <= tick_map.get(mid, -1) + delta <= MAX_TICKS for mid in self.marker_ids):
            return
        self.snapshot()
        for marker in self.project['markers']:
            if marker['id'] not in self.marker_ids:
                continue
            when = marker['when']
            when['offset_ticks'] += delta
            marker['approved'] = False
        new_tick = tick_map.get(next(iter(self.marker_ids)))
        self.changed()
        if new_tick is not None:
            self.seek(new_tick + delta)

    def apply_event_details(self):
        selected = [m for m in self.project['markers'] if m['id'] in self.marker_ids]
        if not selected:
            return
        preview_number = self.timing_damage_var.get().strip()
        voice_name = self.timing_voice_var.get().strip()
        if len(preview_number) > 16 or len(voice_name) > 128:
            messagebox.showerror('表示内容', '数値は16文字以内、Voice名は128文字以内です。', parent=self)
            return
        self.snapshot()
        for marker in selected:
            settings = marker.setdefault('settings', {})
            if marker['type'] == 'damage_number':
                settings['preview_number'] = preview_number
            if marker['type'] in ('voice_request', 'se_request'):
                settings['voice_identifier'] = voice_name
            marker['approved'] = False
        self.changed()

    def show_gpu_diagnostics(self):
        preview = self.animation_preview
        if preview.active_backend == 'gpu':
            text = '現在GPUで描画しています。\nModernGL / OpenGL 3.3の実GPUレンダラーが有効です。'
        elif preview.gpu_error:
            text = ('GPU描画を開始できなかったため、CPU描画へ自動的に切り替えました。\n\n'
                    f'原因: {preview.gpu_error}\n\n'
                    'ModernGL、OpenGL 3.3対応ドライバーを確認してください。'
                    ' 再試行する場合は「描画方式」をcpuからgpuに切り替えてください。')
        else:
            text = ('現在の描画方式: ' + ('GPU優先' if preview.requested_backend == 'gpu' else 'CPU指定')
                    + '\nキャラクター素材の読み込み・描画後にGPUの可否を確定します。')
        messagebox.showinfo('GPU動作診断', text, parent=self)

    def change_render_backend(self):
        if not hasattr(self, 'animation_preview'):
            return
        self.animation_preview.set_backend(self.render_backend.get())
        self.draw_stage()

    def _property(self, parent, name, variable, kind='entry', options=None):
        row = ttk.Frame(parent)
        row.pack(fill='x', pady=3)
        ttk.Label(row, text=name, width=18).pack(side='left')
        if kind == 'label':
            ttk.Label(row, textvariable=variable, foreground=COLORS['muted']).pack(side='left')
        elif kind == 'combo':
            ttk.Combobox(row, textvariable=variable, values=options, state='readonly', width=16).pack(side='left', fill='x', expand=True)
        else:
            ttk.Entry(row, textvariable=variable, width=16).pack(side='left', fill='x', expand=True)

    def _bind_shortcuts(self):
        """Bind document shortcuts only when focus is outside editable text controls."""
        shortcuts = (
            ('<Control-s>', self.save_document), ('<Control-z>', self.undo),
            ('<Control-y>', self.redo), ('<Control-d>', self.duplicate_marker),
            ('<Delete>', self.remove_marker), ('<space>', self.toggle_play),
            ('<Left>', lambda: self.step(-1)), ('<Right>', lambda: self.step(1)),
            ('<Shift-Left>', lambda: self.step(-10)), ('<Shift-Right>', lambda: self.step(10)),
            ('<Home>', lambda: self.seek(0, reveal=True)),
            ('<End>', lambda: self.seek(self.max_tick(), reveal=True)),
            ('<KeyPress-m>', self.add_annotation), ('<KeyPress-f>', self.fit_stage),
            ('<plus>', lambda: self.zoom_timeline(1.25)),
            ('<minus>', lambda: self.zoom_timeline(0.8)),
            ('<KeyPress-bracketleft>', lambda: self.seek_marker(-1)),
            ('<KeyPress-bracketright>', lambda: self.seek_marker(1)),
            ('<Escape>', self._cancel_selection),
        )
        for pattern, action in shortcuts:
            def handler(event, callback=action):
                if self._typing(event):
                    return None
                callback()
                return 'break'
            self.bind_all(pattern, handler)

    @staticmethod
    def _typing(event):
        return isinstance(event.widget, (tk.Entry, tk.Text, ttk.Entry, ttk.Combobox,
                                         tk.Spinbox, ttk.Spinbox))

    def snapshot(self):
        if self.is_applying:
            return
        self.history.append(deepcopy(self.project))
        if len(self.history) > MAX_UNDO:
            self.history.pop(0)
        self.future.clear()

    def changed(self):
        commit_preview(self.project)
        self.dirty = True
        self.refresh_all()
        if self.autosave_job:
            self.after_cancel(self.autosave_job)
        self.autosave_job = self.after(AUTOSAVE_DELAY_MS, self._autosave)

    def undo(self):
        if self.history:
            self.future.append(deepcopy(self.project))
            self.project = self.history.pop()
            self._update_scope_indicators()
            self.dirty = True
            self.refresh_all()
            self._autosave()

    def redo(self):
        if self.future:
            self.history.append(deepcopy(self.project))
            self.project = self.future.pop()
            self._update_scope_indicators()
            self.dirty = True
            self.refresh_all()
            self._autosave()

    def _autosave(self):
        self.autosave_job = None
        try:
            candidate = deepcopy(self.project)
            candidate['editor']['session_path'] = str(self.project_path) if self.project_path else ''
            atomic_json_save(project_for_storage(candidate), self.recovery_path)
        except Exception as exc:
            self.status_var.set(f'自動保存に失敗しました: {exc}')

    def _try_recovery(self):
        if not self.recovery_path.exists():
            return
        try:
            candidate = safe_json_load(self.recovery_path)
            if candidate.get('schema_version') != 1 or candidate.get('kind') != 'battle_motion_timing_project':
                raise ValueError('schema_version 1のプロジェクトではありません。')
        except Exception as exc:
            messagebox.showwarning('復旧データの読み込み', f'自動保存ファイルが破損しています。\n{exc}\n元のプロジェクトは変更していません。')
            return
        if messagebox.askyesno('自動保存から復旧', '前回の編集中データがあります。\n\n復旧して開きますか？\n（いいえを選ぶと元ファイルから開き直せます）'):
            if 'base_presets' not in candidate:
                if not messagebox.askyesno('旧版の復旧データ', '旧形式のActor別Sequenceです。共通Presetへ変換して復旧しますか？', parent=self):
                    return
                migrate_legacy_project(candidate)
            self.project = candidate
            ensure_library(self.project)
            active = self.project['editor']
            activate_preview(self.project, active['preset_key'], active['character_id']
                             if active.get('edit_scope') == 'override' else None)
            self._update_scope_indicators()
            self.project_path = Path(candidate.get('editor', {}).get('session_path')) if candidate.get('editor', {}).get('session_path') else None
            self.history.clear()
            self.future.clear()
            self.dirty = True
            self.refresh_all()
        else:
            # Retain the recovery copy until the user intentionally starts editing/saves.
            self.status_var.set('前回の自動保存データを保管中です。')

    def _confirm_discard(self):
        if not self.dirty:
            return True
        answer = messagebox.askyesnocancel('変更が保存されていません', '編集中の変更を保存してから続けますか？')
        if answer is None:
            return False
        if answer:
            return bool(self.save_document())
        return True

    def new_document(self):
        if not self._confirm_discard():
            return
        self.pause()
        self.project = new_project()
        activate_preview(self.project, 'normal_attack')
        self._update_scope_indicators()
        self.project_path = None
        self.actor_id = None
        self.marker_ids.clear()
        self.history.clear()
        self.future.clear()
        self.current_tick = 0
        self.inspection_motion = None
        self.inspection_override = False
        self._selected_stage_id = None
        self._playhead_target = None
        self.animation_preview.clear()
        self.dirty = False
        self.refresh_all()

    def open_document(self):
        if not self._confirm_discard():
            return
        path = filedialog.askopenfilename(title='調整プロジェクトを開く', filetypes=[('調整プロジェクト', '*.json'), ('すべて', '*.*')])
        if not path:
            return
        try:
            project = safe_json_load(Path(path))
            if project.get('schema_version') != 1 or project.get('kind') != 'battle_motion_timing_project':
                raise ValueError('非対応のプロジェクト形式です。')
            notes = []
            if 'base_presets' not in project:
                if not messagebox.askyesno('旧版プロジェクトの変換確認',
                    'このファイルにはActor別Sequenceがあります。\n'
                    '演出種類ごとの先頭Sequenceを共通設定へ変換し、他のSequenceは\n'
                    '一時的なlegacy_ IDの個別設定として保護します。\n'
                    '実際のCharacter IDとの対応付けが必要です。\n'
                    '元のファイルは手動保存するまで変更しません。続行しますか？', parent=self):
                    return
                notes = migrate_legacy_project(project)
            else:
                ensure_library(project)
            issues = validate_project(project)
            if any(i.code in ('SCHEMA_VERSION','TIMEBASE','DATA_SHAPE') for i in issues):
                raise ValueError('\n'.join(i.message_ja for i in issues))
            self.project = project
            ensure_library(self.project)
            active = self.project['editor']
            activate_preview(self.project, active['preset_key'], active['character_id']
                             if active.get('edit_scope') == 'override' else None)
            self._update_scope_indicators()
            self.animation_preview.clear()
            self.inspection_override = False
            self.inspection_motion = None
            self._selected_stage_id = None
            self._playhead_target = None
            self.project_path = Path(path)
            self.project.setdefault('editor', {'zoom': 8.0, 'reference_path': '', 'snap': 1})
            self.pause()
            self.history.clear()
            self.future.clear()
            self.marker_ids.clear()
            self.actor_id = self.project['actors'][0]['id'] if self.project['actors'] else None
            self.dirty = bool(notes)
            self.refresh_all()
            if notes:
                messagebox.showinfo('形式の更新', '\n'.join(notes[:10]), parent=self)
            if issues:
                self.show_issues()
        except Exception as exc:
            messagebox.showerror('プロジェクト読み込み失敗', f'{path}\n\n{exc}\n\n元ファイルの形式・参照素材を確認してください。')

    def save_as(self):
        path = filedialog.asksaveasfilename(title='名前を付けて保存', defaultextension='.json',
                                            initialfile='project.bmtproj.json', filetypes=[('JSON', '*.json')])
        if path:
            return self._write_project(Path(path))
        return False

    def save_document(self):
        if self.project_path is None:
            return self.save_as()
        return self._write_project(self.project_path)

    def _write_project(self, path: Path):
        try:
            assert_distinct_output(path, self.project)
            if self.project_path is None and path.exists() and not messagebox.askyesno('上書き確認', '既存の調整プロジェクトを上書きしますか？'):
                return False
            commit_preview(self.project)
            atomic_json_save(project_for_storage(self.project), path)
            self.project_path = Path(path)
            self.dirty = False
            if self.autosave_job:
                self.after_cancel(self.autosave_job)
                self.autosave_job = None
            self.recovery_path.unlink(missing_ok=True)
            self.refresh_all()
            return True
        except Exception as exc:
            messagebox.showerror('保存失敗', f'{path}\n\n{exc}\n\n保存先のアクセス権と空き容量を確認してください。')
            return False

    def export_document(self):
        issues = [Issue('PRESET_VALIDATION', message) for message in validate_library(self.project, for_export=True)]
        errors = issues
        if errors:
            self.show_issues(for_export=True)
            messagebox.showwarning('書き出しは行いませんでした', f'書出しに必要な検証項目が{len(errors)}件未解決です。\n「問題を確認」を参照してください。')
            return
        if not messagebox.askyesno('Client用書出し', '確認済みの演出設定をClient連携用JSONとして作成します。\nプロジェクトの保存とは別操作です。続けますか？'):
            return
        path = filedialog.asksaveasfilename(title='検証済み設定を書き出す', defaultextension='.json',
                                            initialfile='battle_motion_timing.json', filetypes=[('JSON', '*.json')])
        if not path:
            return
        path = Path(path)
        try:
            assert_distinct_output(path, self.project, self.project_path)
            commit_preview(self.project)
            export = export_library(self.project)
            if path.exists():
                if not messagebox.askyesno('既存出力の更新確認', '同名ファイルが存在します。バックアップを作成してから更新しますか？'):
                    return
                backup = path.with_suffix(path.suffix + '.bak')
                version = 1
                while backup.exists():
                    backup = path.with_suffix(path.suffix + f'.bak.{version}')
                    version += 1
                assert_distinct_output(backup, self.project, self.project_path)
                shutil.copy2(path, backup)
            atomic_json_save(export, path)
            messagebox.showinfo('書出し完了', f'検証済み設定を保存しました。\n{path}\n\nClientへの自動適用はしていません。')
        except Exception as exc:
            messagebox.showerror('書出し失敗', f'{exc}\n既存の出力は可能な限り保持しています。')

    def open_demo(self):
        if not self._confirm_discard():
            return
        path = Path(__file__).resolve().parent.parent / 'examples' / 'synthetic.ExportJson'
        if not path.is_file():
            messagebox.showerror('合成デモ', f'Fixtureがありません: {path}')
            return
        self.pause()
        self.project = new_project()
        activate_preview(self.project, 'normal_attack')
        self._update_scope_indicators()
        self.animation_preview.clear()
        self.inspection_override = False
        self.inspection_motion = None
        self.project_path = None
        self.history.clear()
        self.future.clear()
        self.actor_id = None
        self.marker_ids.clear()
        self.current_tick = 0
        self._import_asset(path)
        if self.actor_id:
            activate_preview(self.project, 'normal_attack', preview_actor_id=self.actor_id)
            marker = new_marker(self.project, 18, 'hit_visual', self.actor_id)
            marker['note'] = '合成Fixtureの仮時刻であり原作値ではありません。'
            self.changed()
            self.fit_stage()

    def add_exportjson(self):
        path = filedialog.askopenfilename(title='ExportJson 1.xを選択', filetypes=[('Cocos ExportJson', '*.ExportJson *.json'), ('すべて', '*.*')])
        if not path:
            return
        self._import_asset(Path(path))

    def add_exportjson_with_root(self):
        path = filedialog.askopenfilename(title='ExportJsonを選択', filetypes=[('ExportJson', '*.ExportJson *.json'), ('すべて', '*.*')])
        if not path:
            return
        root = filedialog.askdirectory(title='素材Rootフォルダーを選択（指定先の配下だけ探索）', initialdir=str(Path(path).parent))
        if root:
            self._import_asset(Path(path), Path(root))

    def _import_asset(self, path: Path, root: Path | None = None):
        try:
            aid, asset, warnings = load_asset(path, root=root)
            self.snapshot()
            self.project['assets'][aid] = asset
            armature = next(iter(asset['armatures']))
            team = 'ally' if not self.project['actors'] else 'enemy'
            actor = new_actor(self.project, aid, armature, team=team, role='attacker' if team == 'ally' else 'defender')
            self.actor_id = actor['id']
            # Loading a sample Actor must never author a character-specific sequence.
            edit = self.project['editor']
            activate_preview(self.project, edit['preset_key'],
                             edit.get('character_id') if edit.get('edit_scope') == 'override' else None)
            self.changed()
            self.fit_stage()
            if warnings:
                messagebox.showwarning('素材の警告', '\n'.join(warnings[:8]) + '\n\n読み込みは継続できますが、書出し前に解決してください。')
        except Exception as exc:
            messagebox.showerror('素材を読み込めませんでした', f'{path}\n\n{exc}\n\nExportJson 1.xと依存素材を確認してください。')

    def diagnose_atlas(self):
        """Atlas-only frame/trim inspection; not a skeletal renderer."""
        selected = self.asset_list.curselection()
        aids = list(self.project['assets'])
        assets = ([self.project['assets'][aids[selected[0]]]] if selected and selected[0] < len(aids)
                  else list(self.project['assets'].values()))
        candidates = [Path(dep['local_path']) for asset in assets
                      for dep in asset.get('dependencies', []) if dep['type'] == 'plist_atlas']
        if candidates:
            path = candidates[0]
        else:
            chosen = filedialog.askopenfilename(title='アトラスplistを選択',filetypes=[('plist', '*.plist'),('すべて','*.*')])
            if not chosen:
                return
            path = Path(chosen)
        try:
            data = read_plist(path)
            if classify_plist(data) != 'atlas':
                raise ValueError('このplistはアトラスFrame一覧を含みません。')
            names = list(data['frames'])
            window = tk.Toplevel(self)
            window.title(f'アトラス診断 / {path.name}（原作Poseではありません）')
            window.geometry('720x510')
            outer = ttk.Frame(window, padding=10)
            outer.pack(fill='both', expand=True)
            ttk.Label(outer, text=f'{path.name} / {len(names)} Frame （静止画像・trim復元の簡易診断）',
                      foreground=COLORS['amber']).pack(anchor='w', pady=(0,8))
            pane = ttk.Panedwindow(outer, orient='horizontal')
            pane.pack(fill='both',expand=True)
            listing = tk.Listbox(pane, bg=COLORS['alt'], fg=COLORS['text'],
                                 selectbackground='#246f98', selectforeground='#ffffff', width=34, exportselection=False)
            pane.add(listing,weight=2)
            canvas = tk.Canvas(pane, bg='#152238', highlightthickness=0)
            pane.add(canvas,weight=3)
            for name in names:
                listing.insert('end', name)
            holder = {'image':None}
            def select(_=None):
                ix=listing.curselection()
                if not ix:
                    return
                name=names[ix[0]]
                canvas.delete('all')
                try:
                    img=extract_diagnostic_sprite(path,name)
                    img.thumbnail((350,350))
                    holder['image']=ImageTk.PhotoImage(img)
                    canvas.create_image(195,210,image=holder['image'])
                    canvas.create_text(12,14,anchor='nw',text=f'{name} / {img.width}×{img.height}px',
                                       fill=COLORS['text'])
                except Exception as exc:
                    canvas.create_text(14,24,anchor='nw',width=320,
                                       text=f'Frame診断に失敗: {exc}',fill=COLORS['red'])
            listing.bind('<<ListboxSelect>>',select)
            if names:
                listing.selection_set(0)
                select()
        except Exception as exc:
            messagebox.showerror('アトラス診断',f'{path}\n\n{exc}\n素材形式と依存PNGを確認してください。')

    def add_actor(self):
        if not self.project['assets']:
            self.add_exportjson()
            return
        assets = list(self.project['assets'].items())
        choices = [f'{asset["relative_path"]}  [{len(asset.get("armatures", {}))} Armature]'
                   for _, asset in assets]
        dlg = tk.Toplevel(self)
        dlg.title('Actorを追加')
        dlg.geometry('470x320')
        dlg.transient(self)
        dlg.grab_set()
        form = ttk.Frame(dlg, padding=18)
        form.pack(fill='both', expand=True)
        ttk.Label(form, text='素材・Armature・役割を選択してください。',
                  foreground=COLORS['muted']).pack(anchor='w', pady=(0,10))
        selected_asset = tk.StringVar(value=choices[-1])
        selected_armature = tk.StringVar()
        selected_team = tk.StringVar(value='敵' if any(a['team'] == 'ally' for a in self.project['actors']) else '味方')
        selected_role = tk.StringVar(value='被弾者' if selected_team.get() == '敵' else '攻撃者')
        def add_select(label, variable, values):
            ttk.Label(form, text=label).pack(anchor='w', pady=(4,1))
            widget = ttk.Combobox(form, textvariable=variable, values=values, state='readonly')
            widget.pack(fill='x')
            return widget
        selector = add_select('素材ファイル', selected_asset, choices)
        armature_selector = add_select('Armature', selected_armature, ())
        teams = ttk.Frame(form)
        teams.pack(fill='x', pady=8)
        ttk.Label(teams, text='陣営').pack(side='left')
        ttk.Combobox(teams, textvariable=selected_team, values=('味方','敵'),
                     state='readonly', width=8).pack(side='left', padx=5)
        ttk.Label(teams, text='表示上の役割').pack(side='left', padx=(10,2))
        ttk.Combobox(teams, textvariable=selected_role, values=('攻撃者','被弾者'),
                     state='readonly', width=10).pack(side='left', padx=5)
        def update_armatures(_event=None):
            idx = choices.index(selected_asset.get())
            values = list(assets[idx][1]['armatures'])
            armature_selector.configure(values=values)
            selected_armature.set(values[0] if values else '')
        selector.bind('<<ComboboxSelected>>', update_armatures)
        update_armatures()
        def confirm():
            idx = choices.index(selected_asset.get())
            aid, _ = assets[idx]
            armature = selected_armature.get()
            if armature not in self.project['assets'][aid]['armatures']:
                messagebox.showerror('Actor追加', 'Armatureを選択してください。', parent=dlg)
                return
            self.snapshot()
            actor = new_actor(self.project, aid, armature,
                              team='ally' if selected_team.get() == '味方' else 'enemy',
                              role='attacker' if selected_role.get() == '攻撃者' else 'defender')
            self.actor_id = actor['id']
            self.changed()
            self.fit_stage()
            dlg.destroy()
        ttk.Button(form, text='Actorを追加する', style='Accent.TButton',
                   command=confirm).pack(fill='x', pady=10)
        dlg.bind('<Escape>', lambda _event: dlg.destroy())
        selector.focus_set()

    def set_preview_actor(self):
        if not self.actor_id or not find_item(self.project['actors'], self.actor_id):
            messagebox.showinfo('プレビューActor', '再生するActorを選択してください。', parent=self)
            return
        commit_preview(self.project)
        self.project['editor']['preview_actor_id'] = self.actor_id
        active = self.project['editor']
        activate_preview(self.project, active['preset_key'], active.get('character_id')
                         if active.get('edit_scope') == 'override' else None,
                         preview_actor_id=self.actor_id)
        self.inspection_override = False
        self.inspection_motion = None
        self.seek(0)
        self.changed()

    def delete_actor(self):
        if not self.actor_id or not messagebox.askyesno('Actor削除',
                'このプレビューActorを削除しますか？\n共通Presetと個別設定は保持します。Ctrl+Zで戻せます。', parent=self):
            return
        commit_preview(self.project)
        self.snapshot()
        self.project['actors'] = [a for a in self.project['actors'] if a['id'] != self.actor_id]
        self.actor_id = self.project['actors'][0]['id'] if self.project['actors'] else None
        if self.project['editor'].get('preview_actor_id') not in {a['id'] for a in self.project['actors']}:
            self.project['editor']['preview_actor_id'] = ''
        edit = self.project['editor']
        activate_preview(self.project, edit['preset_key'], edit.get('character_id')
                         if edit.get('edit_scope') == 'override' else None)
        self.marker_ids.clear()
        self.changed()

    def relink_asset(self):
        if not self.project['assets']:
            return
        ids = list(self.project['assets'])
        index = self.asset_list.curselection()
        aid = ids[index[0]] if index and index[0] < len(ids) else ids[0]
        old = self.project['assets'][aid]
        path = filedialog.askopenfilename(title='再指定するExportJsonを選択', filetypes=[('ExportJson', '*.ExportJson *.json'), ('すべて', '*.*')])
        if not path:
            return
        try:
            _, candidate, warnings = load_asset(Path(path))
            if candidate['sha256'] != old['sha256']:
                if not messagebox.askyesno('素材差分の確認', '再指定先のSHA-256は元素材と異なります。\n関連Sequenceの採用状態を解除して差し替えますか？'):
                    return
            self.snapshot()
            self.project['assets'][aid] = candidate
            self.animation_preview.clear()
            for seq in self.project['sequences']:
                if (actor := find_item(self.project['actors'], seq['actor_id'])) and actor['source_ref'] == aid:
                    seq['approved'] = False
            self.changed()
            if warnings:
                messagebox.showwarning('依存素材の確認', '\n'.join(warnings[:8]))
        except Exception as exc:
            messagebox.showerror('再指定失敗', f'{exc}\n別素材への自動置換はしていません。')

    def add_template(self, action):
        # Selection only: the common preset is defined once for all characters.
        key = action if action in self.project.get('base_presets', {}) else None
        if key is None:
            key = 'custom_sequence'
            if key not in self.project['base_presets']:
                self.snapshot()
                add_preset(self.project, key)
                self.project['base_presets'][key]['action'] = CUSTOM_ACTION
                self.dirty = True
        self._switch_active_preset(key, self.project['editor'].get('character_id')
                                   if self.project['editor'].get('edit_scope') == 'override' else None)


    def apply_actor_screen_position(self):
        actor = find_item(self.project['actors'], self.actor_id)
        if actor is None:
            return
        try:
            target = [float(self.actor_screen_x_var.get()), float(self.actor_screen_y_var.get())]
            if not all(math.isfinite(v) and abs(v) <= 100000 for v in target):
                raise ValueError('画面座標は有限のX/Y px値で入力してください。')
            current = stage_world_position(self.project['stage_layout'], actor)
            delta = [target[0] - current[0], target[1] - current[1]]
            if max(abs(v) for v in delta) < 1e-9:
                return
            self.snapshot()
            actor['offset'] = [actor['offset'][0] + delta[0], actor['offset'][1] + delta[1]]
            self.changed()
        except (ValueError, OverflowError) as exc:
            messagebox.showerror('画面位置', str(exc), parent=self)

    def apply_actor(self):
        actor = find_item(self.project['actors'], self.actor_id)
        if not actor:
            return
        try:
            slot = int(self.actor_vars['formation_slot'].get())
            x = float(self.actor_vars['offset_x'].get())
            y = float(self.actor_vars['offset_y'].get())
            scale = float(self.actor_vars['scale'].get())
            if not 1 <= slot <= 9 or not all(map(math.isfinite, (x,y,scale))) or not 0 < scale <= 30:
                raise ValueError('マスは1～9、数値は有限、倍率は0～30の範囲で入力してください。')
            team = {'味方': 'ally', '敵': 'enemy', 'ally': 'ally', 'enemy': 'enemy'}.get(self.actor_vars['team'].get())
            orientation = {'左': 'left', '右': 'right', 'left': 'left', 'right': 'right'}.get(self.actor_vars['orientation'].get())
            if team is None or orientation is None:
                raise ValueError('陣営または向きが正しく選択されていません。')
            candidate = dict(label=self.actor_vars['label'].get(), team=team,
                             formation_slot=slot, orientation=orientation, offset=[x,y], scale=scale)
            if all(actor.get(key) == value for key, value in candidate.items()):
                return
            self.snapshot()
            actor.update(candidate)
            self.changed()
        except (ValueError, TypeError) as exc:
            messagebox.showerror('Actor設定', f'入力値を確認してください。\n{exc}')

    def apply_sequence(self):
        seq = self._current_sequence()
        if not seq:
            return
        try:
            tick = int(self.start_var.get())
            if not 0 <= tick <= MAX_TICKS:
                raise ValueError('開始Tickは0以上の整数です。')
            self.snapshot()
            seq['start_tick'] = tick
            seq['approved'] = self.seq_approved.get()
            self.changed()
        except ValueError as exc:
            messagebox.showerror('Sequence設定', str(exc))

    def set_loop_end(self):
        seq = self._current_sequence()
        if not seq:
            return
        descriptions = '\n'.join(f'{i}: {name}' for i, name in enumerate(seq['stages']))
        index = simpledialog.askinteger('ループStage', f'{descriptions}\nStage番号を指定してください。',
                                        minvalue=0, maxvalue=len(seq['stages'])-1, parent=self)
        if index is None:
            return
        frame = simpledialog.askinteger('ループ終端', '明示的な再生長 (フレーム数) を入力してください。', minvalue=1, maxvalue=100000)
        if frame is None:
            return
        self.snapshot()
        seq.setdefault('loop_ends', {})[str(index)] = frame
        seq['approved'] = False
        self.changed()

    def reset_stage_orientation(self):
        if not messagebox.askyesno(
            'Stage配置の変更',
            '敵＝左奥・味方＝右手前の仮の基点を適用します。\n'
            '既存ActorのFormation番号・手動Offset・投影ベクトルは維持します。\n'
            '配置の根拠状態は「未確認」に戻ります。\n\n適用しますか？',
            parent=self,
        ):
            return
        self.snapshot()
        apply_left_back_enemy_origins(self.project)
        self.changed()

    def edit_stage_layout(self):
        params = self.project['stage_layout']['parameters']
        fields = [('ally_origin','味方の位置基点 (X,Y)'),('enemy_origin','敵の位置基点 (X,Y)'),
                  ('basis_x','X軸ベクトル (X,Y)'),('basis_y','Y軸ベクトル (X,Y)'),
                  ('foot_anchor','足元アンカー (X,Y)'),('global_scale','Stage倍率')]
        dlg = tk.Toplevel(self)
        dlg.title('Stage配置 / 仮座標（px・倍率）')
        dlg.geometry('460x345')
        dlg.transient(self)
        dlg.grab_set()
        rows = {}
        frame = ttk.Frame(dlg, padding=18)
        frame.pack(fill='both',expand=True)
        ttk.Label(frame, text='測定値ではない初期配置です。変更後の根拠状態は「仮置き」に戻ります。',
                  foreground=COLORS['amber'],wraplength=415).pack(fill='x',pady=(0,12))
        for key,label in fields:
            row=ttk.Frame(frame)
            row.pack(fill='x',pady=4)
            ttk.Label(row,text=label,width=25).pack(side='left')
            value = params.get(key, [0,0])
            v=tk.StringVar(value=', '.join(map(str,value)) if isinstance(value,list) else str(value))
            ttk.Entry(row,textvariable=v,width=18).pack(side='left',fill='x',expand=True)
            rows[key]=v
        def confirm():
            try:
                candidate={}
                for key,_ in fields:
                    raw=rows[key].get()
                    vals=[float(x.strip()) for x in raw.split(',')]
                    if len(vals) != (1 if key=='global_scale' else 2) or not all(math.isfinite(v) for v in vals):
                        raise ValueError(f'{key}は有限な座標2個、または倍率1個を入力してください。')
                    if key=='global_scale' and not 0 < vals[0] <= 30:
                        raise ValueError('Stage倍率は0より大きく30以下です。')
                    candidate[key]=vals[0] if key=='global_scale' else vals
                self.snapshot()
                candidate['viewport_size'] = list(self._viewport_size())
                self.project['stage_layout']['parameters']=candidate
                self.project['stage_layout']['status']='provisional'
                self.changed()
                dlg.destroy()
            except ValueError as exc:
                messagebox.showerror('Stage配置',str(exc),parent=dlg)
        ttk.Button(frame,text='設定を反映（仮置きに戻す）',command=confirm,style='Accent.TButton').pack(fill='x',pady=14)

    def apply_layout(self):
        self.snapshot()
        value = next((key for key, label in EVIDENCE_LABELS.items()
                      if label == self.layout_status.get()), self.layout_status.get())
        if value not in EVIDENCE_STATUSES:
            messagebox.showerror('Stage根拠', '根拠状態を一覧から選択してください。', parent=self)
            return
        if self.project['stage_layout']['status'] == value:
            self.history.pop()
            return
        self.project['stage_layout']['status'] = value
        self.changed()

    def add_annotation(self):
        self.add_event('annotation')

    def add_event(self, kind):
        try:
            intervals, _, _ = resolve_timeline(self.project)
            if not intervals:
                raise ValueError('最初に攻撃または自由編集Sequenceを作成してください。')
            self.snapshot()
            marker = new_marker(self.project, self.current_tick, kind, self.actor_id)
        except ValueError as exc:
            messagebox.showwarning('イベント追加', str(exc), parent=self)
            return
        if kind == 'reaction_motion':
            marker['settings']['motion'] = 'damage'
        self.marker_ids = {marker['id']}
        self.changed()
        self.property_tabs.select(1)

    def duplicate_marker(self):
        if not self.marker_ids:
            return
        self.snapshot()
        ids = set()
        for m in list(self.project['markers']):
            if m['id'] in self.marker_ids:
                clone = deepcopy(m)
                from .core import uid
                clone['id'] = uid('marker')
                clone['when']['offset_ticks'] += 1
                clone['approved'] = False
                clone['label'] += ' (複製)'
                self.project['markers'].append(clone)
                ids.add(clone['id'])
        self.marker_ids = ids
        self.changed()

    def remove_marker(self):
        if not self.marker_ids:
            return
        self.snapshot()
        self.project['markers'] = [m for m in self.project['markers'] if m['id'] not in self.marker_ids]
        self.marker_ids.clear()
        self.changed()

    def apply_marker(self):
        marker = next((m for m in self.project['markers'] if m['id'] in self.marker_ids), None)
        if not marker:
            return
        try:
            stage = self._timing_selected_stage()
            if stage is None:
                raise ValueError('下部の「表示イベント」で基準Motionを選択してください。')
            anchor = 'stage_start' if self.timing_anchor_var.get() == '開始' else 'stage_end'
            offset = int(self.timing_offset_var.get())
            when = {'anchor': anchor, 'sequence_id': stage['sequence_id'],
                    'stage_id': stage['stage_id'], 'stage_index': stage['stage_index'],
                    'offset_ticks': offset}
            base = stage['start_tick'] if anchor=='stage_start' else stage['end_tick']
            if not 0 <= base + offset <= MAX_TICKS:
                raise ValueError('基準とOffsetを合計したFrameは0以上にしてください。')
            kind = next((key for key, label in EVENT_LABELS.items()
                         if label == self.marker_vars['type'].get()), self.marker_vars['type'].get())
            evidence = next((key for key, label in EVIDENCE_LABELS.items()
                             if label == self.marker_vars['evidence_status'].get()),
                            self.marker_vars['evidence_status'].get())
            if kind not in EVENT_TYPES or evidence not in EVIDENCE_STATUSES:
                raise ValueError('イベント種類と根拠状態を選択してください。')
            new_values = dict(label=self.marker_vars['label'].get(), type=kind, track=kind,
                              when=when, approved=self.marker_approved.get(),
                              out_of_range_approved=self.marker_exception.get(),
                              evidence_status=evidence, note=self.marker_note.get('1.0','end-1c'))
            if (all(marker.get(key) == value for key, value in new_values.items())
                    and (kind != 'reaction_motion' or marker.get('settings',{}).get('motion') == self.marker_vars['motion'].get())):
                return
            self.snapshot()
            marker.update(new_values)
            if kind == 'reaction_motion':
                marker.setdefault('settings', {})['motion'] = self.marker_vars['motion'].get()
            self.changed()
        except ValueError as exc:
            messagebox.showerror('Marker設定', f'入力を確認してください。\n{exc}')

    def _on_motion_selected(self, _event=None):
        selection=self.motion_list.curselection()
        actor=find_item(self.project['actors'],self.actor_id)
        if not selection or not actor:
            return
        asset=self.project['assets'].get(actor['source_ref'],{})
        motions=list(asset.get('armatures',{}).get(actor['armature_name'],{}))
        if selection[0] < len(motions):
            self.inspection_motion=motions[selection[0]]
            self.inspection_override = True
            self.pause()
            self.seek(0)

    def _on_actor_selected(self, _event=None):
        index = self.actor_list.curselection()
        if index and index[0] < len(self.project['actors']):
            self.actor_id = self.project['actors'][index[0]]['id']
            self.inspection_motion = None
            self.inspection_override = False
        self.update_properties()
        self.draw_stage()
        self.draw_timeline()
        self.refresh_timing_editor()
        self.refresh_sequence_editor()

    def return_to_sequence(self):
        """End standalone inspection without changing any authored Sequence."""
        self.inspection_override = False
        self.inspection_motion = None
        self.pause()
        self.seek(0)
        self.update_properties()

    def _poll_animation(self):
        if self.animation_preview.poll():
            self.draw_stage()
        self.poll_job = self.after(100, self._poll_animation)

    def update_properties(self):
        self.is_applying = True
        try:
            actor = find_item(self.project['actors'], self.actor_id)
            self.motion_list.delete(0,'end')
            if actor:
                for motion,info in self.project['assets'].get(actor['source_ref'], {}).get('armatures', {}).get(actor['armature_name'],{}).items():
                    self.motion_list.insert('end', f'{motion:<16} {info.get("duration", 0)} f{" ∞" if info.get("loop") else ""}')
                for key in ('label','formation_slot','scale'):
                    self.actor_vars[key].set(str(actor[key]))
                self.actor_vars['team'].set('味方' if actor['team'] == 'ally' else '敵')
                self.actor_vars['orientation'].set('左' if actor['orientation'] == 'left' else '右')
                self.actor_vars['offset_x'].set(str(actor['offset'][0]))
                self.actor_vars['offset_y'].set(str(actor['offset'][1]))
                px, py = self._stage_world(actor)
                self.actor_screen_x_var.set(f'{px:.2f}')
                self.actor_screen_y_var.set(f'{py:.2f}')
                seq = self._current_sequence()
                self.sequence_var.set(seq['action'] if seq else 'なし')
                self.start_var.set(str(seq['start_tick'] if seq else 0))
                self.seq_approved.set(bool(seq.get('approved')) if seq else False)
            marker = next((m for m in self.project['markers'] if m['id'] in self.marker_ids), None)
            if not marker:
                for value in self.marker_vars.values():
                    value.set('')
                self.marker_approved.set(False)
                self.marker_exception.set(False)
                self.marker_note.delete('1.0', 'end')
            if marker:
                when = marker['when']
                values = {'label': marker['label'],
                          'type': EVENT_LABELS.get(marker['type'], marker['type']),
                          'motion': marker.get('settings', {}).get('motion','damage'),
                          'evidence_status': EVIDENCE_LABELS.get(marker.get('evidence_status','unverified'), '未確認')}
                for key, val in values.items():
                    self.marker_vars[key].set(str(val))
                self.marker_approved.set(bool(marker.get('approved')))
                self.marker_exception.set(bool(marker.get('out_of_range_approved')))
                self.marker_note.delete('1.0','end')
                self.marker_note.insert('1.0', marker.get('note', ''))
            self.layout_status.set(EVIDENCE_LABELS.get(self.project['stage_layout'].get('status','unverified'), '未確認'))
        finally:
            self.is_applying = False

    def refresh_all(self):
        if hasattr(self, 'screen_width_var'):
            vw, vh = self._viewport_size()
            self.screen_width_var.set(str(int(vw)))
            self.screen_height_var.set(str(int(vh)))
        self.actor_list.delete(0,'end')
        for actor in self.project['actors']:
            self.actor_list.insert('end', f'{actor.get("label", actor["id"])}  [{actor["team"]} / {actor["formation_slot"]}]')
            if actor['id'] == self.actor_id:
                self.actor_list.selection_set(self.actor_list.size()-1)
        self.asset_list.delete(0, 'end')
        for aid, asset in self.project['assets'].items():
            self.asset_list.insert('end', f'{asset["relative_path"]}  [{len(asset.get("armatures", {}))} Armature]')
        self.update_properties()
        self.draw_stage()
        self.draw_timeline()
        self.refresh_timing_editor()
        self.refresh_sequence_editor()
        self._update_tick_text()
        title = self.project_path.name if self.project_path else '新しい調整'
        self.title_var.set(f'{title}  /  {"変更あり" if self.dirty else "保存済み" if self.project_path else "未保存"}')
        basic_issues = [Issue('PRESET_VALIDATION', msg) for msg in validate_library(self.project)]
        if self.project.get('actors'):
            basic_issues += validate_project(self.project)
        err = sum(i.level == 'error' for i in basic_issues)
        warn = sum(i.level == 'warning' for i in basic_issues)
        self.status_var.set(f'{self.preset_status_var.get()} / プレビューActor {len(self.project["actors"])}人 / '
                            f'イベント {len(self.project["markers"])}件 / エラー {err}件 / 注意 {warn}件')

    def show_issues(self, for_export=False):
        issues = [Issue('PRESET_VALIDATION', message) for message in validate_library(self.project, for_export=for_export)]
        if not for_export and self.project.get('actors'):
            issues.extend(validate_project(self.project))
        win = tk.Toplevel(self)
        win.title('書出し検証結果' if for_export else '素材・編集の診断')
        win.geometry('790x490')
        txt = tk.Text(win, wrap='word', font=('Yu Gothic UI', 11), bg=COLORS['bg'], fg=COLORS['text'])
        txt.pack(fill='both', expand=True, padx=6, pady=6)
        if not issues:
            txt.insert('end','現在の論理・参照検証では問題は検出されませんでした。\n実ゲームとの視覚一致は未検証です。')
        for issue in issues:
            txt.insert('end', f'[{issue.level.upper()}] {issue.code}\n{issue.message_ja}\n')
            if issue.source_path:
                txt.insert('end', f'対象: {issue.source_path}\n')
            if issue.suggested_action:
                txt.insert('end', f'対応: {issue.suggested_action}\n')
            txt.insert('end', '\n')
        txt.config(state='disabled')

    def show_help(self):
        messagebox.showinfo('操作方法',
            '1. 「素材を追加」または「合成デモ」でExportJsonを読み込みます。\n'
            '2. 「通常攻撃」「特殊攻撃」で3段階Sequenceを置きます。\n'
            '3. フレームを選び、Timeline上部の「+ ダメージ」「+ Voice」などから直接追加します。\n'
            '4. 詳細調整は「表示イベント」からMotion・開始/終了・Offsetを設定します。\n'
            '5. イベント一覧から選択し、±1f / ±10f ボタンで微調整します。\n'
            '6. プレビューで発生位置を確認し、Ctrl+Sで保存します。\n'
            '7. 「Motion順序・待機」から移動先と速度を指定し、到着後に次Motionへ進められます。\n'
            '8. 参考画像を読み込み「座標照合」モードで画面座標を合わせられます。\n'
            '9. 書出しは「検証して書き出す」を使用します。\n\n'
            'Space: 再生/停止  ←/→: ±1f  Shift+←/→: ±10f\n'
            'Ctrl+Z/Y: Undo/Redo  Ctrl+D: 複製\n'
            'Delete: 削除  F: 全体表示  +/-: Timeline倍率', parent=self)

    def show_limitations(self):
        messagebox.showinfo('実装範囲と注意', 'Viewer v26の骨格Pose評価・GPU/CPU描画を統合しました。\nGPUはOpenGL 3.3/ModernGLを利用し、利用できない環境ではCPUに切り替えます。\n実素材の一致検証、複雑なParticle、参考動画同期、2.x UI Action、音声再生は未確認または未実装です。\n\n原作の時刻やStage座標は仮値です。ゲームロジックの実行はしません。')

    def max_tick(self):
        intervals, resolved, _ = resolve_timeline(self.project)
        duration = 0
        if self.inspection_motion and self.actor_id and self.inspection_override:
            info = motion_info(self.project,self.actor_id,self.inspection_motion)
            duration = info.get('duration',0) if info else 0
        return max([120, duration] + [x['next_start_tick'] for x in intervals] + [x['tick']+20 for x in resolved])

    def seek(self, tick, *, from_clock=False, reveal=False):
        self.current_tick = max(0, min(int(tick), MAX_TICKS))
        if self.playing and not from_clock:
            self._rebase_clock()
        self._update_tick_text()
        if from_clock and self.timeline.find_withtag('playhead'):
            self._update_playhead_only()
        else:
            self.draw_timeline()
        if reveal:
            self._ensure_tick_visible(self.current_tick)
        self.draw_stage()

    def _update_playhead_only(self):
        x = self.tx(self.current_tick)
        h = max(200, self.timeline.winfo_height())
        self.timeline.coords('playhead_line', x, 0, x, h)
        self.timeline.coords('playhead_head', x - 6, 0, x + 6, 0, x, 11)
        # Keep playback visible without redrawing all motion blocks every 24ms.
        self._ensure_tick_visible(self.current_tick)

    def _update_tick_text(self):
        self.seek_tick_var.set(str(self.current_tick))
        self.tick_var.set(f'{self.current_tick:>5} f  /  {self.current_tick / TICKS_PER_SECOND:>7.3f} s  @ 60 fps')

    def seek_from_entry(self):
        try:
            value = int(self.seek_tick_var.get())
            if not 0 <= value <= MAX_TICKS:
                raise ValueError('入力可能なFrame範囲を超えています。')
            self.seek(value, reveal=True)
        except ValueError as exc:
            messagebox.showerror('Frameへ移動', f'0以上の整数Frameを指定してください。\n{exc}', parent=self)

    def seek_marker(self, direction: int):
        _, markers, _ = resolve_timeline(self.project)
        positions = sorted(set(item['tick'] for item in markers))
        if direction < 0:
            candidates = [tick for tick in positions if tick < self.current_tick]
            next_tick = candidates[-1] if candidates else None
        else:
            candidates = [tick for tick in positions if tick > self.current_tick]
            next_tick = candidates[0] if candidates else None
        if next_tick is not None:
            self.seek(next_tick, reveal=True)

    def _rebase_clock(self):
        if self.playing:
            self.play_clock = time.monotonic() - self.current_tick / (TICKS_PER_SECOND * float(self.speed.get()))

    def step(self, amount):
        self.pause()
        self.seek(self.current_tick + amount, reveal=True)

    def toggle_play(self):
        if self.playing:
            self.pause()
        else:
            if self.current_tick >= self.max_tick() and not self.loop.get():
                self.seek(0, reveal=True)
            self.playing = True
            self.play_clock = time.monotonic() - self.current_tick / (TICKS_PER_SECOND * float(self.speed.get()))
            self.play_btn.configure(text='⏸ 一時停止')

    def pause(self):
        self.playing = False
        if hasattr(self, 'play_btn'):
            self.play_btn.configure(text='▶ 再生')

    def _clock(self):
        if self.playing:
            presentation_speed = float(self.speed.get())
            computed = int((time.monotonic() - self.play_clock) * TICKS_PER_SECOND * presentation_speed)
            maximum = self.max_tick()
            try:
                loop_start=int(self.loop_start_var.get())
                loop_end=int(self.loop_end_var.get())
                if not 0 <= loop_start < loop_end <= MAX_TICKS:
                    raise ValueError
            except ValueError:
                loop_start,loop_end=0,maximum
            if self.loop.get():
                maximum=loop_end
            if computed >= maximum:
                if self.loop.get():
                    self.play_clock = time.monotonic() - loop_start/(TICKS_PER_SECOND*presentation_speed)
                    computed = loop_start
                else:
                    computed = maximum
                    self.pause()
            if computed != self.current_tick:
                self.seek(computed, from_clock=True)
        self.clock_job = self.after(PLAY_REFRESH_MS, self._clock)

    def timeline_ppf(self):
        return float(self.project.get('editor',{}).get('zoom',8.0))

    def zoom_timeline(self, multiplier):
        old_zoom = self.timeline_ppf()
        value = min(42, max(2.5, old_zoom * multiplier))
        if value == old_zoom:
            return
        # Keep current playhead in view when the scale changes.
        self.project['editor']['zoom'] = value
        self.draw_timeline()
        self._ensure_tick_visible(self.current_tick)

    def _timeline_width(self):
        return max(self.timeline.winfo_width(), 120 + (self.max_tick() + 15) * self.timeline_ppf())

    def tx(self, tick):
        return 110 + tick * self.timeline_ppf()

    def _timeline_tick(self, event):
        return max(0, round((self.timeline.canvasx(event.x)-110) / self.timeline_ppf()))

    def snap_tick(self, tick):
        mode = self.snap_var.get()
        if mode in ('1','5','10'):
            size = int(mode)
            return max(0, round(tick / size) * size)
        if mode == 'Marker/境界':
            intervals, markers, _ = resolve_timeline(self.project)
            values = [0] + [x['start_tick'] for x in intervals] + [x['end_tick'] for x in intervals] + [x['tick'] for x in markers]
            if values:
                candidate = min(values, key=lambda v: abs(v-tick))
                if abs(candidate-tick) <= 5:
                    return candidate
        return max(0, tick)

    def draw_timeline(self):
        if not hasattr(self, 'timeline'):
            return
        c = self.timeline
        c.delete('all')
        w = self._timeline_width()
        h = max(c.winfo_height(), 200)
        c.config(scrollregion=(0, 0, w, h))
        c.create_rectangle(0,0,w,h,fill='#101b2b',outline='')
        c.create_rectangle(0,0,w,39,fill=COLORS['panel'],outline='')
        step = 5 if self.timeline_ppf() > 18 else 10 if self.timeline_ppf() > 7 else 20
        for tick in range(0, min(self.max_tick()+20, 10000), step):
            x = self.tx(tick)
            c.create_line(x, 37, x, h, fill='#2b3c53', dash=(2,6))
            c.create_text(x+3,20,text=f'{tick}f',anchor='w',fill=COLORS['muted'],font=('Consolas',9))
        intervals, markers, _ = resolve_timeline(self.project)
        actor_rows = {a['id']: i for i,a in enumerate(self.project['actors'][:5])}
        base = 52
        for actor in self.project['actors'][:5]:
            idx = actor_rows[actor['id']]
            y = base + idx*36
            c.create_text(8,y+12,text=actor.get('label','Actor')[:10],anchor='w',fill=COLORS['text'],font=('Yu Gothic UI',9))
            c.create_line(108,y+33,w,y+33,fill=COLORS['line'])
        palette = (COLORS['blue'], COLORS['teal'], COLORS['amber'])
        for i in intervals:
            y = base + actor_rows.get(i['actor_id'], 0)*36
            x1,x2 = self.tx(i['start_tick']), self.tx(i['end_tick'])
            selected = i['stage_id'] == self._selected_stage_id
            c.create_rectangle(x1,y,x2,y+28,fill=palette[i['stage_index'] % 3],
                               outline='#ffffff' if selected else COLORS['bg'], width=2 if selected else 1,
                               tags=('stage', f'stage:{i["sequence_id"]}:{i["stage_index"]}'))
            c.create_text(x1+4,y+14,text=i['motion'],anchor='w',fill=COLORS['bg'],font=('Consolas',9,'bold'),
                          tags=('stage', f'stage:{i["sequence_id"]}:{i["stage_index"]}'))
            if i.get('movement_ticks', 0):
                start_x = self.tx(i['move_start_tick'])
                mx = self.tx(i['move_end_tick'])
                overlapping = i['move_start_tick'] < i['end_tick']
                top_y, bottom_y = (y+21,y+28) if overlapping else (y+2,y+26)
                c.create_rectangle(start_x,top_y,mx,bottom_y,fill='#165B66',outline='#70E4D8',width=1,
                                   tags=('movement',f'stage:{i["sequence_id"]}:{i["stage_index"]}'))
                if mx-start_x > 38:
                    c.create_text(start_x+3,y+14 if not overlapping else y+23,
                                  text=f'移動 {i["movement_ticks"]}f' if not overlapping else f'→{i["movement_ticks"]}f',
                                  anchor='w',fill='#FFFFFF',font=('Consolas',9))
            if i.get('wait_after_ticks', 0):
                start_wait = self.tx(max(i['move_end_tick'], i['end_tick']))
                wx = self.tx(i['next_start_tick'])
                c.create_rectangle(start_wait,y+2,wx,y+26,fill='#39465c',outline='#9db0c9',dash=(3,3))
                if wx-start_wait > 32:
                    c.create_text(start_wait+3,y+14,text=f'待機 {i["wait_after_ticks"]}f',anchor='w',
                                  fill='#ffffff',font=('Consolas',9))
        row_offset = base + max(1,len(actor_rows))*36+4
        event_rows = ['damage_number', 'voice_request', 'se_request', 'hit_visual', 'reaction_motion']
        event_rows.extend(k for k in dict.fromkeys(x['marker']['type'] for x in markers) if k not in event_rows)
        for ridx, kind in enumerate(event_rows):
            y = row_offset + ridx*28
            c.create_text(7,y+13,text=EVENT_LABELS.get(kind,kind)[:9],anchor='w',fill=COLORS['muted'],font=('Yu Gothic UI',9))
            c.create_line(110,y+25,w,y+25,fill=COLORS['line'])
        for x in markers:
            m = x['marker']
            ridx = event_rows.index(m['type'])
            y = row_offset + ridx*28+12
            px = self.tx(x['tick'])
            col = COLORS['amber'] if m['id'] in self.marker_ids else COLORS['teal'] if m.get('approved') else COLORS['red']
            c.create_polygon(px,y-7,px+7,y,px,y+7,px-7,y,fill=col,outline=COLORS['white'] if m['id'] in self.marker_ids else col,
                             tags=('marker',f'marker:{m["id"]}'))
            c.create_text(px+10,y,text=m.get('label',m['type'])[:18],anchor='w',fill=COLORS['text'],font=('Yu Gothic UI',9),
                          tags=('marker',f'marker:{m["id"]}'))
        target = self._playhead_target
        if target is not None and target != self.current_tick:
            px = self.tx(target)
            c.create_line(px, 37, px, h, fill=COLORS['teal'], width=1, dash=(5, 4), tags='offset_preview')
            c.create_text(px + 4, 32, text=f'予定 {target}f', anchor='se', fill=COLORS['teal'],
                          font=('Yu Gothic UI',9), tags='offset_preview')
        c.create_line(self.tx(self.current_tick),0,self.tx(self.current_tick),h,
                      fill='#ffdb99',width=2,tags=('playhead','playhead_line'))
        c.create_polygon(self.tx(self.current_tick)-6,0,self.tx(self.current_tick)+6,0,
                         self.tx(self.current_tick),11,fill='#ffdb99',tags=('playhead','playhead_head'))
        required_height = row_offset + max(1,len(event_rows))*28+25
        c.config(scrollregion=(0,0,w,max(h,required_height)))

    def _timeline_down(self,event):
        current = self.timeline.find_withtag('current')
        tags = self.timeline.gettags(current[0]) if current else ()
        stage_tag = next((x for x in tags if x.startswith('stage:')), None)
        marker_tag = next((x for x in tags if x.startswith('marker:')), None)
        if stage_tag and not marker_tag:
            _, sequence_id, index = stage_tag.split(':', 2)
            for i, stage in enumerate(self.timing_stage_keys):
                if stage['sequence_id'] == sequence_id and stage['stage_index'] == int(index):
                    self.timing_stage_combo.current(i)
                    self._selected_stage_id = stage['stage_id']
                    self.timing_anchor_var.set('開始')
                    self.timing_offset_var.set('0')
                    self._update_timing_preview()
                    break
            self.drag_state = {'kind': 'seek'}
            self.seek(self.snap_tick(self._timeline_tick(event)))
            return
        if marker_tag:
            mid = marker_tag.split(':',1)[1]
            if event.state & 1:
                self.marker_ids.symmetric_difference_update({mid})
            elif mid not in self.marker_ids:
                self.marker_ids = {mid}
            self.drag_state = {'kind':'marker', 'start_tick':self._timeline_tick(event), 'delta':0,
                               'before':deepcopy(self.project), 'ids':set(self.marker_ids)}
            self.update_properties()
            self._sync_selected_timing_fields()
            self.refresh_timing_editor()
            self.timing_tabs.select(1)
            self.property_tabs.select(1)
            self.draw_timeline()
        else:
            self.drag_state = {'kind':'seek'}
            self.seek(self.snap_tick(self._timeline_tick(event)))

    def _timeline_move(self,event):
        if not self.drag_state:
            return
        if self.drag_state['kind'] == 'seek':
            self.seek(self.snap_tick(self._timeline_tick(event)))
            return
        drag = self.drag_state
        delta = self.snap_tick(self._timeline_tick(event)) - self.snap_tick(drag['start_tick'])
        if delta == drag['delta']:
            return
        original = drag['before']
        self.project = deepcopy(original)
        intervals, resolved, _ = resolve_timeline(self.project)
        tick_by_id = {x['id']: x['tick'] for x in resolved}
        for m in self.project['markers']:
            if m['id'] in drag['ids']:
                when = m['when']
                old_tick = tick_by_id.get(m['id'],0)
                shift = max(-old_tick,delta)
                when['offset_ticks'] += shift
                m['approved'] = False
        drag['delta'] = delta
        self.status_var.set(f'イベント移動（プレビュー）: {delta:+d}f。マウスを離すと確定します。')
        self.draw_timeline()

    def _timeline_up(self,event):
        if self.drag_state and self.drag_state['kind']=='marker' and self.drag_state.get('delta'):
            final = deepcopy(self.project)
            self.project = self.drag_state['before']
            self.snapshot()
            self.project = final
            self.changed()
        self.drag_state = None

    def _timeline_double(self,event):
        self.add_annotation()

    def _timeline_wheel(self,event):
        self.zoom_timeline(1.15 if event.delta > 0 else 1/1.15)

    def _stage_world(self, actor):
        return stage_world_position(self.project['stage_layout'], actor)

    def _viewport_size(self):
        size = self.project['stage_layout']['parameters'].get('viewport_size', [800, 500])
        if (not isinstance(size, list) or len(size) != 2 or
                any(type(v) not in (int, float) or not 1 <= v <= 16384 for v in size)):
            return [800, 500]
        return size

    def _viewport_transform(self, half_width=None):
        canvas = self.stage_canvas
        width = half_width or canvas.winfo_width()
        height = canvas.winfo_height()
        screen_width, screen_height = self._viewport_size()
        scale = max(.00001, min(max(1, width - 24) / screen_width,
                                max(1, height - 24) / screen_height) * self.stage_zoom)
        left = (width - screen_width * scale) / 2 + self.stage_pan[0]
        top = (height - screen_height * scale) / 2 + self.stage_pan[1]
        return left, top, scale

    def _stage_screen(self, point, half_width=None):
        left, top, scale = self._viewport_transform(half_width)
        return (left + point[0] * scale, top + point[1] * scale)

    def _screen_stage(self, x, y, half_width=None):
        left, top, scale = self._viewport_transform(half_width)
        return [(x - left) / scale, (y - top) / scale]

    def _stage_mouse_coordinate(self, event):
        width = self.stage_canvas.winfo_width()
        ref = self.project.get('editor', {}).get('reference_path', '')
        half = width // 2 if ref and Path(ref).is_file() and self.reference_mode.get() == '並列' else None
        point = self._screen_stage(event.x, event.y, half)
        self.stage_cursor_var.set(f'画面座標 X:{point[0]:.1f} Y:{point[1]:.1f}')

    def apply_viewport_size(self):
        try:
            width = int(self.screen_width_var.get())
            height = int(self.screen_height_var.get())
            if not (16 <= width <= 8192 and 16 <= height <= 8192):
                raise ValueError('解像度は幅・高さとも16～8192pxで指定してください。')
            self.snapshot()
            self.project['stage_layout']['parameters']['viewport_size'] = [width, height]
            self.project['stage_layout']['status'] = 'unverified'
            self.stage_zoom = 1.0
            self.stage_pan = [0.0, 0.0]
            self.changed()
        except (ValueError, OverflowError) as exc:
            messagebox.showerror('画面解像度', str(exc), parent=self)

    def use_reference_dimensions(self):
        ref = self.project.get('editor', {}).get('reference_path', '')
        if not ref or not Path(ref).is_file() or Image is None:
            messagebox.showinfo('参考画像', '先に「参考画像を選択」でゲーム画面の画像を開いてください。', parent=self)
            return
        try:
            with Image.open(ref) as src:
                w, h = src.size
            self.screen_width_var.set(str(w))
            self.screen_height_var.set(str(h))
            self.apply_viewport_size()
        except (OSError, ValueError) as exc:
            messagebox.showerror('画面解像度', str(exc), parent=self)

    def draw_stage(self):
        if not hasattr(self,'stage_canvas'):
            return
        c = self.stage_canvas
        c.delete('all')
        cw,ch = c.winfo_width(),c.winfo_height()
        if cw < 20 or ch < 20:
            return
        ref = self.project.get('editor',{}).get('reference_path','')
        comparison = bool(ref and Path(ref).is_file() and Image is not None)
        mode = self.reference_mode.get()
        sw = cw//2 if comparison and mode=='並列' else cw
        c.create_rectangle(0,0,sw,ch,fill='#101b2b',outline='')
        left, top, pxscale = self._viewport_transform(sw)
        vw, vh = self._viewport_size()
        right, bottom = left+vw*pxscale, top+vh*pxscale
        c.create_rectangle(left, top, right, bottom, fill='#172438', outline='#A2B6CC', width=2)
        # Exact screenshot coordinate overlay (0,0 is the upper-left image pixel).
        if comparison and mode in ('座標照合', '重ね合わせ'):
            try:
                width, height = max(1, round(vw*pxscale)), max(1, round(vh*pxscale))
                opacity = round(255 * self.reference_opacity.get())
                cache_key = (ref, width, height, opacity)
                if cache_key != self.reference_cache_key:
                    with Image.open(ref) as source:
                        raster = source.convert('RGBA').resize((width,height), Image.Resampling.BILINEAR)
                    raster.putalpha(opacity)
                    self.reference_photo = ImageTk.PhotoImage(raster)
                    self.reference_cache_key = cache_key
                c.create_image(left, top, image=self.reference_photo, anchor='nw')
            except (OSError, ValueError) as exc:
                c.create_text(left+8, top+8, text=f'参考画像エラー: {exc}', anchor='nw', fill=COLORS['red'])
        if self.show_coordinates.get():
            step = 50 if pxscale >= .6 else 100 if pxscale >= .3 else 200
            for xx in range(0, int(vw)+1, step):
                sx = left + xx*pxscale
                c.create_line(sx, top, sx, bottom, fill='#59748B', dash=(2,5))
                c.create_text(sx+3, top+4, text=str(xx), fill='#C8D9E7', anchor='nw', font=('Consolas',8))
            for yy in range(0, int(vh)+1, step):
                sy = top + yy*pxscale
                c.create_line(left, sy, right, sy, fill='#59748B', dash=(2,5))
                c.create_text(left+4, sy+2, text=str(yy), fill='#C8D9E7', anchor='nw', font=('Consolas',8))
            c.create_text(left+4, bottom-4, text=f'{int(vw)}×{int(vh)}px / 原点(0,0)は左上',
                          fill='#D2DFEB', anchor='sw', font=('Consolas',9))
        if not self.project['actors']:
            c.create_text(sw/2,ch/2-14, text='素材を追加して編集を開始', fill=COLORS['text'],
                          font=('Yu Gothic UI', 17,'bold'))
            c.create_text(sw/2,ch/2+24, text='または「合成デモ」で操作を確認できます',
                          fill=COLORS['muted'],font=('Yu Gothic UI', 11))
        for gy in range(-1,2):
            for gx in range(-1,2):
                for team in ('enemy','ally'):
                    layout = self.project['stage_layout']['parameters']
                    origin = layout['ally_origin'] if team=='ally' else layout['enemy_origin']
                    bx,by=layout['basis_x'],layout['basis_y']
                    point = [origin[0]+bx[0]*gx+by[0]*gy, origin[1]+bx[1]*gx+by[1]*gy]
                    x,y=self._stage_screen(point, sw)
                    r=14*self.stage_zoom
                    c.create_polygon(x,y-r/2,x+r,y,x,y+r/2,x-r,y,
                                     fill='#1c3444' if team=='enemy' else '#243850',outline=COLORS['line'])
                    c.create_text(x,y+16*self.stage_zoom,text=str((gy+1)*3+gx+2),fill=COLORS['muted'],font=('Consolas',8))
        # 見た目の陣営区別。根拠のない「原作座標」の表示はしない。
        params = self.project['stage_layout']['parameters']
        for team, label, dy, color in (
            ('enemy', '敵（左奥）', -68, COLORS['red']),
            ('ally', '味方（右手前）', 70, COLORS['blue']),
        ):
            origin = params['enemy_origin'] if team == 'enemy' else params['ally_origin']
            x, y = self._stage_screen([origin[0], origin[1] + dy], sw)
            c.create_text(x, y, text=label, fill=color,
                          font=('Yu Gothic UI', 11, 'bold'))
        intervals, markers, _ = resolve_timeline(self.project)
        poses = choose_poses(self.project, self.current_tick, self.actor_id,
                            self.inspection_motion, self.inspection_override)
        self.stage_photos = []  # Keep only currently visible Tk photos alive.
        render_states = []
        for interval in intervals:
            target = interval.get('movement_target')
            if target is not None:
                ax, ay = self._stage_screen(interval['movement_start'], sw)
                bx, by = self._stage_screen(target, sw)
                c.create_line(ax,ay,bx,by,fill='#65E0D3',width=2,dash=(7,4))
                c.create_oval(bx-5,by-5,bx+5,by+5,fill='#65E0D3',outline='#122536')
                c.create_text(bx+7,by-7,text=f'到着 ({target[0]:g},{target[1]:g})',anchor='sw',
                              fill='#C7FFF5',font=('Consolas',9))
        for actor in sorted(self.project['actors'], key=lambda a:(a['team']=='ally',self._stage_world(a)[1])):
            actor_position = actor_world_at_tick(self.project, actor['id'], self.current_tick, intervals)
            x,y=self._stage_screen(actor_position, sw)
            size=26*actor.get('scale',1)*self.stage_zoom
            col=COLORS['blue'] if actor['team']=='ally' else COLORS['red']
            state=poses.get(actor['id'])
            c.create_oval(x-size*.75,y-5,x+size*.75,y+5,fill='#0c1422',outline='')
            if actor['id']==self.actor_id:
                c.create_oval(x-size-7,y-size*2.5-7,x+size+7,y+8,outline=COLORS['amber'],width=2)
            shown = False
            reason = None
            if self.show_animation.get() and Image is not None and state:
                asset = self.project['assets'].get(actor.get('source_ref'))
                if asset:
                    reason = orientation_warning(asset, actor)
                    if reason is None:
                        key = self.animation_preview.request(asset, actor['armature_name'])
                        if key in self.animation_preview.models:
                            try:
                                drawing_scale = (float(actor.get('scale', 1)) * self.stage_zoom
                                                 * self.project['stage_layout']['parameters'].get('global_scale', 1))
                                pose_image = self.animation_preview.render(
                                    key, state.motion, state.frame, drawing_scale,
                                    hair_layer=self.hair_layer.get())
                                anchor = actor.get('anchor', self.project['stage_layout']['parameters'].get('foot_anchor', [0.5, 1.0]))
                                foot_local = self.animation_preview.foot_anchor(key, (float(anchor[0]), float(anchor[1])))
                                ix,iy = pose_image.top_left(x, y, foot_local)
                                photo = ImageTk.PhotoImage(pose_image.image)
                                self.stage_photos.append(photo)
                                c.create_image(ix, iy, anchor='nw', image=photo,
                                               tags=('actor',f'actor:{actor["id"]}'))
                                shown = True
                                model = self.animation_preview.models[key]
                                if model.warnings:
                                    render_states.append('素材注意あり')
                                else:
                                    render_states.append('描画中')
                            except Exception as exc:
                                reason = f'描画を確認してください: {exc}' 
                        elif key in self.animation_preview.errors:
                            reason = self.animation_preview.errors[key]
                        else:
                            render_states.append('素材読込中')
                else:
                    reason = '素材の参照先がありません'
            if not shown:
                # Clearly marked guide when no image was loaded; never claim a character was rendered.
                c.create_rectangle(x-size*.65,y-size*2,x+size*.65,y,fill=col,outline=COLORS['text'],width=1,
                                   tags=('actor',f'actor:{actor["id"]}'))
                c.create_oval(x-size*.4,y-size*2.55,x+size*.4,y-size*1.8,fill=col,outline=COLORS['text'],
                              tags=('actor',f'actor:{actor["id"]}'))
                if reason:
                    render_states.append('要確認')
                    c.create_text(x, y+44, text=reason[:55], fill=COLORS['amber'],
                                  font=('Yu Gothic UI', 9), tags=('actor',f'actor:{actor["id"]}'))
            c.create_line(x-7,y,x+7,y,fill=COLORS['amber'])
            c.create_text(x,y+23,text=actor.get('label','Actor')[:18],fill=COLORS['text'],font=('Yu Gothic UI',10,'bold'),
                          tags=('actor',f'actor:{actor["id"]}'))
            if state:
                c.create_text(x,y-size*2.75,text=f'{state.motion} / {state.frame}f [{POSE_SOURCE_LABELS.get(state.source, state.source)}]',
                              fill=COLORS['amber'],font=('Consolas',9),
                              tags=('actor',f'actor:{actor["id"]}'))
            else:
                c.create_text(x,y-size*2.75,text='モーション未指定',fill=COLORS['muted'],font=('Yu Gothic UI',9),
                              tags=('actor',f'actor:{actor["id"]}'))
        if not self.show_animation.get():
            self.render_status_var.set('骨格表示: OFF（配置ガイドのみ）')
        elif not self.project['actors']:
            self.render_status_var.set('骨格アニメーション / 素材未選択')
        else:
            states = ', '.join(dict.fromkeys(render_states)) or '読み込み待機'
            self.render_status_var.set(('骨格GPUプレビュー' if self.animation_preview.active_backend == 'gpu' else '骨格CPUプレビュー') + ' / ' + states +
                                       (' / GPU不可: CPUに切替' if self.animation_preview.gpu_error and self.render_backend.get() == 'gpu' else ''))
        # Short-lived display-only guides make marker offsets visible during playback.
        # Preview damage numbers are not game-calculated damage values.
        for item in markers:
            marker = item['marker']
            elapsed = self.current_tick - item['tick']
            if not 0 <= elapsed < DAMAGE_PREVIEW_FRAMES:
                continue
            target = find_item(self.project['actors'], marker.get('actor_id'))
            if target is None:
                continue
            mx, my = self._stage_screen(actor_world_at_tick(self.project, target['id'], self.current_tick, intervals), sw)
            kind = marker['type']
            if kind == 'damage_number':
                amount = str(marker.get('settings', {}).get('preview_number', DEFAULT_PREVIEW_DAMAGE))[:16]
                c.create_text(mx, my-85-elapsed, text=amount, fill='#ffe69e',
                              font=('Segoe UI', 18, 'bold'),
                              tags=('event_preview',))
                c.create_text(mx, my-110-elapsed, text='プレビュー用', fill=COLORS['text'],
                              font=('Yu Gothic UI', 9), tags=('event_preview',))
            elif kind in ('voice_request', 'se_request') and elapsed < VOICE_PREVIEW_FRAMES:
                value = str(marker.get('settings', {}).get('voice_identifier', '未指定'))[:30]
                c.create_text(mx, my-108, text=f'{"Voice" if kind == "voice_request" else "SE"}要求: {value}',
                              fill=COLORS['teal'], font=('Yu Gothic UI', 10, 'bold'),
                              tags=('event_preview',))
        for item in markers:
            if item['tick']==self.current_tick:
                c.create_text(12,20+22*(markers.index(item)%4),anchor='w',
                              text=f'◆ {EVENT_LABELS.get(item["marker"]["type"],item["marker"]["type"])}  ({item["tick"]}f)',
                              fill=COLORS['amber'],font=('Yu Gothic UI',10,'bold'))
        c.create_text(12,ch-18,text='座標照合用（数値は手動指定・原作実測ではありません）',anchor='w',
                      fill=COLORS['muted'],font=('Yu Gothic UI',9))
        if comparison and mode == '並列':
            try:
                with Image.open(ref) as image:
                    image.thumbnail((max(1,(cw-sw) if mode=='並列' else cw),ch))
                    raw=image.convert('RGBA')
                if mode=='重ね合わせ':
                    raw.putalpha(round(255*self.reference_opacity.get()))
                    px,py=(cw-raw.width)//2,(ch-raw.height)//2
                else:
                    px,py=sw+(cw-sw-raw.width)//2,(ch-raw.height)//2
                    c.create_rectangle(sw,0,cw,ch,fill='#202b3b',outline='')
                    c.create_line(sw,0,sw,ch,fill=COLORS['line'],width=2)
                self.reference_photo=ImageTk.PhotoImage(raw)
                c.create_image(px,py,image=self.reference_photo,anchor='nw')
                c.create_text(px+6,py+8,anchor='nw',text='参考画像（任意）',fill=COLORS['amber'])
            except Exception:
                c.create_text(sw+12,22,anchor='nw',text='参考画像の読み込みに失敗しました。',fill=COLORS['red'])

    def _stage_mouse_down(self,event):
        if self.pick_movement_target and self.move_dialog_vars:
            ref = self.project.get('editor', {}).get('reference_path', '')
            half = self.stage_canvas.winfo_width()//2 if ref and Path(ref).is_file() and self.reference_mode.get() == '並列' else None
            x, y = self._screen_stage(event.x, event.y, half)
            self.move_dialog_vars[0].set(f'{x:.1f}')
            self.move_dialog_vars[1].set(f'{y:.1f}')
            self.pick_movement_target = False
            self.stage_cursor_var.set(f'移動先指定 X:{x:.1f} Y:{y:.1f} / ダイアログで確定')
            return
        current=self.stage_canvas.find_withtag('current')
        tags=self.stage_canvas.gettags(current[0]) if current else ()
        match=next((x for x in tags if x.startswith('actor:')),None)
        if match:
            self.actor_id=match.split(':',1)[1]
            self.drag_state={'kind':'actor','x':event.x,'y':event.y,'before':deepcopy(self.project)}
            self.update_properties()
            self.draw_stage()
        else:
            self.drag_state=None

    def _stage_mouse_move(self,event):
        if not self.drag_state or self.drag_state['kind']!='actor':
            return
        actor=find_item(self.project['actors'],self.actor_id)
        original=find_item(self.drag_state['before']['actors'],self.actor_id)
        if actor and original:
            scale = self._viewport_transform()[2]
            actor['offset']=[original['offset'][0]+(event.x-self.drag_state['x'])/scale,
                             original['offset'][1]+(event.y-self.drag_state['y'])/scale]
            self.draw_stage()

    def _stage_mouse_up(self,event):
        if self.drag_state and self.drag_state.get('kind')=='actor':
            final=deepcopy(self.project)
            self.project=self.drag_state['before']
            if final!=self.project:
                self.snapshot()
                self.project=final
                self.changed()
        self.drag_state=None

    def _stage_pan_begin(self,event):
        self.drag_state={'kind':'pan','x':event.x,'y':event.y,'original':list(self.stage_pan)}

    def _stage_pan_move(self,event):
        if self.drag_state and self.drag_state['kind']=='pan':
            self.stage_pan=[self.drag_state['original'][0]+event.x-self.drag_state['x'],
                            self.drag_state['original'][1]+event.y-self.drag_state['y']]
            self.draw_stage()

    def _stage_wheel(self,event):
        self._stage_wheel_delta(1 if event.delta>0 else -1)

    def _stage_wheel_delta(self,direction):
        self.stage_zoom=max(.35,min(3.5,self.stage_zoom*(1.1 if direction>0 else 1/1.1)))
        self.draw_stage()

    def toggle_stage_focus(self):
        """Allocate enough screen area for pixel-position comparison without hiding timeline permanently."""
        self.update_idletasks()
        height = self.main_split.winfo_height()
        if height < 300:
            return
        self._focused_stage = not self._focused_stage
        self.main_split.sashpos(0, int(height * (0.75 if self._focused_stage else 0.48)))
        self.after_idle(self.fit_stage)

    def fit_stage(self):
        """Show the entire logical game viewport at an exact uniform scale."""
        self.stage_zoom = 1.0
        self.stage_pan = [0.0, 0.0]
        self.draw_stage()

    def load_reference(self):
        path=filedialog.askopenfilename(title='参考画像を選択',filetypes=[('画像','*.png *.jpg *.jpeg *.webp'),('すべて','*.*')])
        if not path:
            return
        try:
            if Image is None:
                raise ValueError('Pillowが必要です。requirements.txtを参照してください。')
            if Path(path).stat().st_size>40*1024*1024:
                raise ValueError('参考画像が40MBを超えています。')
            with Image.open(path) as im:
                if im.width*im.height>16_000_000:
                    raise ValueError('参考画像のピクセル数が上限を超えています。')
                im.verify()
            self.snapshot()
            self.project['editor']['reference_path']=str(Path(path).resolve())
            self.changed()
        except Exception as exc:
            messagebox.showerror('参考画像',f'{exc}')

    def _cancel_selection(self):
        self.drag_state=None
        self.marker_ids.clear()
        if hasattr(self, 'timing_event_tree'):
            self.timing_event_tree.selection_remove(self.timing_event_tree.selection())
        self.draw_timeline()

    def on_exit(self):
        if not self._confirm_discard():
            return
        self._save_ui_preferences()
        if self.autosave_job:
            self.after_cancel(self.autosave_job)
        for job in (getattr(self, 'clock_job', None), getattr(self, 'poll_job', None)):
            if job is not None:
                self.after_cancel(job)
        self.recovery_path.unlink(missing_ok=True)
        self.animation_preview.close()
        self.destroy()


def main():
    app=BattleMotionApp()
    app.mainloop()


if __name__=='__main__':
    main()
