"""Sample the client area of the active Qt style. KWin owns the actual decoration."""
import base64
import configparser
import json
import os
from pathlib import Path
import pwd
import sys


def desktop():
    env = dict(os.environ)
    home = pwd.getpwuid(os.getuid()).pw_dir
    if env.get("HOME") != home:
        env["HOME"] = home
        for name in ("XDG_CONFIG_HOME", "XDG_DATA_HOME", "XDG_CACHE_HOME"):
            env.pop(name, None)
    return env


def read(path):
    config = configparser.RawConfigParser(strict=False)
    config.read(path, encoding="utf-8")
    return config


def stamp(path):
    try:
        s = path.stat()
        return str(path), s.st_ino, s.st_size, s.st_mtime_ns
    except OSError:
        return str(path), None


def simple(s):
    return s if s not in (".", "..") and "/" not in s and "\\" not in s and len(s) <= 160 else ""


def settings(env):
    home = Path(env["HOME"])
    root = Path(env.get("XDG_CONFIG_HOME") or home/".config")
    dirs = [Path(env.get("XDG_DATA_HOME") or home/".local/share")]
    dirs += [Path(x) for x in (env.get("XDG_DATA_DIRS") or "/usr/local/share:/usr/share").split(":") if x.startswith("/")]
    globals_file = root/"kdeglobals"
    # Plasma stores inherited settings separately from explicit overrides.
    inherited = root/"kdedefaults/kdeglobals"
    config = read(inherited)
    config.read(globals_file, encoding="utf-8")
    look = simple(config.get("KDE", "LookAndFeelPackage", fallback="").strip())
    requested = config.get("KDE", "widgetStyle", fallback="").strip()
    tracked = [globals_file, inherited, root/"kwinrc", root/"kdedefaults/kwinrc"]
    defaults_config = configparser.RawConfigParser(strict=False)
    if look:
        for directory in dirs:
            defaults = directory/"plasma/look-and-feel"/look/"contents/defaults"
            tracked.append(defaults)
            if defaults.is_file():
                defaults_config = read(defaults)
                # A global theme supplies defaults, never overrides explicit choices.
                for section, key in (("Icons", "Theme"), ("General", "ColorScheme"), ("General", "font")):
                    value = defaults_config.get("kdeglobals][" + section, key, fallback="")
                    if value and not config.has_option(section, key):
                        if not config.has_section(section):
                            config.add_section(section)
                        config.set(section, key, value)
                requested = requested or defaults_config.get("kdeglobals][KDE", "widgetStyle", fallback="").strip()
                break
    style = simple(requested or env.get("QT_STYLE_OVERRIDE", "") or "Breeze")
    # The style and decoration are independent selections, including
    # combinations such as Darkly widgets with Klassy decorations.
    name = style.casefold() or "breeze"
    for path in dict.fromkeys(("breezerc", "darklyrc", "klassy/klassyrc", name+"rc", name+"/"+name+"rc")):
        tracked.extend([root/path, root/"kdedefaults"/path])
    scheme = simple(config.get("General", "ColorScheme", fallback=defaults_config.get(
        "kdeglobals][General", "ColorScheme", fallback="")).strip())
    config.scheme_path = None
    if scheme:
        for directory in dirs:
            colors = directory/"color-schemes"/(scheme+".colors")
            tracked.append(colors)
            if colors.is_file():
                # Explicit Plasma overrides and accent colours take precedence.
                # Import only colour groups, never unrelated package settings.
                if not any(config.has_option(group, "BackgroundNormal")
                           for group in ("Colors:Header", "Colors:Window")):
                    # Qt styles query KColorScheme in addition to QPalette.
                    # A global theme may only supply the scheme name.
                    config.scheme_path = colors
                palette = read(colors)
                for group in palette.sections():
                    if group.startswith("Colors:") or group == "WM":
                        if not config.has_section(group):
                            config.add_section(group)
                        for field, value in palette.items(group):
                            if not config.has_option(group, field):
                                config.set(group, field, value)
                break
    theme = ""
    kv_file = None
    if style.casefold() in {"kvantum", "kvantum-dark"}:
        folder = root/"Kvantum"
        choice = folder/"kvantum.kvconfig"
        tracked.append(choice)
        theme = simple(read(choice).get("General", "theme", fallback="").strip())
        for name in dict.fromkeys([theme, theme.rstrip("#")]):
            if not name:
                continue
            for parent in [folder] + [d/"Kvantum" for d in dirs] + [home/".themes"/name, *(d/"themes"/name for d in dirs)]:
                for sub in (name, "Kvantum"):
                    path = parent/sub
                    cfg = path/(name+".kvconfig")
                    tracked.extend([cfg, path/(name+".svg"), path/(name+".svgz")])
                    if kv_file is None and cfg.is_file():
                        kv_file = cfg
    return (style, theme, look, tuple(map(stamp, tracked))), config, read(kv_file) if kv_file else None


def header_profiles(app, window, profile, style):
    """Sample the native client header in each state without mapping a desktop window."""
    from PySide6.QtGui import QImage
    from PySide6.QtWidgets import QToolBar, QWidget

    if app.platformName() != "offscreen":
        return profile
    root = Path(os.environ.get("XDG_CONFIG_HOME") or Path.home()/".config")
    # Never derive client alpha from menu, sidebar or decoration opacity.
    # Klassy applies its own ApplyOpacityToHeader policy as it paints.
    blur = style.casefold() == "darkly"
    if style.casefold() == "klassy":
        options = read(root/"kdedefaults/klassy/klassyrc")
        options.read(root/"klassy/klassyrc", encoding="utf-8")
        blur = options.getboolean("TitleBarOpacity", "BlurTransparentTitleBars", fallback=True)

    toolbar = QToolBar()
    toolbar.setMovable(False)
    toolbar.addAction("A")
    window.addToolBar(toolbar)

    def sample():
        app.processEvents()
        if not toolbar.isVisible() or toolbar.height() < 3:
            return profile.copy()
        # Rendering the bar alone loses the maximized-window rule in Klassy.
        # Read a blank spot in the complete header, clear of glyphs and borders.
        im = QImage(window.size(), QImage.Format_ARGB32_Premultiplied)
        im.fill(0)
        window.render(im)
        pos = toolbar.geometry().center()
        color = im.pixelColor(pos)
        if not color.alpha():
            return profile.copy()
        return dict(profile, window=color.name(), alpha=color.alpha(),
                    text=toolbar.palette().windowText().color().name(),
                    blur=blur and color.alpha() < 255)

    window.show()
    active = sample()
    other = QWidget()
    other.show()
    inactive = sample()
    other.hide()
    window.showMaximized()
    window.activateWindow()
    maximized = sample()
    window.hide()
    return dict(active, inactive=inactive, maximized=maximized)


def selected_tab(window):
    """Render just Qt's tab shape, without text, close buttons or a second background."""
    from PySide6.QtCore import QRect
    from PySide6.QtGui import QImage, QPainter
    from PySide6.QtWidgets import QStyle, QStyleOptionTab, QTabBar
    strip = QTabBar(window)
    strip.setDocumentMode(True)
    strip.setExpanding(False)
    for _ in range(3):
        strip.addTab("")
    strip.setCurrentIndex(1)
    strip.ensurePolished()
    option = QStyleOptionTab()
    strip.initStyleOption(option, 1)
    option.rect = QRect(0, 0, 128, 32)
    option.state |= QStyle.State_Selected | QStyle.State_Active | QStyle.State_Enabled
    option.state &= ~(QStyle.State_MouseOver | QStyle.State_HasFocus)
    image = QImage(option.rect.size(), QImage.Format_ARGB32_Premultiplied)
    image.fill(0)
    painter = QPainter(image)
    try:
        strip.style().drawControl(QStyle.CE_TabBarTabShape, option, painter, strip)
    finally:
        painter.end()
        strip.hide()
    # Eight samples per side preserve corners. The stretchable centre
    # carries the style's gradient or indicator at any measured tab width.
    columns = (*range(8), 64, *range(120, 128))
    if not any(image.pixelColor(x, y).alpha() for x in columns for y in range(32)):
        return ""
    return b"".join(image.pixel(x, y).to_bytes(4, "little") for y in range(32) for x in columns).hex()


def apply_style(app, selection, config, kv, *, panel=False):
    """Use the same style and palette in the isolated probe and our own dialog."""
    from PySide6.QtGui import QColor, QPalette, QFont
    from PySide6.QtWidgets import QStyleFactory

    requested = selection[0]
    if config.scheme_path:
        app.setProperty("KDE_COLOR_SCHEME_PATH", str(config.scheme_path))
    style = QStyleFactory.create(requested)
    if style is not None:
        app.setStyle(style)
    elif panel:
        style = app.style()
    else:
        raise ValueError("Install the selected Qt 6 widget style")
    pal = style.standardPalette()
    for role, group, field, key in [
        ("Window", "Window", "BackgroundNormal", "window"),
        ("WindowText", "Window", "ForegroundNormal", "window.text"),
        ("Text", "View", "ForegroundNormal", "text"),
        ("Base", "View", "BackgroundNormal", "base"),
        ("Button", "Button", "BackgroundNormal", "button"),
        ("ButtonText", "Button", "ForegroundNormal", "button.text"),
        ("Highlight", "Selection", "BackgroundNormal", "highlight"),
        ("HighlightedText", "Selection", "ForegroundNormal", "highlight.text"),
    ]:
        value = kv.get("GeneralColors", key+".color", fallback="") if kv else ""
        # Kvantum stores #RRGGBBAA. QColor parses #AARRGGBB.
        if len(value) == 9 and value.startswith("#"):
            value = "#" + value[-2:] + value[1:7]
        value = value or config.get("Colors:"+group, field, fallback="")
        parts = value.split(",")
        col = QColor(*map(int, parts[:3])) if len(parts) in (3,4) and all(v.isdigit() and int(v)<=255 for v in parts) else QColor(value)
        if col.isValid():
            pal.setColor(getattr(QPalette.ColorRole, role), col)
    if panel:
        # Some SVG styles specify the button highlight as their Button
        # role. A fallback Qt control still needs legible text.
        for bg, fg in ((pal.button(), QPalette.ButtonText), (pal.base(), QPalette.Text)):
            light = bg.color().lightness()
            if abs(pal.color(fg).lightness() - light) < 70:
                pal.setColor(fg, QColor("#161616" if light > 127 else "#f5f5f5"))
    app.setPalette(pal)
    font = QFont()
    spec = config.get("General", "font", fallback="")
    if spec and font.fromString(spec):
        app.setFont(font)
    return style, pal


def render(profile=False):
    from PySide6.QtCore import Qt, QByteArray, QBuffer, QIODevice, QPoint
    from PySide6.QtGui import QRegion, QImage, QPainter
    from PySide6.QtWidgets import (QApplication, QWidget, QPushButton, QCheckBox,
                                  QProgressBar, QLineEdit, QStyle, QStyleOption, QMainWindow)
    selection, config, kv = settings(os.environ)
    requested, theme, look, _ = selection
    app = QApplication(["guesthouse-style-preview"])
    app.setApplicationName("Guesthouse Style Preview")
    style, pal = apply_style(app, selection, config, kv)
    window = QMainWindow()
    window.resize(480, 272)
    window.ensurePolished()
    def image(w, h):
        im = QImage(w,h,QImage.Format_ARGB32_Premultiplied)
        im.fill(Qt.transparent)
        return im

    def png(im):
        raw = QByteArray()
        buf = QBuffer(raw)
        buf.open(QIODevice.WriteOnly)
        im.save(buf, "PNG")
        return base64.b64encode(bytes(raw)).decode()

    # Only the window background can be translucent. Let the style paint
    # it once, without tinting controls or copying the parent behind them.
    material = image(window.width(), window.height())
    if kv and kv.getboolean("%General","translucent_windows",fallback=False):
        window.setAttribute(Qt.WA_TranslucentBackground)
        opt = QStyleOption()
        opt.initFrom(window)
        painter = QPainter(material)
        style.drawPrimitive(QStyle.PE_Widget, opt, painter, window)
        painter.end()
    if not material.pixelColor(240,136).alpha():
        fallback = pal.window().color()
        if kv and kv.getboolean("%General", "translucent_windows", fallback=False):
            # Use the theme's own colour and coverage if PE_Widget is empty.
            # Fill with QColor, not straight alpha in a premultiplied image.
            fallback.setAlpha(max(1, fallback.alpha()))
        else:
            fallback.setAlpha(255)
        material.fill(fallback)
    if profile:
        bg = material.pixelColor(240,136)
        blur = bool(kv and kv.getboolean("%General", "blurring", fallback=False))
        colors = dict(window=bg.name(), alpha=bg.alpha(), blur=blur and bg.alpha() < 255,
                      text=pal.windowText().color().name(), button=pal.button().color().name(),
                      accent=pal.highlight().color().name(), base=pal.base().color().name())
        result = (colors if requested.casefold() in {"kvantum", "kvantum-dark"}
                  else header_profiles(app, window, colors, requested))
        result["tab"] = selected_tab(window)
        return result
    parts = {"surface": png(material)}
    def draw(name, widget, width, height):
        widget.setParent(window)
        widget.resize(width,height)
        widget.ensurePolished()
        canvas = image(width,height)
        widget.render(canvas, QPoint(), QRegion(), QWidget.RenderFlag.DrawChildren)
        parts[name] = png(canvas)
    for i in (0,1):
        check = QCheckBox("Mostrar detalles")
        check.setChecked(bool(i))
        draw("check"+str(i), check, 212, 32)
        button = QPushButton("Aplicar")
        button.setDown(bool(i))
        draw("button"+str(i), button, 124, 36)
    edit = QLineEdit(theme or requested)
    edit.setReadOnly(True)
    draw("field", edit, 416, 36)
    for i in (30, 75):
        bar = QProgressBar()
        bar.setValue(i)
        draw("progress"+str(i), bar, 416, 30)
    return dict(style=requested, theme=theme, globalTheme=look,
                alpha=material.pixelColor(240,136).alpha(), text=pal.windowText().color().name(),
                background=pal.window().color().name(), accent=pal.highlight().color().name(), parts=parts)


if __name__ == "__main__":
    print(json.dumps(render("--profile" in sys.argv), ensure_ascii=True, separators=(",", ":")))
