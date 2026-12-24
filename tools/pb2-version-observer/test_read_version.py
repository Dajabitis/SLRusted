import hashlib
import unittest

from read_version import LABEL, LABAPI, MARK, VERSIONING, observe

RUN = "00000000-0000-4000-8000-000000000001"
OBS = "00000000-0000-4000-8000-000000000002"
LINE = (b"[INFO] " + MARK + b"run=" + RUN.encode() + b" observer=" + OBS.encode() + b" versioning=" +
        VERSIONING["windows"] + b" labapi=" + LABAPI + b" label=" + LABEL + b" major=7 minor=0 revision=255\r\n")


class VersionTest(unittest.TestCase):
    def test_numeric_fields_not_label_prefix(self):
        rows = [b"ignored server line\n", LINE]
        result = observe(rows, RUN, OBS, "windows")
        self.assertEqual(result["game_version"], "7.0.255")
        self.assertEqual(result["stock_log_sha256"], hashlib.sha256(b"".join(rows)).hexdigest())

    def test_no_marker_duplicate_or_different_identity(self):
        for rows in ([], [LINE, LINE], [LINE.replace(OBS.encode(), RUN.encode())], [LINE.replace(VERSIONING["windows"], LABAPI)],
                     [LINE.replace(LABEL, b"pb1")], [LINE.replace(RUN.encode(), OBS.encode())]):
            with self.subTest(rows=rows), self.assertRaises(ValueError):
                observe(rows, RUN, OBS, "windows")

    def test_linux_separate_versioning_binary(self):
        linux = LINE.replace(VERSIONING["windows"], VERSIONING["linux"])
        self.assertEqual(observe([linux], RUN, OBS, "linux")["game_version"], "7.0.255")
        for line, platform in ((linux, "windows"), (LINE, "linux")):
            with self.subTest(platform=platform), self.assertRaises(ValueError):
                observe([line], RUN, OBS, platform)

    def test_out_of_range_noncanonical_or_truncated(self):
        for altered in (b"256", b"001", b"", b"-1", b"3 extra"):
            with self.subTest(altered=altered), self.assertRaises(ValueError):
                observe([LINE.replace(b"255", altered)], RUN, OBS, "windows")


if __name__ == "__main__":
    unittest.main()
