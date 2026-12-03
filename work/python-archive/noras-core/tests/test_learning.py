import unittest
from types import SimpleNamespace
from uuid import uuid4

from datetime import UTC, datetime

from app.analysis.learning import build_learn_prompt, in_learning_window, is_test


class LearningTests(unittest.TestCase):
    def test_test_and_temporary_hosts_are_skipped(self):
        self.assertTrue(is_test({"host": "noras-test-sw01", "name": "x", "host_groups": []}))
        self.assertTrue(is_test({"host": "sw1", "name": "x", "host_groups": ["NORAS/Temp devices"]}))
        self.assertTrue(is_test({"host": "sw1", "name": "ทดสอบ alert", "host_groups": []}))
        self.assertFalse(is_test({"host": "core-sw01", "name": "Link down", "host_groups": ["NORAS/Network devices"]}))

    def test_prompt_cites_admin_and_marks_ai_as_hypothesis(self):
        row = SimpleNamespace(learning_id=uuid4(), zabbix_event_id="77", host="core-sw01",
                              problem_name="Gi0/1 down", admin_note="SFP replaced; fixed")
        prompt = build_learn_prompt(row, "maybe a cable", 3)
        self.assertIn("noras-learning-policy", prompt)
        self.assertIn("admin:ack:77", prompt)
        self.assertIn("hypothesis, NOT a source", prompt)
        self.assertIn('"same_problem_on_this_host_last_30_days": 3', prompt)


class LearningWindowTests(unittest.TestCase):
    def test_only_between_1_and_5_bangkok_time(self):
        at = lambda h, m=0: datetime(2026, 11, 25, h, m, tzinfo=UTC)  # Bangkok = UTC+7
        self.assertTrue(in_learning_window(at(18, 0)))    # 01:00
        self.assertTrue(in_learning_window(at(21, 59)))   # 04:59
        self.assertFalse(in_learning_window(at(22, 0)))   # 05:00
        self.assertFalse(in_learning_window(at(17, 59)))  # 00:59
        self.assertFalse(in_learning_window(at(7, 0)))    # 14:00


class NightWorkerTests(unittest.TestCase):
    def worker(self):
        from app.analysis.learning import LearningWorker
        w = LearningWorker.__new__(LearningWorker)
        w._window, w._tz, w._max = "01:00-05:00", "Asia/Bangkok", 3
        w._engine = None
        return w

    def test_does_nothing_outside_the_window(self):
        w = self.worker()
        w._analysis_waiting = lambda: self.fail("must not even look at the queue")
        self.assertEqual(w.process_one(datetime(2026, 11, 25, 7, 0, tzinfo=UTC)), 0)  # 14:00

    def test_waits_while_an_analysis_is_due(self):
        w = self.worker()
        w._analysis_waiting = lambda: True
        self.assertEqual(w.process_one(datetime(2026, 11, 25, 19, 0, tzinfo=UTC)), 0)  # 02:00

    def test_timeout_ends_with_the_window(self):
        w = self.worker()
        self.assertEqual(w._seconds_left(datetime(2026, 11, 25, 21, 0, tzinfo=UTC)), 3600)  # 04:00

    def test_topic_prompt_follows_policy(self):
        from app.analysis.learning import build_topic_prompt
        prompt = build_topic_prompt("t1", "WS-C2960S-48TD-L IOS 12.2(55)SE7: common problems")
        for must in ("noras-learning-policy", "at most TWO pages", "NOTE-TAKING ONLY", "[note]",
                     "do not create or patch skills", "no internet then", "never IP/MAC",
                     "Cite only pages that load"):
            self.assertIn(must, prompt)


if __name__ == "__main__":
    unittest.main()


class MinimumSkillsTests(unittest.TestCase):
    def test_keeps_planning_until_three_skills(self):
        from datetime import UTC, datetime
        from types import SimpleNamespace
        from app.analysis.learning import LearningWorker
        w = LearningWorker.__new__(LearningWorker)
        w._tz, w._window = "Asia/Bangkok", "01:00-05:00"
        now = datetime(2026, 11, 25, 19, 0, tzinfo=UTC)
        w._exam = SimpleNamespace(skills_since=lambda since: 2)
        self.assertFalse(w._enough_skills(now))
        w._exam = SimpleNamespace(skills_since=lambda since: 3)
        self.assertTrue(w._enough_skills(now))
        w._exam = None   # no external AI: the old max-topics rule
        self.assertFalse(w._enough_skills(now))


class SessionPhaseTests(unittest.TestCase):
    def test_three_one_one_hours(self):
        from datetime import UTC, datetime
        from types import SimpleNamespace
        from app.analysis.learning import LearningWorker
        start = datetime(2026, 11, 27, 6, 0, tzinfo=UTC)          # 13:00 Bangkok
        learn_end, written_end = LearningWorker.phases(SimpleNamespace(start=start))
        self.assertEqual((learn_end.hour, written_end.hour), (9, 10))   # 16:00 and 17:00 Bangkok

    def test_topics_come_from_the_database_only(self):
        from unittest import mock
        from app.analysis import learning
        session = mock.Mock()
        session.execute.side_effect = Exception("no views")
        self.assertEqual(learning.candidate_topics(session), [])


class RetryTests(unittest.TestCase):
    def test_a_topic_without_notes_is_tried_once_more(self):
        from datetime import UTC, datetime
        from unittest import mock
        from app.analysis import learning
        start = datetime(2026, 11, 27, 6, 0, tzinfo=UTC)
        added = []

        def run(prior):
            session = mock.MagicMock()
            session.__enter__.return_value = session
            session.scalar.return_value = 0
            session.scalars.return_value = []
            session.execute.return_value.all.return_value = prior
            session.add.side_effect = added.append
            with mock.patch.object(learning, "Session", return_value=session), \
                    mock.patch.object(learning, "candidate_topics", return_value=[("model:X", "X topic", "inventory")]):
                return learning.plan_topic(None, start, max_per_night=8, session_start=start)

        self.assertEqual(run([("model:X", "No notes recorded.")]), "model:X#retry")
        self.assertIsNone(run([("model:X", "No notes recorded."), ("model:X#retry", "No notes recorded.")]))
        self.assertIsNone(run([("model:X", "Recorded 3 notes.")]))


class FreshAndScaleTests(unittest.TestCase):
    def test_short_session_keeps_the_proportions(self):
        from datetime import UTC, datetime, timedelta
        from types import SimpleNamespace
        from app.analysis.learning import LearningWorker
        start = datetime(2026, 11, 29, 13, 15, tzinfo=UTC)
        learn_end, written_end = LearningWorker.phases(SimpleNamespace(start=start, end=start + timedelta(hours=2.5)))
        self.assertEqual((learn_end - start, written_end - learn_end), (timedelta(hours=1.5), timedelta(minutes=30)))
        full = LearningWorker.phases(SimpleNamespace(start=start, end=start + timedelta(hours=5)))
        self.assertEqual(full[0] - start, timedelta(hours=3))

    def test_a_completed_try_without_notes_is_not_fresh(self):
        from datetime import UTC, datetime
        from unittest import mock
        from app.analysis import learning
        start = datetime(2026, 11, 29, 13, 15, tzinfo=UTC)
        session = mock.MagicMock()
        session.__enter__.return_value = session
        session.scalar.return_value = 0
        session.execute.return_value.all.return_value = [("model:X", "No notes recorded.")]
        with mock.patch.object(learning, "Session", return_value=session), \
                mock.patch.object(learning, "candidate_topics", return_value=[("model:X", "X", "inventory")]):
            self.assertEqual(learning.plan_topic(None, start, max_per_night=8, session_start=start), "model:X#retry")
