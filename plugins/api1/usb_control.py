# SPDX-License-Identifier: GPL-2.0-or-later
"""Optional, explicit USB actions for a single product named in plugin.toml."""
import re
import time

PRODUCT = "VID:PID"


class UsbControl:
    def __init__(self, send):
        self.send = send
        self.pending = None

    def status(self, text, level="warn"):
        self.send("status", level=level, text=text)

    def expire(self, now):
        if self.pending and now >= self.deadline:
            self.pending = None
            self.status("USB request timed out. Check USB status before retrying.")

    def select(self, action, serial):
        if self.pending:
            if self.pending[1] == "list":
                self.pending = None
                self.status("USB request cancelled. Choose the action again.")
            else:
                self.status("Wait for the current USB request.")
            return serial
        if action not in ("Status", "To Windows", "To Linux"):
            return serial
        self.pending = serial + 1, "list", action
        self.deadline = time.monotonic() + 8
        self.send("usb-list", id=serial + 1)
        return serial + 1

    def answer(self, msg, serial):
        _, step, action = self.pending
        self.pending = None
        if msg.get("ok") is not True:
            self.status("Guesthouse declined the USB request. Check USB permissions.")
        elif step == "change":
            self.status("USB request confirmed. " + action + ".", "ok")
        else:
            devices = [d for d in msg.get("devices", []) if isinstance(d, dict)
                       and f'{d.get("vendor")}:{d.get("product")}' == PRODUCT]
            if len(devices) != 1:
                self.status("Expected one " + PRODUCT + " device. Check USB Devices in Guesthouse.")
                return serial
            dev = devices[0]
            key = dev.get("id", "")
            if not re.fullmatch(r"usb-[0-9]+-[0-9]+", key) or type(dev.get("attached")) is not bool:
                self.status("Unrecognized device. No USB request sent.")
            elif action == "Status" or dev["attached"] == (action == "To Windows"):
                self.status(PRODUCT + (" attached to this VM." if dev["attached"] else " outside this VM."), "ok")
            else:
                serial += 1
                self.pending = serial, "change", action
                self.deadline = time.monotonic() + 8
                self.send("usb-detach" if dev["attached"] else "usb-attach", id=serial, device=key)
        return serial
