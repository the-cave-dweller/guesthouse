from pathlib import Path
import sys
import tempfile
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "bin"))
import drag
import folders


class LocalizedFolders(unittest.TestCase):
    def test_labels_are_local_to_the_profile(self):
        plan = dict(dirs={"PICTURES": "/user/Imágenes", "VIDEOS": "/user/Mis vídeos"})
        self.assertEqual(folders.labels(plan)["PICTURES"], "PICTURES")
        plan.update(localized=True)
        self.assertEqual(folders.mount_names(plan), {"Imágenes": "PICTURES", "Mis vídeos": "VIDEOS"})
        plan.update(legacy_roles=["PICTURES", "../alien"])
        self.assertEqual(folders.mount_names(plan), {
            "Imágenes": "PICTURES", "PICTURES": "PICTURES", "Mis vídeos": "VIDEOS"})

    def test_path_components_never_claim_another_role(self):
        for name in ("", "..", ".private", "CON", "lpt1", "a*", "a\\b", "a\n", "a ", "Videos",
                     "Extra-0000000000", "x" * 65):
            plan = dict(localized=True, dirs={"MUSIC": "/" + name})
            self.assertEqual(folders.labels(plan)["MUSIC"], "MUSIC", name)
        plan = dict(localized=True, dirs={"DOWNLOAD": "/first/Data", "MUSIC": "/second/data"})
        self.assertEqual(folders.labels(plan), {"DOWNLOAD": "Data", "MUSIC": "MUSIC"})
        with self.assertRaises(ValueError):
            folders.mount_names(dict(localized=True, dirs={"../bad": "/safe"}))

    def test_migrated_aliases_use_the_same_filtered_view_and_drag(self):
        with tempfile.TemporaryDirectory() as td:
            root = Path(td) / "share"
            source = Path(td) / "Imágenes"
            for p in (root, source, root / source.name):
                p.mkdir()
            item = root / source.name / "fóto.png"
            item.touch()
            st = source.stat()
            ids = [st.st_dev, st.st_ino]
            plan = dict(personal=True, root=str(root), dirs={"PICTURES": str(source)},
                        localized=True, folder_ids={"PICTURES": ids}, legacy_roles=["PICTURES"])
            mounts = folders.Mounts()
            with patch.object(mounts, "start") as start:
                mounts.attach(plan, Path(td))
                self.assertEqual(start.call_count, 2)
                for label in ("Imágenes", "PICTURES"):
                    start.assert_any_call(source, root / label, ids, folders.shortcut_targets("PICTURES", "Imágenes"))
            with patch.object(Path, "is_mount", return_value=True):
                self.assertEqual(folders.shared_path(plan, source / item.name), "Imágenes\\fóto.png")
                for label in ("Imágenes", "IMA\u0301GENES", "PICTURES", "pictures"):
                    self.assertEqual(drag.resolve(plan, [label + "/" + item.name]), [item])
                self.assertFalse(drag.resolve(plan, ["Imágenes/../file"]))
                self.assertFalse(drag.resolve(plan, ["Imágenes/fóto.png", "PICTURES/fóto.png"]))

    def test_mixed_locales_use_role_ids_and_preserve_non_latin_text(self):
        for name in ("Downloads", "Téléchargements", "Загрузки", "ダウンロード", "التنزيلات",
                     "下载", "다운로드", "डाउनलोड", "İndirilenler", "הורדות"):
            with self.subTest(name=name):
                plan = dict(localized=True, dirs={"DOWNLOAD": "/user/" + name})
                self.assertEqual(folders.mount_names(plan), {name: "DOWNLOAD"})
        plan = dict(localized=True, dirs={"DOWNLOAD": "/a/Ve\u0301los", "MUSIC": "/b/Vélos"})
        self.assertEqual(folders.mount_names(plan), {"Vélos": "DOWNLOAD", "MUSIC": "MUSIC"})

    def test_stream_drive_exposes_only_confirmed_mounts(self):
        with tempfile.TemporaryDirectory() as root:
            plan = dict(root=root, personal=True, localized=True, legacy_roles=["VIDEOS"],
                        dirs={"VIDEOS": "/user/Mis vídeos"})
            def reply(machine, operation, data):
                self.assertEqual(data["roles"], ["Mis vídeos", "VIDEOS"])
                (Path(root) / ("GH-" + data["request"] + ".txt")).write_text("ready L:")
            with patch.object(folders.time, "sleep"), patch.object(Path, "is_mount", return_value=True):
                self.assertEqual(folders.large_drive("test", plan, "0" * 20, reply), "L:")

    def test_shell_request_keeps_role_and_name_separate(self):
        with tempfile.TemporaryDirectory() as td:
            plan = dict(root=td, localized=True, dirs={"VIDEOS": "/user/Vídeos"})
            def reply(machine, operation, data):
                self.assertEqual(data["keys"], ["VIDEOS"])
                self.assertEqual(data["names"], {"VIDEOS": "Vídeos"})
                (Path(td) / ("GH-" + data["request"] + ".txt")).write_text("VIDEOS=shared")
            with patch.object(folders.time, "sleep"):
                folders.redirect("test", plan, "a" * 20, reply)
            self.assertEqual(list(Path(td).iterdir()), [])

    def test_challenges_bind_one_root_and_clean_up_after_a_failure(self):
        with tempfile.TemporaryDirectory() as td:
            root = Path(td) / "Otro volumen" / "Renée"
            root.mkdir(parents=True)
            with self.assertRaisesRegex(ValueError, "unavailable"):
                with folders.challenge(root) as (first, proof):
                    self.assertEqual(proof.parent, root)
                    self.assertEqual(proof.read_text(), first)
                    self.assertEqual(proof.stat().st_mode & 0o777, 0o600)
                    with folders.challenge(root) as (second, path):
                        self.assertNotEqual(first, second)
                        self.assertTrue(path.exists())
                    self.assertTrue(proof.exists())
                    raise ValueError("unavailable")
            self.assertEqual(list(root.iterdir()), [])
