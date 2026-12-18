"""One-window, preview-first Drop editor; no Quest I/O or automatic writes."""
from __future__ import annotations

from decimal import Decimal
import tkinter as tk
from tkinter import ttk
from typing import Any, Mapping

from quest_core import QuestError, count_from_text, ensure_f32, format_decimal, percent_from_text, u32_from_text

MAX_ITEM_SUGGESTIONS = 1500


def parse_drop_form(item_text: str, percent_text: str, count_text: str) -> tuple[str, dict[str, Any]]:
    """Validate user text without silent rounding or coercion."""
    item_id = str(u32_from_text(item_text))
    probability = percent_from_text(percent_text)
    count = count_from_text(count_text)
    return item_id, {"probability": probability, "count": count}


def preview_probability(percent_text: str) -> tuple[str, str]:
    probability = percent_from_text(percent_text)
    stored_value = format_decimal(probability)
    f32_value = format(ensure_f32(probability), ".9g")
    return stored_value, f32_value


class DropEditorDialog(tk.Toplevel):
    """Modal form with live field feedback; Cancel always leaves the document unchanged."""

    def __init__(self, parent: tk.Misc, initial_item: str, initial_percent: str,
                 initial_count: str, item_catalog: Mapping[str, Any] | None = None,
                 existing_item_ids: set[str] | None = None,
                 original_item_id: str | None = None) -> None:
        super().__init__(parent)
        self.title("Drop候補を編集" if original_item_id is not None else "Drop候補を追加")
        self.resizable(False, False)
        self.transient(parent)
        self.result: tuple[str, dict[str, Any]] | None = None
        self.item_catalog = item_catalog or {}
        self.existing_item_ids = existing_item_ids or set()
        self.original_item_id = original_item_id
        self.item_var = tk.StringVar(value=initial_item)
        self.percent_var = tk.StringVar(value=initial_percent)
        self.count_var = tk.StringVar(value=initial_count)
        self.preview_var = tk.StringVar()
        self.item_info_var = tk.StringVar()
        self.error_var = tk.StringVar()
        layout = ttk.Frame(self, padding=16)
        layout.pack(fill="both", expand=True)
        ttk.Label(layout, text="ドロップ候補", font=("", 12, "bold")).grid(
            row=0, column=0, columnspan=3, sticky="w", pady=(0, 10))
        for row, title in ((1, "Item ID"), (3, "確率 (%)"), (6, "個数")):
            ttk.Label(layout, text=title).grid(row=row, column=0, sticky="w", padx=(0, 12), pady=(4, 3))
        options = tuple(sorted(self.item_catalog, key=int))[:MAX_ITEM_SUGGESTIONS]
        self.item_entry = ttk.Combobox(layout, textvariable=self.item_var, values=options, width=23)
        self.item_entry.grid(row=1, column=1, columnspan=2, sticky="ew", pady=(4, 3))
        ttk.Label(layout, textvariable=self.item_info_var, foreground="#475467", wraplength=360).grid(
            row=2, column=1, columnspan=2, sticky="w")
        ttk.Entry(layout, textvariable=self.percent_var, width=15).grid(
            row=3, column=1, sticky="ew", pady=(4, 3))
        percent_actions = ttk.Frame(layout)
        percent_actions.grid(row=3, column=2, sticky="w")
        for value in ("0", "25", "50", "100"):
            ttk.Button(percent_actions, text=f"{value}%", width=5,
                       command=lambda chosen=value: self.percent_var.set(chosen)).pack(side="left", padx=2)
        ttk.Label(layout, textvariable=self.preview_var, foreground="#344054").grid(
            row=4, column=1, columnspan=2, sticky="w", pady=(0, 6))
        ttk.Label(layout, text="確率は%で入力し、Quest JSONでは0～1の数値として保存します。",
                  foreground="#475467", wraplength=360).grid(
            row=5, column=0, columnspan=3, sticky="w", pady=(0, 10))
        ttk.Entry(layout, textvariable=self.count_var, width=15).grid(
            row=6, column=1, columnspan=2, sticky="ew", pady=4)
        ttk.Label(layout, text="1回の当選で獲得する個数です。個数が10でもドロップは1枠です。",
                  foreground="#475467", wraplength=380).grid(
            row=7, column=0, columnspan=3, sticky="w", pady=(0, 10))
        ttk.Label(layout, textvariable=self.error_var, foreground="#ae302a", wraplength=390).grid(
            row=8, column=0, columnspan=3, sticky="w", pady=(0, 10))
        actions = ttk.Frame(layout)
        actions.grid(row=9, column=0, columnspan=3, sticky="e")
        ttk.Button(actions, text="キャンセル (Esc)", command=self.destroy).pack(side="left", padx=4)
        self.apply_button = ttk.Button(actions, text="確定 (Enter)", command=self._commit)
        self.apply_button.pack(side="left")
        layout.columnconfigure(1, weight=1)
        for variable in (self.item_var, self.percent_var, self.count_var):
            variable.trace_add("write", self._update)
        self.bind("<Escape>", lambda _event: self.destroy())
        self.bind("<Return>", lambda _event: self._commit() if "disabled" not in self.apply_button.state() else None)
        self.protocol("WM_DELETE_WINDOW", self.destroy)
        self._update()
        self.after_idle(self.item_entry.focus_set)

    def _update(self, *_args: Any) -> None:
        item_text = self.item_var.get()
        try:
            item_id = str(u32_from_text(item_text))
            catalog = self.item_catalog.get(item_id)
            self.item_info_var.set(
                "参考名: " + str(catalog.get("display_name", "(名称なし)"))
                if isinstance(catalog, dict) else "Itemマスター未照合（IDだけで登録できます）")
        except QuestError:
            self.item_info_var.set("IDは0～4294967295の整数です。")
        try:
            probability = preview_probability(self.percent_var.get())
            self.preview_var.set(f"JSON出力: {probability[0]}   /   f32変換値: {probability[1]}")
        except QuestError:
            self.preview_var.set("確率を0～100%の範囲で指定してください。")
        try:
            item_id, _ = parse_drop_form(item_text, self.percent_var.get(), self.count_var.get())
            if item_id in self.existing_item_ids and item_id != self.original_item_id:
                raise QuestError(f"Item ID {item_id} はすでにこの敵へ登録されています。")
        except QuestError as exc:
            self.error_var.set(str(exc))
            self.apply_button.state(["disabled"])
        else:
            self.error_var.set("")
            self.apply_button.state(["!disabled"])

    def _commit(self) -> None:
        if "disabled" in self.apply_button.state():
            return
        self.result = parse_drop_form(self.item_var.get(), self.percent_var.get(), self.count_var.get())
        self.destroy()


def edit_drop_dialog(parent: tk.Misc, initial_item: str, initial_percent: str,
                     initial_count: str, catalog: Mapping[str, Any] | None,
                     existing_item_ids: set[str], original_item_id: str | None = None
                     ) -> tuple[str, dict[str, Any]] | None:
    dialog = DropEditorDialog(parent, initial_item, initial_percent, initial_count,
                              catalog, existing_item_ids, original_item_id)
    dialog.grab_set()
    parent.wait_window(dialog)
    return dialog.result
