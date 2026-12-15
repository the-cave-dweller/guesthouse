"""No guest or host configuration required."""
import json
from pathlib import Path
import runpy
import socket
import tempfile
import threading
import tomllib
import unittest
import zipfile

ROOT = Path(__file__).resolve().parents[1] / "Windows"
desk = runpy.run_path(str(ROOT / "shared-cpu/bin/host"))
BUDGET = desk["MemoryBudget"]
IDLE = dict(actual=24576, baseline=24576, linux_available=32768, linux_margin=18432, minimum=18432, maximum=24576, available=10000)


class MemoryTests(unittest.TestCase):
    def test_late_headroom_with_two_independent_pressure_signals(self):
        b = BUDGET()
        b.settle_until = 0
        guest = dict(maximum=16384, minimum=4096, actual=8960, initial=8192,
                     baseline=8192, available=750, committed=12000, paging=True,
                     linux_available=4152, linux_margin=4096, growth_room=0)
        self.assertIsNone(b.decide(guest, False, 0))
        # The launch spike has passed. A host application just freed RAM.
        guest.update(linux_available=60000, growth_room=512)
        self.assertEqual(b.decide(guest, False, 100), 9472)
        guest.update(growth_room=16384)
        self.assertEqual(b.decide(guest, False, 105), 11008)
        self.assertIsNone(b.decide(dict(guest, waiting_guests=1), False, 110))
        self.assertIsNone(b.decide(dict(guest, available=5300), False, 115))

    def test_desktop_game_holds_its_launch_margin_until_pressure_or_exit(self):
        guest = dict(IDLE, actual=16384, initial=8192, maximum=16384, minimum=4096,
                     available=7900, committed=12352, baseline=8192, linux_available=60000)
        b = BUDGET()
        b.settle_until = 0
        self.assertIsNone(b.decide(guest, False, 0))
        loaded = dict(guest, linux_available=55000)
        for t in range(5, 100, 5):
            self.assertIsNone(b.decide(loaded, False, t))
        self.assertEqual(b.decide(dict(guest, linux_available=16000), False, 100), 15360)
        b = BUDGET()
        b.settle_until = 0
        b.prepare(0)
        self.assertEqual(b.decide(dict(guest, actual=15360), False, 0), 16384)
        closed = dict(loaded, committed=6100)
        self.assertIsNone(b.decide(closed, False, 5))
        self.assertIsNone(b.decide(closed, False, 10))
        self.assertEqual(b.decide(closed, False, 100), 15360)

    def test_commit_burst_without_a_window_viewer(self):
        s = dict(IDLE, actual=8192, initial=8192, baseline=8192, minimum=4096,
                 maximum=16384, available=3600, committed=6700, growth_room=8192)
        for room, expected in [(0, None), (768, 8960), (8192, 10240)]:
            b = BUDGET()
            b.settle_until = 0
            self.assertIsNone(b.decide(s, False, 5))
            game = dict(s, committed=8400, growth_room=room)
            self.assertEqual(b.decide(game, False, 10), expected)
            self.assertIsNone(b.decide(dict(game, actual=16384), False, 15))
            self.assertLess(b.burst_until, 80)
        b = BUDGET()
        b.settle_until = 0
        b.decide(s, False, 5)
        self.assertNotEqual(b.decide(dict(s, committed=9200), False, 10, 1.5), 10240)

    def test_preparation_uses_one_budget_and_rechecks_pressure(self):
        s = dict(IDLE, actual=8192, initial=8192, baseline=8192, minimum=4096,
                 maximum=32768, available=4096, growth_room=1536)
        b = BUDGET()
        b.prepare(0)
        self.assertIsNone(b.decide(s, False, 0))
        self.assertEqual(b.decide(s, False, 61), 9216)
        self.assertEqual(b.decide(dict(s, actual=9216, growth_room=8192), False, 66), 9728)
        self.assertIsNone(b.decide(dict(s, actual=9728), False, 71))
        b.prepare(72)
        self.assertIsNone(b.decide(dict(s, actual=9728, waiting_guests=1), False, 76))
        self.assertEqual(b.prepare_until, 0)
        b.prepare(77)
        self.assertNotEqual(b.decide(s, False, 81, 2), 9216)
        self.assertEqual(b.prepare_until, 0)

    def test_quiet_samples_and_cooldown(self):
        b = BUDGET()
        self.assertEqual([b.decide(IDLE, False, now) for now in (0, 5, 10)], [None, None, 24064])
        b.expected = 24064
        b.deadline = 35
        self.assertIsNone(b.decide(IDLE, False, 15))
        reduced = dict(IDLE, actual=24064)
        self.assertEqual([b.decide(reduced, False, t) for t in (16, 21, 26, 31)],
                         [None, None, None, 23552])
        for now in range(40, 80, 5):
            self.assertIsNone(b.decide(dict(IDLE, actual=18432), False, now))

    def test_immediate_recovery_and_hysteresis(self):
        for playing, free in [(True, 11000), (False, 7167)]:
            b = BUDGET()
            b.expected = 24064
            self.assertEqual(b.decide(dict(IDLE, actual=24064, available=free), playing, 1), 24576)
            b.expected = 24576
            for now in range(2, 30, 5):
                self.assertIsNone(b.decide(IDLE, False, now))
            for now in range(30, 90, 5):
                self.assertIsNone(b.decide(dict(IDLE, available=9215), False, now))

    def test_sixteen_gib_host_both_workloads_and_floor(self):
        # 16 GiB installed, a 6 GiB guest. 4 GiB spare includes GPU room.
        b = BUDGET()
        small = dict(maximum=6144, baseline=6144, actual=6144, available=3600,
                     minimum=4608, linux_available=5632, linux_margin=4096)
        self.assertIsNone(b.decide(small, False, 0))
        game = dict(small, linux_available=3072)
        self.assertEqual(b.decide(game, True, 5), 5632)
        self.assertEqual(b.decide(dict(game, actual=5632, available=3000), False, 10), 5120)
        self.assertIsNone(b.decide(dict(game, actual=5120, available=1600), True, 15))
        self.assertIsNone(b.decide(dict(game, actual=4608), False, 20))
        self.assertEqual(b.decide(dict(game, actual=4608, available=1600,
                                       linux_available=4500), True, 25), 4864)
        self.assertIsNone(b.decide(dict(game, actual=4864, available=1700,
                                       linux_available=0), True, 30))

    def test_rapid_consumption_and_stalls_wake_the_policy(self):
        for linux, stalls in [(30000, 0), (32768, 1.5)]:
            b = BUDGET()
            self.assertIsNone(b.decide(IDLE, False, 0))
            self.assertEqual(b.decide(dict(IDLE, linux_available=linux), False, 5, stalls), 24064)
        # The kernel may not expose PSI. A guest burst also works without it.
        b = BUDGET()
        self.assertIsNone(b.decide(dict(IDLE, actual=18432, available=12000), False, 0))
        self.assertEqual(b.decide(dict(IDLE, actual=18432), False, 5), 22528)

    def test_loan_only_counts_once_and_cannot_drain_windows(self):
        b = BUDGET()
        expanded = dict(IDLE, maximum=49152, actual=49152, available=42000)
        self.assertIsNone(b.decide(expanded, False, 0))
        for i in range(12):
            sample = dict(expanded, actual=49152-i*2048, available=42000-i*2048,
                          linux_available=32768+i*2048)
            self.assertEqual(b.decide(sample, False, 5*(i+1)), sample["actual"]-2048)
        self.assertEqual(b.alert_until, 0)
        self.assertIsNone(b.decide(dict(expanded, actual=18432, available=11280, linux_available=57344), False, 65))
        self.assertEqual(b.decide(dict(expanded, actual=18432, available=6200, linux_available=57344), False, 70), 22528)
        self.assertIsNone(b.decide(dict(expanded, actual=22528, available=10296,
                                        linux_available=53248), False, 75))
        self.assertEqual(b.alert_until, 0)

    def test_eight_to_sixteen_is_a_range_not_a_reservation(self):
        b = BUDGET()
        boot = dict(maximum=16384, minimum=4096, actual=8192, baseline=8192, initial=8192,
                    linux_available=6300, linux_margin=4096, available=3100)
        self.assertIsNone(b.decide(boot, False, 0))
        self.assertIsNone(b.decide(dict(boot, available=2000), False, 5))
        for t in range(10, 60, 5):
            self.assertIsNone(b.decide(dict(boot, available=2300), False, t))
        self.assertEqual(b.decide(dict(boot, available=2300), False, 60), 10240)
        # Linux started another program. Only the first loan fits.
        both = dict(boot, actual=10240, linux_available=3900, available=1900)
        self.assertIsNone(b.decide(both, True, 65))
        self.assertEqual(b.decide(dict(both, available=5100), False, 70), 9216)
        self.assertIsNone(b.decide(dict(boot, available=5200), True, 95))

    def test_growth_probe_waits_for_a_quiet_desktop(self):
        b = BUDGET()
        boot = dict(maximum=49152, baseline=16384, initial=16384, minimum=4096,
                    actual=16384, available=10800, linux_available=49000, linux_margin=18432)
        for t in range(0, 60, 5):
            self.assertIsNone(b.decide(boot, False, t))
        self.assertEqual(b.decide(boot, False, 60), 16896)
        b.request(lambda *a, **k: None, 2, 60, 16896)
        self.assertIsNone(b.decide(boot, False, 65))
        self.assertIsNone(b.decide(dict(boot, growth_limited=True, maximum=16384), False, 85))
        self.assertTrue(b.probed)

    def test_declined_growth_reuses_confirmed_pages(self):
        b = BUDGET()
        fixed = dict(maximum=8192, minimum=4096, actual=8192, baseline=8192, initial=8192,
                     growth_limited=True, linux_available=6300, linux_margin=4096, available=2120)
        b.expected = 10240
        self.assertIsNone(b.decide(fixed, False, 80))
        self.assertIn("did not confirm", b.text)
        self.assertIsNone(b.expected)
        self.assertEqual(b.decide(dict(fixed, actual=7168), False, 85), 8192)
        for t in range(90, 115, 5):
            self.assertIsNone(b.decide(dict(fixed, available=4200), False, t))
        self.assertEqual(b.decide(dict(fixed, available=4200), False, 115), 7936)

    def test_minimum_guests_never_lend_their_last_pages(self):
        b = BUDGET()
        smallest = dict(maximum=4096, baseline=4096, actual=4096, available=2800,
                        minimum=4096, linux_available=2000, linux_margin=4096)
        for now in range(0, 120, 5):
            self.assertIsNone(b.decide(smallest, False, now))
        del smallest["linux_margin"]
        self.assertIsNone(b.decide(smallest, False, 120))

    def test_two_windows_share_spare_capacity_and_reclaim_only_idle_pages(self):
        peer = dict(IDLE, waiting_guests=1, growth_room=512)
        a, b = BUDGET(), BUDGET()
        self.assertIsNone(a.decide(peer, False, 0))
        self.assertEqual(a.decide(peer, False, 5), 24064)
        low = dict(peer, actual=18432, available=6000)
        self.assertEqual(b.decide(low, False, 5), 18944)
        self.assertIsNone(b.decide(dict(low, growth_room=0), False, 10))
        self.assertIsNone(a.decide(dict(peer, paging=True), False, 15))

    def test_small_guest_lends_below_eight_then_recovers_without_oscillating(self):
        b = BUDGET()
        guest = dict(IDLE, actual=8192, initial=8192, maximum=8192, minimum=4096,
                     baseline=8192, available=4608, linux_available=5600, linux_margin=4096,
                     growth_limited=True, growth_room=1024)
        for second in range(0, 130, 5):
            loan = b.decide(guest, False, second)
            if loan is not None:
                self.assertEqual(loan, guest["actual"] - 256)
                guest["available"] -= 256
                guest["actual"] = loan
        self.assertLess(guest["actual"], 8192)
        self.assertGreaterEqual(guest["available"], 2048)
        guest["paging"] = True
        self.assertEqual(b.decide(guest, False, 155), guest["actual"] + 256)
        for second in range(160, 190, 5):
            self.assertIsNone(b.decide(guest, False, second))
        guest.update(paging=False, available=1200)
        self.assertEqual(b.decide(guest, False, 195), min(8192, guest["actual"] + 1024))

    def test_game_reclaims_slowly_after_loading_and_recovers_on_a_burst(self):
        b = BUDGET()
        guest = dict(IDLE, actual=16384, initial=16384, maximum=16384, minimum=4096,
                     baseline=16384, available=8400, linux_available=56000, growth_limited=True)
        for t in range(0, 30, 5):
            self.assertIsNone(b.decide(guest, True, t))
        self.assertEqual(b.decide(guest, True, 30), 16128)
        warm = dict(guest, actual=16128, available=8144)
        for t in range(35, 60, 5):
            self.assertIsNone(b.decide(warm, True, t))
        self.assertEqual(b.decide(dict(warm, available=4800), True, 60), 16384)
        self.assertIsNone(b.decide(dict(guest, paging=True), True, 65))

    def test_linux_reclaim_pressure_counts_recent_work_only(self):
        watch = desk["ReclaimPressure"]()
        with tempfile.TemporaryDirectory() as folder:
            file = Path(folder) / "vmstat"
            self.assertFalse(watch.sample(0, file))
            def sample(t, direct, out):
                file.write_text(f"pgscan_direct {direct}\npswpout {out}\npgscan_kswapd {t*999999}\n")
                return watch.sample(t, file)
            self.assertFalse(sample(1, 1000000, 50000))
            self.assertFalse(sample(6, 1000001, 50001))
            self.assertTrue(sample(11, 1010001, 50001))
            self.assertTrue(sample(16, 1010001, 53001))
            self.assertFalse(sample(21, 0, 0))
            self.assertFalse(sample(90, 1010001, 53001))

    def test_variant_has_separate_grant_and_switch(self):
        base = tomllib.loads((ROOT / "shared-cpu/plugin.toml").read_text())
        self.assertEqual(base["capabilities"], ["events", "move-vcpus"])
        with tempfile.TemporaryDirectory() as folder:
            output = Path(folder) / "test.zip"
            runpy.run_path(str(ROOT / "pack-memory.py"))["build"](output)
            with zipfile.ZipFile(output) as z:
                optional = tomllib.loads(z.read("shared-cpu/plugin.toml").decode())
            self.assertEqual(optional["id"], base["id"])
            self.assertEqual(optional["capabilities"], base["capabilities"] + ["adjust-memory"])
            self.assertEqual(optional["setting"][:-4], base["setting"])
            toggle, ceiling, boot, prepare = optional["setting"][-4:]
            self.assertEqual((prepare["key"], prepare["kind"], prepare["default"]), ("prepare_ram", "button", False))
            self.assertEqual((boot["key"], boot["default"]), ("startup_memory", "Automatic"))
            self.assertEqual((ceiling["key"], ceiling["default"]), ("memory_ceiling", "Automatic"))
            self.assertEqual((toggle["key"], toggle["default"]), ("dynamic_memory", False))

    def test_session_requires_both_permission_and_setting(self):
        for granted, enabled in [(False, True), (True, False), (True, True)]:
            a, b = socket.socketpair(socket.AF_UNIX, socket.SOCK_SEQPACKET)
            with a, b:
                b.settimeout(2)
                def send(**message):
                    b.sendall(json.dumps(message).encode())

                def read():
                    return json.loads(b.recv(65535))

                worker = threading.Thread(target=desk["run"], args=(a, "pc"), daemon=True)
                worker.start()
                self.assertEqual(read()["t"], "hello")
                send(t="hello", v=1, plugin="shared-cpu", machine=dict(id="pc", os="windows"),
                     granted=["events", "move-vcpus"] + (["adjust-memory"] if granted else []),
                     settings=dict(placement="Startup", dynamic_memory=enabled))
                self.assertEqual(read()["t"], "subscribe")
                send(t="event", kind="start-finished")
                if granted and enabled:
                    self.assertEqual(read()["t"], "memory-status")
                self.assertEqual(read()["t"], "status")
                send(t="revoked")
                worker.join(2)
                self.assertFalse(worker.is_alive())

    def test_plan_does_not_count_returned_memory_twice(self):
        plan = dict(total_mib=96057, available_mib=54*1024, keep_mib=16384, io_mib=2048,
                    ceiling_gib=75, configured_gib=24)
        show = desk["memory_plan"]
        line = show({"memory_plan": plan}, True)
        self.assertIn("36 GiB", line[5])
        self.assertIn("75 GiB", line[4])
        self.assertIn("0 GiB", show({"memory_plan": dict(plan, available_mib=1024)}, False)[5])
        self.assertEqual(show({}, False), [])
        self.assertEqual(show({"memory_plan": dict(plan, available_mib=-1)}, True), [])
