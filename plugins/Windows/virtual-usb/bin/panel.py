"""Per-session device picker and privacy indicator for Windows."""
from concurrent.futures import ThreadPoolExecutor
import os

from PySide6.QtCore import QLocale, QRectF, Qt, QTimer, Signal
from PySide6.QtGui import QColor, QIcon, QPainter, QPen, QPixmap
from PySide6.QtWidgets import (QApplication, QComboBox, QDialog, QGridLayout, QHBoxLayout, QLabel,
                               QMenu, QPushButton, QSizePolicy, QSystemTrayIcon, QVBoxLayout)

import sources


def _spanish():
    for key in ("LANGUAGE", "LC_ALL", "LC_MESSAGES", "LANG"):
        code = os.getenv(key, "").split(":")[0].split(".")[0]
        if code and code not in ("C", "POSIX"):
            return code.lower().split("_")[0].split("-")[0] == "es"
    return QLocale.system().language() == QLocale.Spanish


def _label(text):
    label = QLabel(text)
    label.setTextFormat(Qt.PlainText)
    label.setWordWrap(True)
    return label


def _device_icon(kind):
    icon = QIcon.fromTheme("audio-input-microphone" if kind == "mic" else "camera-web")
    if not icon.isNull():
        return icon
    # Minimal themes still need a recognizable privacy indicator.
    pixmap = QPixmap(96, 96)
    pixmap.fill(Qt.transparent)
    painter = QPainter(pixmap)
    painter.setRenderHint(QPainter.Antialiasing)
    painter.scale(4, 4)
    painter.setPen(QPen(QApplication.palette().windowText().color(), 2, Qt.SolidLine, Qt.RoundCap))
    if kind == "mic":
        painter.drawRoundedRect(QRectF(9, 2, 6, 12), 3, 3)
        painter.drawArc(QRectF(5, 4, 14, 14), 180 * 16, 180 * 16)
        painter.drawLine(12, 18, 12, 22)
    else:
        painter.drawEllipse(QRectF(4, 2, 16, 16))
        painter.drawEllipse(QRectF(9, 7, 6, 6))
        painter.drawLine(5, 21, 19, 21)
    painter.end()
    return QIcon(pixmap)


def _activity_icon(icon):
    marked = QIcon()
    for size in (16, 22, 24, 32, 48, 64):
        pixmap = icon.pixmap(size, size)
        if pixmap.isNull():
            continue
        painter = QPainter(pixmap)
        painter.setRenderHint(QPainter.Antialiasing)
        painter.scale(pixmap.deviceIndependentSize().width() / 24, pixmap.deviceIndependentSize().height() / 24)
        painter.setPen(QPen(QColor("white"), 1.3))
        painter.setBrush(QColor("#d71938"))
        painter.drawEllipse(QRectF(13, 1, 10, 10))
        painter.end()
        marked.addPixmap(pixmap)
    return marked


class Panel(QDialog):
    _changed = Signal(str, object, str, str)
    _open = Signal()

    def __init__(self, machine, connect_source, disconnect_source):
        super().__init__()
        self.connect_source = connect_source
        self.disconnect_source = disconnect_source
        spanish = _spanish()
        self.text = tr = lambda es, en: es if spanish else en
        self.names = {"mic": tr("Micrófono", "Microphone"), "camera": tr("Cámara", "Camera")}
        self.states = {
            "idle": tr("Sin compartir", "Not shared"),
            "connecting": tr("Conectando…", "Connecting…"),
            "ready": tr("En espera de Windows", "Shared · Waiting for Windows"),
            "active": tr("En uso por Windows", "In use by Windows"),
            "error": tr("No se pudo conectar", "Could not connect"),
        }
        self.pool = ThreadPoolExecutor(max_workers=1, thread_name_prefix="device-list")
        self.future = None
        self.timer = QTimer(self)
        self.timer.setInterval(40)
        self.timer.timeout.connect(self._finish_scan)
        QApplication.instance().aboutToQuit.connect(self._shutdown)
        self._changed.connect(self._apply)
        self._open.connect(self._show)
        self.inventory = []
        self.rows = {}
        self.icons = {kind: _device_icon(kind) for kind in self.names}
        self.device_labels = {}
        self.current = {}
        self.stop_actions = {}

        title = tr("Cámara y micrófono", "Camera and microphone") + " · " + machine
        self.setWindowTitle(title)
        self.setWindowIcon(self.icons["camera"])
        self.setMinimumWidth(self.fontMetrics().horizontalAdvance("M") * 38)
        layout = QVBoxLayout(self)
        layout.setSpacing(14)
        layout.addWidget(_label(tr(
            "Comparte una fuente de PipeWire por tipo. Se abre cuando Windows la solicita, incluso en una vista previa. "
            "El hardware permanece en Linux.",
            "Share one PipeWire source of each type. Capture starts on a Windows request, including previews. "
            "The hardware stays in Linux.")))
        grid = QGridLayout()
        grid.setColumnStretch(1, 1)
        layout.addLayout(grid)
        self.tray = QSystemTrayIcon(self)
        self.menu = QMenu(self)
        self.menu.addAction(title.replace("&", "&&")).triggered.connect(self.show_picker)
        self.menu.addSeparator()
        for index, kind in enumerate(self.names):
            name = self.names[kind]
            picture = QLabel()
            picture.setPixmap(self.icons[kind].pixmap(24, 24))
            header = _label(name)
            font = header.font()
            font.setBold(True)
            header.setFont(font)
            select = QComboBox()
            select.setAccessibleName(name)
            select.setSizeAdjustPolicy(QComboBox.AdjustToMinimumContentsLengthWithIcon)
            select.setSizePolicy(QSizePolicy.Expanding, QSizePolicy.Fixed)
            device = _label("")
            self.device_labels[kind] = device
            button = QPushButton()
            button.setAutoDefault(False)
            status = _label("")
            grid.addWidget(picture, index * 3, 0, 2, 1, Qt.AlignTop)
            grid.addWidget(header, index * 3, 1, 1, 2)
            grid.addWidget(select, index * 3 + 1, 1)
            grid.addWidget(device, index * 3 + 1, 1)
            grid.addWidget(button, index * 3 + 1, 2)
            grid.addWidget(status, index * 3 + 2, 1, 1, 2)
            self.rows[kind] = select, button, status
            self.current[kind] = None, "idle", ""
            button.clicked.connect(lambda _, k=kind: self._click(k))
            select.currentIndexChanged.connect(lambda _, k=kind: self._enable(k))
            action = self.menu.addAction(tr("Desconectar ", "Disconnect ") + name.lower())
            action.triggered.connect(lambda _, k=kind: self._disconnect(k))
            self.stop_actions[kind] = action
            self._render(kind)
        self.tray.setContextMenu(self.menu)
        self.tray.activated.connect(self._activate)
        layout.addWidget(_label(tr(
            "Se excluyen fuentes protegidas, exclusivas o sin verificar. Cerrar el panel mantiene el permiso. "
            "Usa Desconectar aquí o en la bandeja para retirarlo.",
            "Protected, exclusive and unverified sources are hidden. Closing this panel keeps sharing enabled. "
            "Use Disconnect here or in the tray to stop sharing.")))
        controls = QHBoxLayout()
        self.refresh = QPushButton(QIcon.fromTheme("view-refresh"), tr("Actualizar", "Refresh"))
        self.refresh.setAutoDefault(False)
        self.refresh.clicked.connect(self._scan)
        controls.addWidget(self.refresh)
        controls.addStretch()
        close = QPushButton(tr("Cerrar", "Close"))
        close.clicked.connect(self.close)
        controls.addWidget(close)
        layout.addLayout(controls)

    def show_picker(self):
        self._open.emit()

    def _show(self):
        self._scan()
        self.showNormal()
        self.raise_()
        self.activateWindow()

    def _scan(self):
        if self.future is not None:
            return
        self.future = self.pool.submit(sources.discover)
        self.refresh.setEnabled(False)
        for kind in self.rows:
            self._render(kind)
        self.timer.start()

    def _finish_scan(self):
        if self.future is None or not self.future.done():
            return
        self.timer.stop()
        self.inventory = [] if self.future.exception() else self.future.result()
        self.future = None
        self.refresh.setEnabled(True)
        for kind in self.rows:
            self._render(kind)

    def update_state(self, kind, source, state, message=""):
        self._changed.emit(kind, source, state, message)

    def _apply(self, kind, source, state, message):
        if kind not in self.rows or state not in self.states or (source and source.kind != kind):
            return
        if self.current[kind] == (source, state, message):
            return
        self.current[kind] = source, state, message
        self._render(kind)
        sharing = []
        active = None
        for key, (device, mode, _) in self.current.items():
            connected = device is not None and mode in ("ready", "active")
            self.stop_actions[key].setVisible(connected)
            if connected:
                sharing.append(self.names[key] + " · " + self._name(device) + " · " + self.states[mode])
                if mode == "active":
                    active = key
        if sharing:
            icon = self.icons[active or ("camera" if self.stop_actions["camera"].isVisible() else "mic")]
            self.tray.setIcon(_activity_icon(icon) if active else icon)
            self.tray.setToolTip("\n".join([self.windowTitle(), *sharing]))
        self.tray.setVisible(bool(sharing))

    def _name(self, source):
        # Source labels have a generated English suffix. Keep the hardware
        # name intact and avoid duplicating the device type in the picker.
        name = source.name.removesuffix(" microphone" if source.kind == "mic" else " camera")
        if name == "Built-in" and source.kind == "mic":
            name = self.text("Micrófono integrado", "Built-in microphone")
        matches = [s for s in self.inventory if s.kind == source.kind and s.name == source.name]
        if len(matches) > 1 and source in matches:
            return f"{name} ({matches.index(source) + 1})"
        return name or source.name

    def _message(self, mode, message):
        tr = self.text
        if mode == "error":
            if "no longer available" in message:
                return tr("El dispositivo ya no está disponible. Actualiza la lista.",
                          "The device is no longer available. Refresh the list.")
            if message.startswith("Virtual USB is not ready"):
                return tr("Vuelve a intentarlo cuando Windows esté en marcha.",
                          "Try again when Windows is running.")
            if any(word in message for word in ("PipeWire", "GStreamer", "virtual media", "Virtual USB", "Errno")):
                return tr("No se pudo compartir el dispositivo. Actualiza la lista y vuelve a intentarlo.",
                          "Could not share the device. Refresh the list and try again.")
        return message or self.states[mode]

    def _render(self, kind):
        tr = self.text
        source, mode, message = self.current[kind]
        select, button, status = self.rows[kind]
        device = self.device_labels[kind]
        device.setText(self._name(source) if source else "")
        device.setVisible(source is not None)
        select.setVisible(source is None)
        select.clear()
        if not source:
            options = [s for s in self.inventory if s.kind == kind] if not self.future else []
            for item in options:
                select.addItem(self._name(item), item)
            placeholder = tr("Elige un dispositivo", "Choose a device")
            if self.future:
                placeholder = tr("Buscando dispositivos…", "Looking for devices…")
            elif not options:
                placeholder = tr("Sin dispositivos disponibles", "No devices available")
            select.setPlaceholderText(placeholder)
            select.setCurrentIndex(-1)
        select.setEnabled(not source and select.count() > 0)
        button.setText(tr("Desconectar", "Disconnect") if source else tr("Compartir", "Share"))
        font = status.font()
        font.setBold(mode == "active")
        status.setFont(font)
        status.setText(self._message(mode, message))
        self._enable(kind)

    def _enable(self, kind):
        select, button, _ = self.rows[kind]
        button.setEnabled(self.current[kind][0] is not None or select.currentData() is not None)

    def _click(self, kind):
        if self.current[kind][0]:
            self._disconnect(kind)
            return
        select, _, _ = self.rows[kind]
        source = select.currentData()
        if not self.future and source in self.inventory and source.kind == kind:
            self.connect_source(source)

    def _disconnect(self, kind):
        if self.current[kind][0]:
            self.disconnect_source(kind)

    def _activate(self, reason):
        if reason in (QSystemTrayIcon.Trigger, QSystemTrayIcon.DoubleClick):
            self.show_picker()

    def _shutdown(self):
        self.timer.stop()
        self.pool.shutdown(wait=False, cancel_futures=True)
        self.tray.hide()
