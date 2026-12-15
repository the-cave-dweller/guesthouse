"""Exercise game selection in a temporary directory without a display or VM."""
from contextlib import contextmanager
from unittest.mock import patch
from pathlib import Path
import fcntl, json, os, runpy, socket, tempfile, threading, unittest

API = runpy.run_path(str(Path(__file__).resolve().parents[1]/"Windows/spatial-game-depth/bin/host"))

class Depth(unittest.TestCase):
    def test_names(self):
        self.assertEqual(API['names']("ExampleGame.exe, 007 First Light.exe, Steam.exe, MsEdge.exe, ../Alice.exe, ExampleGame.EXE, *"),{"examplegame","007-first-light"})
        self.assertEqual(API['names'](""),set())

    def test_screen_opt_in_and_renderer(self):
        self.assertEqual(API["selected"](dict(games="Screen.exe")), {"screen"})
        self.assertEqual(API["selected"](dict(games="", screen_game=True)), {"@screen"})
        self.assertEqual(API["selected"](dict(games="", screen_game="false")), set())
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            machine = root / "work"
            machine.mkdir()
            (root / "setup").mkdir()
            config = machine / "machine.json"
            config.write_text("{}")
            (root / "setup/setup.json").write_text('{"card":{"pci":"0000:01:00.0"}}')
            env = dict(GUESTHOUSE_STORE=tmp, GUESTHOUSE_MACHINES=tmp)
            self.assertEqual(API["render_card"]("work", env), b"0000:01:00.0")
            config.write_text('{"amd_gpu":"0000:0B:00.0"}')
            screen = root / "spatialhub-vm.work.@screen"
            active = API["Active"](root, "work")
            with patch.dict(os.environ, env):
                active.apply({"@screen"})
                self.assertEqual(screen.read_bytes(), b"pci=0000:0b:00.0")
                active.apply(set())
                self.assertFalse(screen.exists())
                screen.write_bytes(b"other")
                screen.chmod(0o600)
                with self.assertRaises(ValueError):
                    active.apply({"@screen"})
                self.assertEqual(screen.read_bytes(), b"other")
            config.write_text('{"amd_gpu":"invalid"}')
            self.assertEqual(API["render_card"]("work", env), b"")

    def test_revoke_and_session_change(self):
        with tempfile.TemporaryDirectory() as tmp, self.pair() as pair:
            link, client = pair
            root = Path(tmp)
            send = lambda **packet: link.sendall(json.dumps(packet).encode())
            read = lambda: json.loads(link.recv(65536))
            thread = threading.Thread(target=API["serve"],args=(client,root,"guest-test"),daemon=True)
            thread.start()
            hello = read()
            send(**hello,machine=dict(id="guest-test",os="windows"),granted=["events"],settings=dict(games="ExampleGame.exe"))
            self.assertEqual(read()['t'],'subscribe')
            self.assertFalse(list(root.iterdir()))
            for event in ["signed-in","guest-restarting","signed-in"]:
                send(t="event",kind=event)
                self.assertEqual(read()["level"],"ok")
                self.assertEqual(len(list(root.iterdir())),int(event=="signed-in"))
            file = root/"spatialhub-vm.guest-test.examplegame"
            with file.open() as lease:
                with self.assertRaises(BlockingIOError):
                    fcntl.flock(lease,fcntl.LOCK_SH|fcntl.LOCK_NB)
                send(t="settings",settings=dict(games="Cyberpunk2077.exe"))
                self.assertEqual(read()["level"],"ok")
                self.assertFalse(file.exists())
                fcntl.flock(lease,fcntl.LOCK_SH|fcntl.LOCK_NB)
            self.assertTrue((root/"spatialhub-vm.guest-test.cyberpunk2077").exists())
            send(t="revoked")
            thread.join(1)
            self.assertFalse(thread.is_alive())
            self.assertFalse(list(root.iterdir()))

    @staticmethod
    @contextmanager
    def pair():
        from contextlib import ExitStack
        with ExitStack() as stack:
            link, client = socket.socketpair(socket.AF_UNIX, socket.SOCK_SEQPACKET)
            for s in (link,client):
                stack.enter_context(s)
                s.settimeout(2)
            yield link,client
