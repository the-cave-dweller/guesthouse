"""Select local physical PipeWire sources without opening any capture device."""
from collections import Counter
from dataclasses import dataclass, field
from functools import lru_cache
from hashlib import blake2s
import json
import os
from pathlib import Path
import re
import subprocess


_SYS = Path("/sys")
_PROC = Path("/proc")
_BIN = Path("/usr/bin")
_USB = re.compile(r"[0-9]+-[0-9]+(?:\.[0-9]+)*")
# Tracking cameras and lens boards in SpatialHub's supported monitor table.
_TRACKING = {"04e8:20d7", "354b:0116", "354b:0118",
             "04f2:b70c", "04f2:b779", "04f2:b7f4"}
_DISPLAY = re.compile(r"odyssey|g90xf|gcreader|spatial[\W_]*(?:hub|labs)|"
                      r"3d[\W_]*stereo|(?:eye|head)[\W_]*track", re.I)
_UNSAFE = re.compile(r"game[\W_]*pad|joystick|controller|dualsense|dualshock|xbox|"
                     r"playstation|monitor|loopback|virtual|remap|stereo[\W_]*mix", re.I)
_BAD = (OSError, RuntimeError, ValueError, TypeError, KeyError, AttributeError, StopIteration)


@dataclass(frozen=True)
class Source:
    key: str
    name: str
    kind: str
    target: str  # PipeWire object.serial, never a global id or the default source
    _binding: str = field(default="", repr=False)
    encoding: str = "raw"


def _require(ok):
    if not ok:
        raise ValueError("Unverified source")


def _number(value):
    text = str(value)
    _require(re.fullmatch(r"0|[1-9][0-9]{0,19}", text) and int(text) < 2**64)
    return text


def _hash(*fields):
    return blake2s(json.dumps(fields).encode(), digest_size=16).hexdigest()


def _read(path):
    return path.read_text(encoding="utf-8").strip()


def _optional(path):
    try:
        return _read(path)
    except FileNotFoundError:
        return ""


def _branch(path):
    # Find the PCI host controller through the first downstream USB port.
    return next(p for p in (*reversed(path.parents), path) if _USB.fullmatch(p.name))


def _usb_inventory():
    ids = {}
    blocked = set()
    for entry in (_SYS / "bus/usb/devices").iterdir():
        if not _USB.fullmatch(entry.name):
            continue
        path = entry.resolve(strict=True)
        _require(path.name == entry.name and path.is_relative_to(_SYS / "devices"))
        pair = (_read(path / "idVendor") + ":" + _read(path / "idProduct")).lower()
        _require(re.fullmatch(r"[0-9a-f]{4}:[0-9a-f]{4}", pair))
        ids[path] = pair
        if pair in _TRACKING or any(_DISPLAY.search(_optional(path / key))
                                    for key in ("product", "manufacturer")):
            blocked.add(path)
    # The display scaler can remain even when its camera has no video node.
    scsi = _SYS / "class/scsi_generic"
    if scsi.exists():
        for entry in scsi.iterdir():
            dev = (entry / "device").resolve(strict=True)
            if _read(dev / "vendor").upper().startswith("GCREADER"):
                blocked.add(next(p for p in dev.parents if _USB.fullmatch(p.name)))

    # Protect all functions and descendants of the actual device. Never
    # blacklist unrelated siblings merely because they share an upstream
    # port. This plugin only receives media from PipeWire.
    for hub in list(blocked):
        if _optional(hub / "bDeviceClass") == "09":
            peer = hub / "port/peer/device"
            if peer.is_symlink():
                blocked.add(peer.resolve(strict=True))
    return {p: pair for p, pair in ids.items()
            if p not in blocked and blocked.isdisjoint(p.parents)}


def _match_ids(props, pair):
    for key, expected in zip(("device.vendor.id", "device.product.id"), pair.split(":")):
        _require(int(str(props[key]), 0) == int(expected, 16))


def _usb_bus(interface, allowed):
    device = interface.parent
    root = _branch(interface)
    ancestor = device
    while ancestor != root:
        _require(ancestor in allowed and ancestor.name.rsplit(".", 1)[0] == ancestor.parent.name)
        ancestor = ancestor.parent
    _require(root in allowed)
    _require(re.fullmatch(r"usb[0-9]+", root.parent.name))
    controller = root.parent.parent
    _require((_SYS / "bus/pci/devices" / controller.name).resolve(strict=True) == controller)
    _require(_read(controller / "class").lower().startswith("0x0c03"))
    _require((controller / "driver").resolve(strict=True).parent == _SYS / "bus/pci/drivers")
    return controller


def _media_controls(interface):
    # Only inspect kernel bindings and input capabilities. Never open an
    # input event node or send HID requests. A non-audio input rejects the
    # entire composite even when a microphone is a separate interface.
    _require(_read(interface / "bInterfaceSubClass") == "00")
    _require(_read(interface / "bInterfaceProtocol") == "00")
    _require((interface / "driver").resolve(strict=True).name == "usbhid")
    hid, = interface.glob("0003:*")
    driver = (hid / "driver").resolve(strict=True)
    _require(driver.parent == _SYS / "bus/hid/drivers" and not _UNSAFE.search(driver.name))
    controls = list(hid.glob("input/input*"))
    if not controls:
        # Some headset drivers filter out all vendor-specific keys.
        _require(driver.name != "hid-generic")
        _mic_terminals(interface.parent)
        return
    # Linux input-event-codes.h volume, mute, transport, camera, mic mute.
    allowed_keys = sum(1 << code for code in (113, 114, 115, 119, 163, 164, 165, 166, 212, 248))
    for entry in controls:
        def bitmap(key):
            words = _read(entry / "capabilities" / key).split()
            _require(words and all(re.fullmatch("[0-9a-f]{1,16}", w) for w in words))
            return int("".join(w.zfill(16) for w in words), 16)
        _require(not bitmap("abs") and not bitmap("rel"))
        _require(not bitmap("ev") & ~0x13)  # EV_SYN, EV_KEY, EV_MSC only
        keys = bitmap("key")
        _require(keys and not keys & ~allowed_keys)


def _usb(interface, kind, allowed):
    controller = _usb_bus(interface, allowed)
    device = interface.parent
    product = _optional(device / "product")
    _require(not _UNSAFE.search(product))
    # In particular reject a controller's USB Audio function even if its
    # joystick/HID driver isn't loaded. Account for every interface.
    interfaces = [p for p in device.iterdir() if p.name.startswith(device.name + ":")]
    _require(interface in interfaces and len(interfaces) == int(_read(device / "bNumInterfaces")))
    classes = {p: _read(p / "bInterfaceClass").lower() for p in interfaces}
    _require(set(classes.values()) <= {"01", "0e", "03"})
    for item, cls in classes.items():
        if cls == "03":
            _media_controls(item)
    code, driver = ("01", "snd-usb-audio") if kind == "mic" else ("0e", "uvcvideo")
    _require(classes[interface] == code and (interface / "driver").resolve(strict=True).name == driver)
    serial = _optional(device / "serial")
    port = controller.name + "/" + device.name.split("-", 1)[1]
    identity = (allowed[device], serial or port, interface.name.split(":", 1)[1])
    # Keep private IDs and untrusted control/markup characters out of the UI.
    if (not re.fullmatch(r"[\w .()+-]{1,56}", product) or
            (serial and serial.casefold() in product.casefold()) or
            re.search(r"[0-9]{6}|[a-f0-9]{10}", product, re.I)):
        product = "USB"
    return identity, product


def _microphone(props, dev, routes):
    card = _number(props["api.alsa.pcm.card"])
    pcm = _number(props["alsa.device"])
    _require(props["factory.name"] == "api.alsa.pcm.source")
    _require(props["api.alsa.pcm.stream"] == "capture" and props["node.name"].startswith("alsa_input."))
    _require(_number(dev["api.alsa.card"]) == card == _number(props["alsa.card"]))
    _require(props["alsa.driver_name"] == dev["alsa.driver_name"])
    profile = _number(props["card.profile.device"])
    inputs = [r for r in routes if r.get("direction") == "Input"]
    route_name = ""
    if inputs:
        route, = [r for r in inputs if _number(r["device"]) == profile]
        _require(route["available"] in ("yes", "unknown"))
        route_name = route["name"]
    if not _mic_route(route_name):
        _require(dev["device.bus"] == "usb" and route_name in ("", "analog-input", "mono-input"))
    sound = _SYS / "class/sound"
    path = (sound / f"card{card}").resolve(strict=True)
    endpoint = (sound / f"pcmC{card}D{pcm}c").resolve(strict=True)
    _require(endpoint.parent == path and path.parent.name == "sound")
    return path, endpoint, (pcm, route_name)


def _mic_route(name):
    return re.search(r"(?:^|[^a-z])(?:d?mic(?:rophone)?)[0-9]*(?:[^a-z]|$)", name, re.I)


def _mic_terminals(device):
    # The kernel caches these configuration descriptors at enumeration.
    # For unnamed USB routes, require every non-streaming AudioControl
    # input terminal to be a microphone. Reject line-in and mixed interfaces.
    data = (device / "descriptors").read_bytes()
    _require(len(data) >= 18 and data[:2] == bytes((18, 1)) and data[17] == 1)
    offset, audio = 18, False
    inputs = set()
    while offset < len(data):
        size = data[offset]
        _require(size >= 2 and offset + size <= len(data))
        block = data[offset:offset + size]
        offset += size
        if block[1] == 4:
            _require(size >= 9)
            audio = block[5:7] == bytes((1, 1))
        elif audio and block[1] == 0x24:
            _require(size >= 3)
            if block[2] == 2:
                _require(size >= 12)
                inputs.add(int.from_bytes(block[4:6], "little"))
    inputs.discard(0x0101)
    _require(inputs and inputs <= set(range(0x0201, 0x0207)))


def _camera(props, dev):
    _require(props["factory.name"] == "api.v4l2.source" and props["media.role"] == "Camera")
    _require(props["api.v4l2.cap.driver"] == dev["api.v4l2.cap.driver"])
    _require(props["node.name"].startswith("v4l2_input."))
    video = props["api.v4l2.path"]
    _require(re.fullmatch(r"/dev/video[0-9]+", video) and video == dev["api.v4l2.path"])
    _require(":capture:" in dev["device.capabilities"])
    path = (_SYS / "class/video4linux" / Path(video).name).resolve(strict=True)
    _require(path.parent.name == "video4linux" and path.name == Path(video).name)
    return path, path, _number(_read(path / "index"))


def _libcamera(props, dev):
    _require(props["factory.name"] == "api.libcamera.source")
    _require(props["node.name"].startswith("libcamera_input."))
    _require(props.get("media.role", "Camera") == "Camera")
    # PipeWire encodes libcamera's SystemDevices as dev_t numbers. Some
    # versions serialize a trailing comma inside this SPA array.
    numbers = dev["device.devids"]
    if isinstance(numbers, str):
        numbers = json.loads(re.sub(r",\s*\]$", "]", numbers.strip()))
    _require(isinstance(numbers, list) and 0 < len(numbers) <= 64)
    endpoints = set()
    for value in numbers:
        number = int(_number(value))
        _require(0 < number < 2**32)
        devnum = f"{os.major(number)}:{os.minor(number)}"
        path = (_SYS / "dev/char" / devnum).resolve(strict=True)
        _require(path.is_relative_to(_SYS / "devices") and _read(path / "dev") == devnum)
        _require(path.parent.name == "video4linux" and re.fullmatch(r"video[0-9]+", path.name))
        endpoints.add(path)
    # Multiple ports, subdevices or unrelated cameras are ambiguous.
    _require(len({p.parent.parent for p in endpoints}) == 1)
    path = min(endpoints, key=lambda p: int(_read(p / "index")))
    _require(dev["api.libcamera.path"])
    return path, path, dev["api.libcamera.path"]


def _internal(parent, kind, dev):
    # Require a kernel-bound PCI controller or a firmware-enumerated platform
    # device. Neither a virtual node nor a USB child can claim this route.
    _require(not any(_USB.fullmatch(p.name) for p in (parent, *parent.parents)))
    _require(not parent.is_relative_to(_SYS / "devices/virtual"))
    for bus in ("pci", "platform"):
        root = _SYS / "bus" / bus
        if (root / "devices" / parent.name).resolve() != parent:
            continue
        _require(dev.get("device.bus", bus) == bus)
        _require((parent / "driver").resolve(strict=True).parent == root / "drivers")
        if bus == "pci":
            codes = ("0x0401", "0x0403") if kind == "mic" else ("0x0400", "0x0480")
            _require(_read(parent / "class")[:6] in codes)
            pair = _read(parent / "vendor")[2:] + ":" + _read(parent / "device")[2:]
            if "device.vendor.id" in dev or "device.product.id" in dev:
                _match_ids(dev, pair)
            return (pair, parent.name), "Built-in"
        _require((parent / "firmware_node").exists() or (parent / "of_node").exists())
        return (bus, parent.name), "Built-in"
    raise ValueError("Unverified internal device")


def _headset(info, device, allowed):
    props, dev = info["props"], device["props"]
    _require(dev["device.bus"] == "bluetooth" and dev["api.bluez5.connection"] == "connected")
    _require(dev["device.form-factor"] in ("headset", "hands-free", "headphone", "microphone"))
    _require((int(str(dev["api.bluez5.class"]), 0) >> 8) & 0x1f == 4)
    # A headset capture node can be a proxy that changes the playback
    # profile on demand. Accept only an already selected direct SCO source.
    profile, = device["params"]["Profile"]
    _require(re.fullmatch(r"headset-head-unit(?:-[a-z0-9-]+)?", profile["name"]))
    _require(props["factory.name"] == "api.bluez5.sco.source")
    _require(props["node.name"].startswith("bluez_input."))
    _require(props["api.bluez5.profile"] == "headset-head-unit")
    _require(str(props.get("api.bluez5.internal", False)).lower() in ("false", "0"))
    address = dev["api.bluez5.address"]
    _require(re.fullmatch(r"(?:[0-9A-F]{2}:){5}[0-9A-F]{2}", address))
    _require(props["api.bluez5.address"] == address)
    adapter = re.fullmatch(r"/org/bluez/(hci[0-9]+)/dev_" + address.replace(":", "_"),
                           dev["api.bluez5.path"])[1]
    endpoint = (_SYS / "class/bluetooth" / adapter).resolve(strict=True)
    _require(endpoint.name == adapter and endpoint.parent.name == "bluetooth")
    interface = endpoint.parent.parent
    _usb_bus(interface, allowed)
    _require(_read(interface / "bInterfaceClass").lower() == "e0")
    _require((interface / "driver").resolve(strict=True).name == "btusb")
    return endpoint, ("bluez5", address), profile["name"]


def _endpoint(kind, info, device, allowed):
    props, dev = info["props"], device["props"]
    api = dev["device.api"]
    _require(props.get("device.api", api) == api)
    if kind == "mic" and api == "bluez5":
        endpoint, identity, function = _headset(info, device, allowed)
        return endpoint, identity, function, "Bluetooth"
    if kind == "camera" and api == "libcamera":
        path, endpoint, function = _libcamera(props, dev)
    else:
        _require(dev["device.enum.api"] == "udev")
        if kind == "mic":
            _require(api == "alsa")
            path, endpoint, function = _microphone(props, dev, device["params"].get("Route", []))
        else:
            _require(api == "v4l2")
            path, endpoint, function = _camera(props, dev)
        _require(dev["device.sysfs.path"] == "/" + str(path.relative_to(_SYS)))
    _require(path.is_relative_to(_SYS / "devices"))
    parent = path.parent.parent
    if any(_USB.fullmatch(p.name) for p in parent.parents):
        identity, label = _usb(parent, kind, allowed)
        if api != "libcamera":
            _require(dev.get("device.bus", "usb") == "usb")
            _match_ids(dev, identity[0])
        if api == "v4l2":
            _require(props["api.v4l2.cap.driver"] == "uvcvideo")
            _match_ids(props, identity[0])
        elif api == "alsa":
            _require(props["alsa.driver_name"] == "snd_usb_audio")
            if not _mic_route(function[1]):
                _mic_terminals(parent.parent)
    else:
        if kind == "mic":
            _require(dev.get("device.form-factor", "internal") == "internal")
        identity, label = _internal(parent, kind, dev)
    return endpoint, identity, function, label


def _manager(objects, props):
    client = objects[_number(props["client.id"])]
    _require(client["type"] == "PipeWire:Interface:Client")
    meta = client["info"]["props"]
    _require(_number(meta["pipewire.sec.uid"]) == str(os.getuid()))
    pid = _number(meta["pipewire.sec.pid"])
    exe = (_PROC / pid / "exe").resolve(strict=True)
    _require(exe.name in ("wireplumber", "pipewire-media-session") and exe.parent == _BIN)
    return pid


def _source(info, objects, cookie, allowed):
    props = info["props"]
    kind = {"Audio/Source": "mic", "Video/Source": "camera"}[props["media.class"]]
    media = "audio" if kind == "mic" else "video"
    _require(info["state"] in ("running", "idle", "suspended") and not info.get("error"))
    # Respect a format already negotiated with another Linux client.
    current = info["params"].get("Format", [])
    _require(len(current) <= 1)
    formats = {(f["mediaType"], f["mediaSubtype"]) for f in info["params"]["EnumFormat"]}
    if current:
        formats &= {(current[0]["mediaType"], current[0]["mediaSubtype"])}
    if (media, "raw") in formats:
        encoding = "raw"
    else:
        _require(kind == "camera" and ("video", "mjpg") in formats)
        encoding = "mjpg"
    device = objects[_number(props["device.id"])]
    _require(device["type"] == "PipeWire:Interface:Device")
    dev = device["info"]["props"]
    _require(dev["media.class"] == media.title() + "/Device")
    manager = _manager(objects, props)
    _require(manager == _manager(objects, dev))
    for item in (props, dev):
        _require(all(str(item.get(k, False)).lower() in ("false", "0")
                     for k in ("node.virtual", "device.virtual", "node.disabled", "stream.capture.sink",
                               "node.exclusive", "stream.exclusive", "device.exclusive")))
        for key in ("node.name", "node.description", "device.product.name", "device.description",
                    "device.alias", "device.nick"):
            label = item.get(key, "")
            # The PCI product name often ends in "Audio Controller".
            if kind == "mic" and dev.get("device.bus") == "pci":
                label = re.sub(r"audio[\W_]+controller\b", "audio", label, flags=re.I)
            _require(not _UNSAFE.search(label) and not _DISPLAY.search(label))
    endpoint, identity, function, label = _endpoint(kind, info, device["info"], allowed)
    serial = _number(props["object.serial"])
    _require(serial != "0")
    key = _hash(kind, identity, function)
    binding = _hash(cookie, manager, _number(dev["object.serial"]), str(endpoint), endpoint.stat().st_ino)
    return Source(key, label + (" microphone" if kind == "mic" else " camera"), kind,
                  serial, binding, encoding)


def _reserved_outputs(objects):
    """Avoid existing exclusive links, including those requested by another app."""
    reserved = set()
    for obj in objects.values():
        if obj["type"] != "PipeWire:Interface:Link":
            continue
        info = obj.get("info") or {}
        props = info.get("props") or {}
        source = _number(info.get("output-node-id", props.get("link.output.node")))
        sink = _number(info.get("input-node-id", props.get("link.input.node")))
        consumer = objects.get(sink, {}).get("info", {}).get("props")
        if not consumer or any(str(item.get(k, False)).lower() not in ("false", "0")
                               for item in (props, consumer)
                               for k in ("node.exclusive", "stream.exclusive", "link.exclusive")):
            reserved.add(source)
    return reserved


@lru_cache(maxsize=1)
def _jpeg_available():
    try:
        subprocess.run(["gst-inspect-1.0", "--exists", "jpegdec"], stdin=subprocess.DEVNULL,
                       stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=1, check=True)
        return True
    except (OSError, subprocess.SubprocessError):
        return False


def _select(graph):
    objects = {_number(obj["id"]): obj for obj in graph}
    _require(len(objects) == len(graph) and objects["0"]["type"] == "PipeWire:Interface:Core")
    core = objects["0"]["info"]
    _require(core["name"] == "pipewire-0")
    cookie = _number(core["cookie"])
    reserved = _reserved_outputs(objects)
    try:
        allowed = _usb_inventory()
    except _BAD:
        allowed = {}
    found = []
    targets = Counter()
    for obj in objects.values():
        if obj["type"] != "PipeWire:Interface:Node":
            continue
        info = obj.get("info") or {}
        props = info.get("props", {})
        # target.object accepts a serial or a node.name. Ambiguous targets
        # must remain unavailable, even when the other node is virtual.
        targets.update([str(props.get("object.serial")), str(props.get("node.name"))])
        if (props.get("media.class") in ("Audio/Source", "Video/Source")
                and _number(obj["id"]) not in reserved):
            try:
                found.append(_source(info, objects, cookie, allowed))
            except _BAD:
                continue
    keys = Counter(source.key for source in found)
    return sorted((s for s in found if keys[s.key] == targets[s.target] == 1
                   and (s.encoding != "mjpg" or _jpeg_available())),
                  key=lambda s: (s.kind, s.name, s.key))


def discover() -> list[Source]:
    """Return only verified endpoints on the same local graph used for capture."""
    if (os.getenv("PIPEWIRE_REMOTE", "pipewire-0") != "pipewire-0"
            or os.getenv("PIPEWIRE_NODE") or os.getenv("PIPEWIRE_PROPS")):
        return []
    try:
        result = subprocess.run(["pw-dump"], stdin=subprocess.DEVNULL, stdout=subprocess.PIPE,
                                stderr=subprocess.DEVNULL, timeout=2, check=True)
        return _select(json.loads(result.stdout))
    except _BAD + (subprocess.SubprocessError,):
        return []


def revalidate(source: Source) -> Source | None:
    """Never follow a saved key to a replacement node or restarted server."""
    if not isinstance(source, Source) or not source._binding:
        return None
    return next((item for item in discover() if item == source), None)
