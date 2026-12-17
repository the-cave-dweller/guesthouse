"""One desktop chooser for Explorer and Dolphin. Never run a supplied command."""
import os
import subprocess
import sys
from pathlib import Path

import defaults
import plasma


def labels():
    from visibility import spanish
    if spanish():
        return "Abrir con", "Más aplicaciones de Windows…", "Cancelar"
    return "Open with", "More Windows apps…", "Cancel"


def options(path, windows):
    ext = path.suffix.lower()[1:]
    mime = plasma.TYPES[ext]
    preferred = defaults.handler("." + ext) if ext in defaults.FILES else None
    local = defaults.alternatives(mime, preferred)
    guest = {key: description for key, (description, types) in plasma.APPS.items()
             if key in windows and key not in ("run", "choose") and ext in types.split()}
    if "choose" in windows:
        guest["choose"] = labels()[1]
    return local, guest


def select(path, machine, local, guest):
    title, _, cancel = labels()
    es = title == "Abrir con"
    ext = path.suffix.lower()
    can_prefer = ext in defaults.TYPES and "choose" in guest and bool(local)
    always = (f"Predeterminada para {ext} en Windows…" if es else f"Set as Windows default for {ext}…")
    hint = (f"Confirma la aplicación para {ext} en Configuración de Windows." if es else
            f"Confirm the app for {ext} in Windows Settings.")
    rows = [
        ("Linux (Plasma)", [(key, app.get_display_name(), app.get_icon()) for key, app in local.items()]),
        (f"Windows ({machine})", [(key, name, None) for key, name in guest.items()]),
    ]
    try:
        from PySide6.QtCore import Qt, QSize
        from PySide6.QtGui import QIcon
        from PySide6.QtWidgets import (QApplication, QDialog, QHBoxLayout, QLabel,
                                       QListWidget, QListWidgetItem, QPushButton, QVBoxLayout)
    except ImportError:
        values = [(index, key, group + "   ·   " + name) for index, (group, items) in enumerate(rows)
                  for key, name, _ in items]
        if can_prefer:
            values.extend((2, key, always + "   ·   " + app.get_display_name()) for key, app in local.items())
        args = [arg for i, (_, _, name) in enumerate(values) for arg in (str(i), name)]
        result = subprocess.run(["kdialog", "--title", title, "--menu", path.name, *args],
                                stdout=subprocess.PIPE, text=True)
        if not result.returncode and result.stdout.strip().isdecimal():
            return values[int(result.stdout)][:2]
        return None
    app = QApplication.instance() or QApplication([sys.argv[0]])
    if not QIcon.themeName():
        QIcon.setThemeName("breeze")
    dialog = QDialog()
    dialog.setWindowTitle(title)
    dialog.setWindowIcon(QIcon.fromTheme("document-open"))
    layout = QVBoxLayout(dialog)
    layout.setContentsMargins(18, 16, 18, 14)
    layout.setSpacing(12)
    file = QLabel(path.name)
    font = file.font()
    font.setBold(True)
    file.setFont(font)
    file.setTextFormat(Qt.PlainText)
    file.setWordWrap(True)
    layout.addWidget(file)
    columns = QHBoxLayout()
    columns.setSpacing(14)
    layout.addLayout(columns)
    picked = []

    views = []
    open_button = QPushButton("Abrir" if es else "Open")
    open_button.setEnabled(False)
    open_button.setDefault(True)
    prefer = QPushButton(always)
    prefer.setEnabled(False)
    prefer.setAutoDefault(False)
    prefer.setToolTip(hint)

    def highlight(index, item):
        if item is not None:
            views[1 - index].setCurrentRow(-1)
            open_button.setEnabled(True)
            prefer.setEnabled(index == 0 and can_prefer)

    def choose(as_default=False):
        for index, view in enumerate(views):
            item = view.currentItem()
            if item and not picked and (not as_default or (index == 0 and can_prefer)):
                picked.append((2 if as_default else index, item.data(Qt.UserRole)))
                dialog.accept()

    for index, (group, items) in enumerate(rows):
        column = QVBoxLayout()
        columns.addLayout(column)
        column.addWidget(QLabel(group))
        view = QListWidget()
        view.setSpacing(4)
        view.setAlternatingRowColors(True)
        view.setAccessibleName(group)
        view.setMinimumHeight(max(4, min(9, len(items))) * (max(24, view.fontMetrics().height()) + 10))
        view.setIconSize(QSize(24, 24))
        view.setHorizontalScrollBarPolicy(Qt.ScrollBarAlwaysOff)
        view.setMinimumWidth(view.fontMetrics().horizontalAdvance("M" * 21))
        view.setTextElideMode(Qt.ElideRight)
        for key, name, icon in items:
            names = icon.get_names() if hasattr(icon, "get_names") else (plasma.app_icon(key),)
            image = QIcon.fromTheme("application-x-executable" if index == 0 else "computer")
            for candidate in names:
                if QIcon.hasThemeIcon(candidate):
                    image = QIcon.fromTheme(candidate)
                    break
            item = QListWidgetItem(image, name, view)
            item.setData(Qt.UserRole, key)
        views.append(view)
        view.currentItemChanged.connect(lambda item, old, side=index: highlight(side, item))
        view.itemActivated.connect(lambda item: choose())
        column.addWidget(view)
    buttons = QHBoxLayout()
    if can_prefer:
        buttons.addWidget(prefer)
        prefer.clicked.connect(lambda: choose(True))
    buttons.addStretch()
    buttons.addWidget(open_button)
    open_button.clicked.connect(lambda: choose())
    button = QPushButton(cancel)
    button.setAutoDefault(False)
    button.clicked.connect(dialog.reject)
    buttons.addWidget(button)
    layout.addLayout(buttons)
    if local:
        views[0].setCurrentRow(0)
    elif guest:
        views[1].setCurrentRow(0)
    if dialog.exec() and picked:
        return picked[0]
    return None


def browse(machine, path, windows, current=lambda: True):
    from gi.repository import Gio
    if not plasma.valid_document(path, "choose"):
        raise ValueError
    before = path.stat()
    local, guest = options(path, windows)
    choice = select(path, machine, local, guest)
    if choice is None:
        return
    side, key = choice
    now = path.stat()
    if (not current() or not plasma.valid_document(path, "choose")
            or not os.path.samestat(before, now) or before.st_ctime_ns != now.st_ctime_ns):
        raise ValueError("File changed during selection")
    if side == 1 and key in guest:
        return plasma.request(plasma.identity(machine), key, str(path), fallback=False)
    if side in (0, 2) and key in local:
        refreshed, _ = options(path, windows)
        if key in refreshed and refreshed[key].equal(local[key]):
            if side == 2:
                if "choose" not in windows or path.suffix.lower() not in defaults.TYPES:
                    raise ValueError
                return plasma.request(plasma.identity(machine), "choose", str(path),
                                      prefer=defaults.app_id(key), fallback=False)
            return refreshed[key].launch([Gio.File.new_for_path(str(path))], None)
    raise ValueError("Application changed during selection")


if __name__ == "__main__":
    try:
        browse(sys.argv[1], Path(sys.argv[2]), sys.argv[3:])
    except Exception:
        error = ("No se pudo abrir la selección. Revisa el archivo y la aplicación."
                 if labels()[0] == "Abrir con" else "Could not open the selection. Check the file and application.")
        plasma.dialog("--error", error)
        sys.exit(1)
