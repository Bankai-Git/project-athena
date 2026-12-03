import unittest

from app.analysis.practical import clean_config, comparable, practical_prompt, skill_writing_prompt

CFG = "! Chassis\n! Last configuration change at 12:00\nversion 12.2\n!\nntp clock-period 123\nhostname SW\n" \
      "interface Gi1/0/40\n description x\nend\n\n! trailing\n"


class PracticalHelperTests(unittest.TestCase):
    def test_clean_and_compare_ignore_comments_and_clock_drift(self):
        self.assertTrue(clean_config(CFG).startswith("version 12.2"))
        self.assertTrue(clean_config(CFG).rstrip().endswith("end"))
        other = CFG.replace("12:00", "13:00").replace("clock-period 123", "clock-period 999")
        self.assertEqual(comparable(CFG), comparable(other))
        self.assertNotEqual(comparable(CFG), comparable(CFG.replace("description x", "description y")))

    def test_prompts_are_offline_and_name_their_session_kind(self):
        p = practical_prompt("e1", "## note-1\nfact", [{"n": 1, "task_en": "t"}], "TOKEN", ["sw-2960s-01"])
        self.assertTrue(p.startswith("N.O.R.A.S. practical exam e1"))
        for must in ("internet is blocked", "ONLY YOUR NOTES", "/exam/cli", "Bearer TOKEN", "Never try the management port"):
            self.assertIn(must, p)
        w = skill_writing_prompt("e1", "## note-1\nfact", {"passed": 1})
        self.assertTrue(w.startswith("N.O.R.A.S. skill writing e1"))
        self.assertIn("One skill per device model", w)


if __name__ == "__main__":
    unittest.main()
