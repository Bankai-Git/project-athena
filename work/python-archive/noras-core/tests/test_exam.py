import unittest
from datetime import UTC, datetime

from app.analysis.exam import (build_report, hermes_answer_prompt, hermes_review_prompt,
                               night_start, parse_json, score, valid_question)

Q = {"question": "x?", "choices": {"A": "a", "B": "b", "C": "c", "D": "d"}, "answer": "B",
     "skill": "s1", "explanation": "e"}


class ExamTests(unittest.TestCase):
    def test_parse_json_inside_prose_and_fences(self):
        self.assertEqual(parse_json('ok ```json\n{"1": "A"}\n```'), {"1": "A"})
        self.assertEqual(parse_json('here: [{"a": 1}] done'), [{"a": 1}])

    def test_question_validation(self):
        self.assertTrue(valid_question(Q))
        self.assertFalse(valid_question({**Q, "answer": "E"}))
        self.assertFalse(valid_question({**Q, "choices": {"A": "a", "B": "b"}}))

    def test_score_and_wrong_items(self):
        correct, wrong = score([Q, Q, Q], {"1": "B", "2": "a", "3": "b"})
        self.assertEqual(correct, 2)
        self.assertEqual(wrong[0]["n"], 2)

    def test_night_start_is_today_or_yesterday_0100_bangkok(self):
        at = night_start(datetime(2026, 11, 25, 20, 0, tzinfo=UTC), "Asia/Bangkok")  # 03:00 on 26th
        self.assertEqual(at, datetime(2026, 11, 25, 18, 0, tzinfo=UTC))

    def test_exam_prompts_are_closed_book_and_hide_answers(self):
        prompt = hermes_answer_prompt("e1", 1, 4, 0, [Q], ["s1"])
        self.assertTrue(prompt.startswith("N.O.R.A.S. exam e1"))   # guard blocks web for this prefix
        self.assertIn("CLOSED-BOOK", prompt)
        self.assertNotIn('"answer"', prompt)
        self.assertNotIn("explanation", prompt)
        review = hermes_review_prompt("e1", [{"n": 1}])
        self.assertTrue(review.startswith("N.O.R.A.S. exam review e1"))
        self.assertIn("NOT a source", review)

    def test_report_has_everything_the_user_asked_for(self):
        details = {"studied": [{"topic": "WS-C3560CG", "minutes": 65, "status": "completed"}],
                   "sources": ["https://www.cisco.com/x"], "study_seconds": 3900,
                   "skills": ["cisco-link-updown-flap"]}
        cert = {"certified": True, "examiner": "typhoon", "certificate_id": "c1",
                "skills_sha256": "ab" * 32, "summary_th": "เรียนจริง"}
        report = build_report("completed", details, 100, 84, cert)
        for must in ("เรียนเรื่องอะไร", "เรียนจากใคร", "cisco.com", "1 ชั่วโมง 5 นาที",
                     "cisco-link-updown-flap", "84/100", "รับรองว่าเรียนจริง", "c1"):
            self.assertIn(must, report)


if __name__ == "__main__":
    unittest.main()


class ResendTests(unittest.TestCase):
    def test_unsent_learning_report_is_resent_after_outage(self):
        from datetime import UTC, datetime, timedelta
        from types import SimpleNamespace
        from unittest import mock

        import app.analysis.exam as mod

        row = SimpleNamespace(exam_id="e1", report="📘 รายงาน", reported_at=None)

        class Sess:
            def __init__(self, engine): pass
            def __enter__(self): return self
            def __exit__(self, *a): return False
            def begin(self): return self
            def get(self, model, key): return row
            def scalars(self, q): return SimpleNamespace(all=lambda: [row] if row.reported_at is None else [])

        sent = []

        class Notifier:
            fail = True
            def send(self, text):
                if self.fail:
                    raise OSError("portal")
                sent.append(text)

        runner = mod.ExamRunner.__new__(mod.ExamRunner)
        runner._engine, runner._notifier = None, Notifier()
        t0 = datetime(2026, 11, 25, 18, 32, tzinfo=UTC)
        with mock.patch.object(mod, "Session", Sess):
            self.assertEqual(runner.resend_unreported(t0), 0)
            self.assertEqual(runner.resend_unreported(t0 + timedelta(minutes=1)), 0)  # waits 5 min
            runner._notifier.fail = False
            self.assertEqual(runner.resend_unreported(t0 + timedelta(minutes=2)), 0)
            self.assertEqual(runner.resend_unreported(t0 + timedelta(minutes=5)), 1)
            self.assertEqual(runner.resend_unreported(t0 + timedelta(minutes=6)), 0)
        self.assertEqual(sent, ["📘 รายงาน"])
        self.assertIsNotNone(row.reported_at)


class NightRulesTests(unittest.TestCase):
    """User decision 2026-11-26: >= 3 certified skills, per-skill certification, requeue."""

    def runner(self, verdict):
        from types import SimpleNamespace
        import app.analysis.exam as mod
        r = mod.ExamRunner.__new__(mod.ExamRunner)
        r._external = SimpleNamespace(model="typhoon-test")
        r._ask_json = lambda prompt, max_tokens: verdict
        return r

    def test_night_passes_only_with_three_skills_practical_current_reliable(self):
        ok = {"practical": True, "current": True, "reliable": True}
        skills = {"a": "", "b": "", "c": "", "d": ""}
        r = self.runner({"skills": [dict(ok, name="a"), dict(ok, name="b"),
                                    dict(ok, name="c", current=False), dict(ok, name="zzz")]})
        cert = r._certify("e1", "2026-11-26", [], skills, 100, 90, [])
        self.assertEqual(cert["certified_skills"], ["a", "b"])  # c outdated, zzz not a skill
        self.assertFalse(cert["certified"])                       # only 2 of 3
        r = self.runner({"skills": [dict(ok, name=n) for n in "abc"]})
        self.assertTrue(r._certify("e1", "n", [], skills, 100, 60, [])["certified"])
        self.assertFalse(r._certify("e1", "n", [], skills, 100, 59, [])["certified"])  # score

    def test_report_shows_each_skill_and_the_requeue(self):
        cert = {"certified": False, "examiner": "typhoon", "certificate_id": "c1", "skills_sha256": "ab" * 32,
                "min_skills": 3, "certified_skills": ["a"],
                "skill_checks": [{"name": "a", "practical": True, "current": True, "reliable": True,
                                  "certified": True, "reason_th": "ดี"},
                                 {"name": "b", "practical": True, "current": False, "reliable": True,
                                  "certified": False, "reason_th": "ล้าสมัย"}]}
        details = {"studied": [], "retest": {"questions": 10, "correct": 7},
                   "requeued": ["seed:cisco-2900-isr"]}
        report = build_report("completed", details, 100, 80, cert)
        for must in ("ใช้ได้จริง · ทันสมัย · เชื่อถือได้", "b: ✅❌✅ ไม่รับรอง (ล้าสมัย)",
                     "1/3", "ไม่ผ่าน", "สอบซ่อม", "7/10", "seed:cisco-2900-isr"):
            self.assertIn(must, report)

    def test_topic_without_a_certified_skill_is_requeued(self):
        from datetime import UTC, datetime, timedelta
        from types import SimpleNamespace
        from unittest import mock
        import app.analysis.exam as mod
        t0 = datetime(2026, 11, 26, 0, 15, tzinfo=UTC)
        good = SimpleNamespace(topic_key="t-good", requested_at=t0, completed_at=t0 + timedelta(minutes=30),
                               status="completed", error=None)
        bad = SimpleNamespace(topic_key="t-bad", requested_at=t0 + timedelta(minutes=31),
                              completed_at=t0 + timedelta(minutes=60), status="completed", error=None)

        class Sess:
            def __init__(self, engine): pass
            def __enter__(self): return self
            def __exit__(self, *a): return False
            def begin(self): return self
            def scalars(self, q): return [good, bad]

        saves = [{"at": (t0 + timedelta(minutes=20)).isoformat(), "session_kind": "learning", "skills": ["s1"]},
                 {"at": (t0 + timedelta(minutes=50)).isoformat(), "session_kind": "learning", "skills": ["s2"]}]
        r = mod.ExamRunner.__new__(mod.ExamRunner)
        r._engine = None
        with mock.patch.object(mod, "Session", Sess):
            out = r._requeue(t0, t0 + timedelta(hours=1), saves, {"s1"}, "no certified skill")
        self.assertEqual(out, ["t-bad"])
        self.assertEqual((good.status, bad.status), ("completed", "failed"))
