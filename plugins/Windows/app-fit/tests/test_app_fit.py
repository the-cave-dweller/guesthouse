from pathlib import Path
import fcntl, json, os, runpy, shutil, socket, subprocess, tempfile, time, unittest
from unittest.mock import patch


class AppWindows(unittest.TestCase):
    def setUp(self):
        scratch = tempfile.TemporaryDirectory()
        self.addCleanup(scratch.cleanup)
        self.base = Path(scratch.name)
        self.output = self.base/"invocations"
        shutil.copy(Path(__file__).resolve().parents[1]/"bin/host",self.base/"host")
        self.script("guesthouse-vm", 'test "$*" = "show test --json" || exit 1\ncat "$GUESTHOUSE_PROGRAM/setting"')
        self.script("guesthouse-screen", '''test "$*" = "--app-windows test" || exit 3
test -z "$GUESTHOUSE_PLUGIN_SOCKET" || exit 4
echo "$GUESTHOUSE_APP_PRESENTATION" >> "$GUESTHOUSE_PROGRAM/invocations"
exec /usr/bin/sleep 20''')
        listener=socket.socket(socket.AF_UNIX,socket.SOCK_SEQPACKET)
        self.addCleanup(listener.close)
        (self.base/"run-notes/plugins").mkdir(parents=True)
        (self.base/"run").mkdir()
        path=str(self.base/"run-notes/plugins/socket")
        listener.bind(path)
        listener.settimeout(3)
        listener.listen(1)
        self.child=subprocess.Popen([self.base/"host"],env=dict(GUESTHOUSE_MACHINE="test",WAYLAND_DISPLAY="mock",
                            PATH="/usr/bin",GUESTHOUSE_PROGRAM=scratch.name,GUESTHOUSE_PLUGIN_SOCKET=path))
        self.addCleanup(self.stop)
        self.conn=listener.accept()[0]
        self.conn.settimeout(3)
        self.addCleanup(self.conn.close)
        self.assertEqual(self.read(),dict(t="hello",v=1,plugin="app-fit"))

    def script(self,name,commands):
        path=self.base/name
        path.write_text("#!/bin/bash\n"+commands+"\n")
        path.chmod(0o700)

    def stop(self):
        if self.child.poll() is None:
            self.child.terminate()
        self.child.wait(3)

    def read(self):
        return json.loads(self.conn.recv(65536))

    def send(self,t,**values):
        self.conn.sendall(json.dumps(dict(t=t,**values)).encode())

    def link(self,on,mode="equivalent",machine="test"):
        (self.base/"setting").write_text(json.dumps({"app-windows":"on" if on else "off"}))
        self.send("hello",v=1,plugin="app-fit",settings={"fit":mode},machine=dict(id=machine,os="windows"),
                  granted=["events"])
        return self.read()["t"]

    def test_switcher_is_private_to_the_plasma_app_viewer(self):
        host = runpy.run_path(str(Path(__file__).resolve().parents[1] / "bin/host"))
        env = dict(GUESTHOUSE_PROGRAM=str(self.base), WAYLAND_DISPLAY="mock",
                   GUESTHOUSE_PLASMA_SWITCHER="1")
        with patch.object(subprocess, "run") as check, patch.object(subprocess, "Popen") as launch:
            check.return_value.stdout = b'{"app-windows":"on"}'
            for desktop, native, expected in (("KDE", False, "1"), ("KDE", True, None), ("GNOME", False, None)):
                with patch.dict(os.environ, dict(env, XDG_CURRENT_DESKTOP=desktop), clear=True):
                    host["viewer_for"]("test", "equivalent", "linux", native=native)
                self.assertEqual(launch.call_args.kwargs["env"].get("GUESTHOUSE_PLASMA_SWITCHER"), expected)

    def test_video_white_is_opt_in_for_the_plasma_viewer_only(self):
        host = runpy.run_path(str(Path(__file__).resolve().parents[1] / "bin/host"))
        env = dict(GUESTHOUSE_PROGRAM=str(self.base), WAYLAND_DISPLAY="mock",
                   GUESTHOUSE_PLASMA_VIDEO_WHITE="1")
        cases = (("KDE", False, True, "1"), ("KDE", True, True, None),
                 ("KDE", False, False, None), ("GNOME", False, True, None))
        with patch.object(subprocess, "run") as check, patch.object(subprocess, "Popen") as launch:
            check.return_value.stdout = b'{"app-windows":"on"}'
            for desktop, native, enabled, expected in cases:
                with patch.dict(os.environ, dict(env, XDG_CURRENT_DESKTOP=desktop), clear=True):
                    host["viewer_for"]("test", "equivalent", "linux", native=native, video_white=enabled)
                self.assertEqual(launch.call_args.kwargs["env"].get("GUESTHOUSE_PLASMA_VIDEO_WHITE"), expected)

    def test_app_capture_yields_to_spatialhub_without_changing_screen_mode(self):
        host = runpy.run_path(str(Path(__file__).resolve().parents[1] / "bin/host"))
        allow = host["allow_capture"]
        path = self.base / "plugins/app-fit/bin/guesthouse-screen"
        allow.__globals__["VIEWER"] = path
        companion = self.base / "plugins/spatial-game-depth/plugin.toml"
        with patch.object(shutil, "which", return_value=None):
            self.assertFalse(allow("windows", False))
            self.assertFalse(allow(None, True))
            self.assertFalse(allow("unknown", True))
            self.assertTrue(allow("windows", True))
            companion.parent.mkdir(parents=True)
            companion.touch()
            self.assertFalse(allow("windows", True))
            self.assertTrue(allow("screen", True))
            companion.unlink()
            self.assertTrue(allow("windows", True))
        with patch.object(shutil, "which", return_value="/opt/bin/spatialhub"):
            self.assertFalse(allow("windows", True))
            self.assertTrue(allow("screen", True))

    def test_screen_capture_follows_the_toggle_and_session(self):
        self.assertEqual(self.link(True), "subscribe")
        path = self.base / "run/capture-hidden-cursor.lock"
        with (self.base / "run/screen-viewer.lock").open("wb") as viewer:
            fcntl.flock(viewer, fcntl.LOCK_EX)
            self.send("event", kind="signed-in")
            self.assertIn("Show Screen", self.read()["text"])
            self.assertFalse(path.exists())
            for enabled in (True, False, True):
                self.send("settings", settings={"fit":"equivalent", "game_cursor":enabled})
                self.assertEqual(self.read()["level"], "ok")
                for _ in range(60):
                    if path.exists():
                        with path.open("rb") as lease:
                            try:
                                fcntl.flock(lease, fcntl.LOCK_SH | fcntl.LOCK_NB)
                                locked = False
                            except BlockingIOError:
                                locked = True
                            if locked == enabled:
                                break
                    time.sleep(0.01)
                else:
                    self.fail("capture lease did not follow the setting")
            self.send("revoked")
            self.assertEqual(self.child.wait(2), 0)
            with path.open("rb") as lease:
                fcntl.flock(lease, fcntl.LOCK_SH | fcntl.LOCK_NB)
        self.assertFalse(self.output.exists())

    def test_off_leaves_machine_alone(self):
        self.assertEqual(self.link(False),"subscribe")
        self.send("event",kind="signed-in")
        self.assertEqual(self.read()["level"],"warn")
        self.assertFalse(self.output.exists())

    def test_wrong_machine(self):
        self.assertEqual(self.link(True,machine="other"),"status")
        self.assertEqual(self.child.wait(2),0)
        self.assertFalse(self.output.exists())

    def test_single_viewer_per_session(self):
        self.assertEqual(self.link(True),"subscribe")
        for mode in ("equivalent","stretch"):
            self.send("event",kind="signed-in")
            self.send("event",kind="signed-in")
            self.assertEqual(self.read()["level"],"ok")
            self.assertIn("running",self.read()["text"])
            self.assertEqual(self.output.read_text().splitlines()[-1],mode)
            self.send("event",kind="nobody-signed-in")
            self.send("settings",settings={"fit":"stretch"})
            self.assertIn("saved",self.read()["text"])
        self.send("event",kind="stopping")
        self.assertEqual(self.child.wait(3),0)
        self.assertEqual(self.output.read_text().splitlines(),["equivalent","stretch"])

    def test_wait_until_screen_released(self):
        self.assertEqual(self.link(True),"subscribe")
        with (self.base/"run/screen-viewer.lock").open("wb") as lock:
            fcntl.flock(lock,fcntl.LOCK_EX)
            self.send("event",kind="signed-in")
            self.assertIn("Show Screen",self.read()["text"])
            time.sleep(.35)
            self.assertFalse(self.output.exists())
        self.assertIn("Starting",self.read()["text"])
        self.assertIn("running",self.read()["text"])
        self.assertEqual(self.output.read_text().splitlines(),["equivalent"])

    def test_compatible_extra_fields_and_fixed_resolution(self):
        (self.base/"setting").write_text(json.dumps({"app-windows":"on","newProperty":True}))
        self.send("hello",v=1,plugin="app-fit",settings={"newChoice":True},
                  machine=dict(id="test",os="windows",new="hello"),granted=["events"],future=True)
        self.assertEqual(self.read()["t"],"subscribe")
        self.script("guesthouse-screen",'echo "$GUESTHOUSE_APP_DESKTOP" > "$GUESTHOUSE_PROGRAM/invocations"\nexec /usr/bin/sleep 20')
        self.send("event",kind="signed-in",extra="future")
        self.assertEqual(self.read()["level"],"ok")
        self.assertIn("running",self.read()["text"])
        self.assertEqual(self.output.read_text().strip(),"linux")

    def test_plugin_api_mismatch_does_not_start_viewer(self):
        self.send("hello",v=2,plugin="app-fit",settings={},machine=dict(id="test",os="windows"),granted=["events"])
        self.assertEqual(self.read()["level"],"warn")
        self.assertEqual(self.child.wait(2),0)
        self.assertFalse(self.output.exists())

    def test_native_fallback_has_no_optional_settings(self):
        import runpy
        from unittest.mock import patch
        impl=runpy.run_path(str(self.base/"host"))
        native=self.base/"base"
        native.mkdir()
        for name in ("guesthouse-screen","guesthouse-vm"):
            shutil.copy(self.base/name,native/name)
        (native/"setting").write_text(json.dumps({"app-windows":"on"}))
        with patch.dict(os.environ,dict(GUESTHOUSE_PROGRAM=str(native),WAYLAND_DISPLAY="mock",GUESTHOUSE_APP_PRESENTATION="stretch",GUESTHOUSE_APP_DESKTOP="linux")):
            app,why=impl["viewer_for"]("test","stretch","linux",True)
            self.assertIsNotNone(app,why)
            try:
                for _ in range(20):
                    if (native/"invocations").is_file(): break
                    time.sleep(.02)
                self.assertEqual((native/"invocations").read_text().strip(),"")
            finally:
                app.terminate()
                app.wait(2)

    def test_failed_viewer_yields_to_the_native_viewer_once(self):
        import runpy
        import threading
        from unittest.mock import patch
        self.stop()
        native=self.base/"native"
        native.mkdir()
        for name in ("guesthouse-vm","guesthouse-screen"):
            shutil.copy(self.base/name,native/name)
        (native/"setting").write_text('{"app-windows":"on"}')
        self.script("guesthouse-screen",'echo tried >> "$GUESTHOUSE_PROGRAM/tries"\nexit 1')
        host=runpy.run_path(str(self.base/"host"))
        with patch.dict(os.environ,dict(GUESTHOUSE_MACHINE="test",GUESTHOUSE_PROGRAM=str(native),
                WAYLAND_DISPLAY="mock",GUESTHOUSE_PLUGIN_SOCKET=str(self.base/"run-notes/plugins/mock"))):
            a,b=socket.socketpair(socket.AF_UNIX,socket.SOCK_SEQPACKET)
            with a,b:
                a.settimeout(3)
                worker=threading.Thread(target=host["serve"],args=(b,),daemon=True)
                worker.start()
                self.assertEqual(json.loads(a.recv(65536))["t"],"hello")
                a.sendall(json.dumps(dict(t="hello",plugin="app-fit",v=1,settings={},granted=["events"],
                                          machine=dict(id="test",os="windows"))).encode())
                self.assertEqual(json.loads(a.recv(65536))["t"],"subscribe")
                try:
                    a.sendall(b'{"t":"event","kind":"signed-in"}')
                    messages=[json.loads(a.recv(65536))["text"] for _ in range(4)]
                    self.assertIn("Using the Guesthouse viewer",messages[-1])
                    self.assertEqual((native/"tries").read_text().splitlines(),["tried"])
                    self.assertEqual((native/"invocations").read_text().splitlines(),[""])
                finally:
                    a.sendall(b'{"t":"event","kind":"stopping"}')
                    worker.join(3)
                self.assertFalse(worker.is_alive())

    def test_task_border_only_on_explicit_opt_in_and_optional_viewer(self):
        import runpy
        from unittest.mock import patch
        impl=runpy.run_path(str(self.base/"host"))
        native=self.base/"base"
        native.mkdir()
        for name in ("guesthouse-screen","guesthouse-vm"):
            shutil.copy(self.base/name,native/name)
        with patch.dict(os.environ,dict(GUESTHOUSE_PROGRAM=str(native),WAYLAND_DISPLAY="mock",
                GUESTHOUSE_TASK_BORDER="on")), patch("subprocess.run") as show, patch("subprocess.Popen") as launch:
            show.return_value.stdout=b'{"app-windows":"on"}'
            for fallback in (False,True):
                for border in (False,True,"on",1):
                    impl["viewer_for"]("test","equivalent","linux",fallback,border)
                    env=launch.call_args.kwargs["env"]
                    expected="on" if border is True and not fallback else None
                    self.assertEqual(env.get("GUESTHOUSE_TASK_BORDER"),expected)
