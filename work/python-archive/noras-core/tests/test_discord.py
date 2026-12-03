import json
import unittest

from app.integrations.discord import (DESC_LIMIT, EMBEDS_PER_MESSAGE, MESSAGE_LIMIT,
                                      build_messages, escape_markdown)


class DiscordTests(unittest.TestCase):
    def test_short_report_is_one_embed_masked_and_escaped(self):
        msgs = build_messages("📘 รายงาน\nhost hermes_tools *x*\n- รายการ\nIP 10.1.2.3")
        self.assertEqual(len(msgs), 1)
        e = msgs[0]["embeds"][0]
        self.assertEqual(e["title"], "📘 รายงาน")
        self.assertIn("hermes\\_tools \\*x\\*", e["description"])
        self.assertIn("\\- รายการ", e["description"])
        self.assertNotIn("10.1.2.3", json.dumps(msgs, ensure_ascii=False))
        self.assertIn("timestamp", e)
        self.assertEqual(msgs[0]["allowed_mentions"], {"parse": []})

    def test_long_report_is_split_without_losing_lines(self):
        lines = [f"บรรทัดที่ {i:05d} " + "ก" * 80 for i in range(400)]   # ~37k chars
        msgs = build_messages("หัวข้อ\n" + "\n".join(lines))
        self.assertGreater(len(msgs), 1)
        text = ""
        for m in msgs:
            self.assertLessEqual(len(m["embeds"]), EMBEDS_PER_MESSAGE)
            total = sum(len(e["description"]) + len(e.get("title", "")) for e in m["embeds"])
            self.assertLessEqual(total, MESSAGE_LIMIT)
            for e in m["embeds"]:
                self.assertLessEqual(len(e["description"]), DESC_LIMIT)
                text += e["description"] + "\n"
        for i in (0, 199, 399):
            self.assertIn(f"บรรทัดที่ {i:05d}", text)
        self.assertEqual(msgs[1]["embeds"][0]["title"], "(ต่อ)")

    def test_escape(self):
        self.assertEqual(escape_markdown("a|b`c~d"), "a\\|b\\`c\\~d")
        self.assertEqual(escape_markdown("# head\n> q\n1. x"), "\\# head\n\\> q\n1\\. x")


if __name__ == "__main__":
    unittest.main()
