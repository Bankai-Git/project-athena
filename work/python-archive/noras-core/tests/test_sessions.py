import unittest
from datetime import UTC, datetime, timedelta
from types import SimpleNamespace
from unittest import mock

from app.analysis.sessions import (LearningSession, last_regular_session, offer_text,
                                   regular_session)

BKK = timedelta(hours=7)


def bkk(h, m=0, day=27):
    return datetime(2026, 11, day, h, m, tzinfo=UTC) - BKK


class SessionWindowTests(unittest.TestCase):
    def test_regular_window(self):
        s = regular_session(bkk(2), "01:00-05:00", "Asia/Bangkok")
        self.assertEqual((s.start, s.end), (bkk(1), bkk(5)))
        self.assertIsNone(regular_session(bkk(6), "01:00-05:00", "Asia/Bangkok"))
        self.assertIsNone(regular_session(bkk(0, 59), "01:00-05:00", "Asia/Bangkok"))

    def test_last_ended_session(self):
        self.assertEqual(last_regular_session(bkk(9), "01:00-05:00", "Asia/Bangkok").end, bkk(5))
        # at 03:00 tonight's window is still open: the last ended one is yesterday's
        self.assertEqual(last_regular_session(bkk(3), "01:00-05:00", "Asia/Bangkok").end, bkk(5, day=26))

    def test_offer_text(self):
        t = offer_text(95, LearningSession(bkk(1), bkk(5)), "Asia/Bangkok", bkk(22))
        for must in ("95 นาที", "01:00–05:00", "22:00", "ชดเชย 2 ชั่วโมง"):
            self.assertIn(must, t)


class Net:
    def __init__(self, web=True, ai=True):
        self.web, self.ai = web, ai

    def status(self, max_age=0):
        return self.web, self.ai, "test"


class Tracker:
    def __init__(self):
        self.events = []

    def down(self, start, now, detail):
        self.events.append("down")

    def up(self, now):
        self.events.append("up")


def worker(net, tracker, session, exam=None):
    from app.analysis.learning import LearningWorker
    w = LearningWorker.__new__(LearningWorker)
    w._window, w._tz, w._max = "00:00-05:00", "Asia/Bangkok", 8
    w._net, w._tracker, w._notifier, w._exam = net, tracker, None, exam
    w._engine = None
    w._analysis_waiting = lambda: False
    w._learning_busy = lambda: False
    w._enough_skills = lambda now, start=None: False
    w._exam_done = lambda start: False
    w._outbox = SimpleNamespace(claim_due=lambda **kw: [])
    return w


class PauseResumeTests(unittest.TestCase):
    def run_once(self, w, now):
        import app.analysis.learning as mod
        planned = []
        with mock.patch("app.analysis.sessions.current_session", lambda e, n, win, tz: regular_session(n, win, tz)), \
                mock.patch.object(mod, "plan_topic", lambda *a, **k: planned.append(k)):
            result = w.process_one(now)
        return result, planned

    def test_no_internet_pauses_learning_and_records_it(self):
        t = Tracker()
        result, planned = self.run_once(worker(Net(web=False), t, None), bkk(2))
        self.assertEqual((result, planned, t.events), (0, [], ["down"]))

    def test_internet_back_resumes_in_the_same_session(self):
        t = Tracker()
        _, planned = self.run_once(worker(Net(web=True), t, None), bkk(2, 30))
        self.assertEqual(t.events, ["up"])
        self.assertEqual(planned[0]["session_start"], bkk(0))

    def test_exam_waits_for_the_external_ai_while_there_is_time(self):
        ran = []
        exam = SimpleNamespace(run=lambda now, **k: ran.append(k), resend_unreported=lambda now: 0)
        w = worker(Net(web=True, ai=False), Tracker(), None, exam)
        self.run_once(w, bkk(3, 20))            # written exam hour 03:00-04:00, 40 min left: wait
        self.assertEqual(ran, [])
        self.run_once(w, bkk(3, 40))            # 20 min left: run (it fails and requeues if still down)
        self.assertEqual(ran[0]["night_from"], bkk(0))


class OfferTests(unittest.TestCase):
    def test_decision_creates_a_makeup_window_once(self):
        import app.analysis.sessions as mod
        from uuid import uuid4
        row = SimpleNamespace(decision=None, decided_by=None, decided_at=None, expires_at=bkk(22),
                              session_start=bkk(1))
        added = []

        class Sess:
            def __init__(self, engine): pass
            def __enter__(self): return self
            def __exit__(self, *a): return False
            def begin(self): return self
            def get(self, model, key): return row
            def add(self, obj): added.append(obj)

        with mock.patch.object(mod, "Session", Sess):
            msg = mod.decide_offer(None, str(uuid4()), 2, "admin", now=bkk(9))
            self.assertIn("อนุมัติ", msg)
            self.assertEqual((row.decision, len(added)), ("approved", 1))
            self.assertEqual(added[0].end_at - added[0].start_at, timedelta(hours=2))
            self.assertIn("ตัดสินแล้ว", mod.decide_offer(None, str(uuid4()), 2, "x", now=bkk(9)))
            row.decision = None
            self.assertIn("หมดเวลา", mod.decide_offer(None, str(uuid4()), 2, "x", now=bkk(22, 1)))


class CrossCheckTests(unittest.TestCase):
    def check(self, local_ok, zbx):
        from app.analysis.sessions import NetCheck
        n = NetCheck("", zabbix=lambda: zbx)
        n._probe = lambda url: (local_ok, "HTTP 200" if local_ok else "URLError")
        return n.status(max_age=0)[0]

    def test_down_only_when_core_and_zabbix_agree(self):
        self.assertFalse(self.check(False, (False, "Zabbix(OS) down")))
        self.assertTrue(self.check(True, (True, "Zabbix(OS) up")))
        self.assertTrue(self.check(False, (True, "Zabbix(OS) up")))    # NORAS-side fault
        self.assertTrue(self.check(True, (False, "Zabbix(OS) down")))
        self.assertFalse(self.check(False, (None, "Zabbix unreachable")))  # Core decides alone

    def test_zabbix_reader(self):
        from app.analysis.sessions import zabbix_internet
        c = SimpleNamespace(call=lambda m, p: [{"lastvalue": "0", "lastclock": "1000"}])
        self.assertEqual(zabbix_internet(c, now=1030)[0], False)
        self.assertIsNone(zabbix_internet(c, now=2000)[0])           # stale
        self.assertIsNone(zabbix_internet(SimpleNamespace(call=lambda m, p: []), now=1)[0])


if __name__ == "__main__":
    unittest.main()
