"""Deterministic Windows Job identity controls. No Win32 calls or processes."""
from pathlib import Path
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import windows_job_guard as guard


class FakeProcess:
    def __init__(self):
        self.pid = 42
        self.created = 12.0
        self.image = 'dotnet.exe'
        self.live = True

    def create_time(self):
        return self.created

    def name(self):
        return self.image

    def is_running(self):
        return self.live


class FakeJob:
    def __init__(self):
        self.h = object()
        self.proc = FakeProcess()
        self.raw = {'pid': 42, 'creation_filetime': 123456789}
        self.live = True
        self.member_ok = True
        self.inaccessible = False
        self.bind_calls = []

    def process(self, pid):
        if self.inaccessible:
            raise PermissionError('synthetic unavailable')
        if self.proc is None:
            raise ProcessLookupError('synthetic gone')
        return self.proc

    def bind(self, pid):
        self.bind_calls.append(pid)
        if not self.member_ok:
            raise PermissionError('outside private job')
        return self.h, self.raw.copy()

    def member(self, h):
        return self.member_ok

    def identity(self, h):
        if h is not self.h:
            raise RuntimeError('wrong handle')
        return self.raw.copy()

    def signaled(self, h):
        return not self.live


class JobIdentityTests(unittest.TestCase):
    def setUp(self):
        self.job = FakeJob()
        self.ledger = guard.Ledger(self.job, self.job.process, self.job.identity, self.job.signaled)

    def classify(self, created=12.0, name='dotnet.exe'):
        return self.ledger.classify(42, name, created)['status']

    def test_own_short_lived_exact_bound_then_gone(self):
        self.assertEqual(self.classify(), 'BOUND_LIVE_JOB_MEMBER')
        self.job.live, self.job.proc = False, None
        self.assertEqual(self.classify(), 'CONFIRMED_OWNED_GONE')
        self.assertEqual(self.job.bind_calls, [42])

    def test_pid_reuse(self):
        self.assertEqual(self.classify(), 'BOUND_LIVE_JOB_MEMBER')
        self.job.proc.created = 13.0
        self.assertEqual(self.classify(created=13.0), 'REJECT')

    def test_parent_exit_between_snapshots_known_live_member(self):
        # No parent traversal is consulted: proof is exact live kernel member.
        self.assertEqual(self.classify(), 'BOUND_LIVE_JOB_MEMBER')
        self.assertEqual(self.job.bind_calls, [42])

    def test_parent_exit_between_snapshots_unknown_gone_stays_reject(self):
        self.job.proc, self.job.live = None, False
        self.assertEqual(self.classify(), 'REJECT')

    def test_foreign_process_rejected_never_assigned(self):
        self.job.member_ok = False
        self.assertEqual(self.classify(), 'REJECT')
        self.assertFalse(self.ledger.known)

    def test_survivor_after_parent_exit_rejects(self):
        self.assertEqual(self.classify(), 'BOUND_LIVE_JOB_MEMBER')
        self.assertEqual(guard.stage_disposition(0, 1, [42], False, [], [])[0], 'REJECT')

    def test_inaccessible_unknown_process(self):
        self.job.inaccessible = True
        self.assertEqual(self.classify(), 'REJECT')

    def test_inaccessible_previous_live_process(self):
        self.assertEqual(self.classify(), 'BOUND_LIVE_JOB_MEMBER')
        self.job.inaccessible = True
        self.assertEqual(self.classify(), 'REJECT')

    def test_retained_handle_filetime_change(self):
        self.assertEqual(self.classify(), 'BOUND_LIVE_JOB_MEMBER')
        self.job.raw['creation_filetime'] += 1
        self.assertEqual(self.classify(), 'REJECT')

    def test_forbidden_name_cannot_be_waived_by_caller(self):
        l = guard.Ledger(self.job, self.job.process, self.job.identity, self.job.signaled, forbidden=())
        self.assertEqual(l.classify(42, 'vctip.exe', 12.0)['status'], 'REJECT')
        self.assertEqual(self.job.bind_calls, [])

    def test_natural_exact_zero(self):
        self.assertEqual(self.classify(), 'BOUND_LIVE_JOB_MEMBER')
        self.job.live, self.job.proc = False, None
        self.assertEqual(self.classify(), 'CONFIRMED_OWNED_GONE')
        self.assertEqual(guard.stage_disposition(0, 0, [], True, [], [])[0], 'PASS')
        self.assertEqual(guard.stage_disposition(0, 0, [], True, [], [99])[0], 'REJECT')

    def _prior(self, **kw):
        return {42: {'raw': self.job.raw.copy(), 'name': 'dotnet.exe', 'created': 12.0,
                     'handle': self.job.h, **kw}}

    def test_notice_only_never_seeds(self):
        self.assertIsNone(guard.seed_prior_binding(self.ledger, {}, 42, 'dotnet.exe', 12.0))
        self.assertFalse(self.ledger.known)
        self.job.live, self.job.proc = False, None
        self.assertEqual(self.classify(), 'REJECT')

    def test_prior_exact_live_capture_can_seed_known_gone(self):
        self.job.live, self.job.proc = False, None
        self.assertIsNone(guard.seed_prior_binding(self.ledger, self._prior(tool_violation=False), 42, 'dotnet.exe', 12.0))
        self.assertEqual(self.classify(), 'CONFIRMED_OWNED_GONE')
        self.assertEqual(self.job.bind_calls, [])

    def test_prior_creation_mismatch_or_tool_violation_rejects(self):
        self.assertEqual(guard.seed_prior_binding(self.ledger, self._prior(tool_violation=False), 42, 'dotnet.exe', 13.0)['status'], 'REJECT')
        self.assertEqual(guard.seed_prior_binding(self.ledger, self._prior(tool_violation=True), 42, 'dotnet.exe', 12.0)['status'], 'REJECT')
        self.assertFalse(self.ledger.known)

    def test_omitted_v7_native_and_fast_gone_capture_reject(self):
        for name in guard.REQUIRED_EXACT_IMAGES:
            with self.subTest(name=name):
                self.assertTrue(guard.native_policy_missing(name, {}, {}))
                self.assertFalse(guard.native_policy_missing(name, {name: object()}, {name: ()}))
        self.assertTrue(guard.native_policy_missing('RUSTUP.EXE', {'rustup.exe': object()}, {}))
        self.assertFalse(guard.native_policy_missing('dotnet.exe', {}, {}))
        self.job.live, self.job.proc = False, None
        # An exact prior live capture of a monitored native tool with no
        # approved image must remain a rejection after natural exit.
        for name in guard.REQUIRED_EXACT_IMAGES:
            prior = self._prior(name=name, tool_violation=guard.native_policy_missing(name, {}, {}))
            decision = guard.seed_prior_binding(self.ledger, prior, 42, name, 12.0)
            self.assertEqual(decision['status'], 'REJECT')
            self.assertFalse(self.ledger.known)

    def test_first_post_root_unsignaled_cannot_be_rescued(self):
        self.assertFalse(guard.post_handles_closed({'root_signaled': True, 'member_handles_signaled': [False]}, [True]))
        self.assertTrue(guard.post_handles_closed({'root_signaled': True, 'member_handles_signaled': [True]}, [True]))

    def test_late_capture_cannot_supply_missing_snapshot_identity(self):
        root = {'identity': {'pid': 41, 'creation_filetime': 123}, 'signaled': True}
        late = {'identity': self.job.raw.copy(), 'signaled': True}
        snap = {'held_roster': [root], 'pids': [42]}
        self.assertFalse(guard.snapshot_held_roster_valid(snap, [root, late]))
        self.assertTrue(guard.snapshot_held_roster_valid({'held_roster': [root, late], 'pids': [42]}, [root, late]))
        reused = {'identity': {'pid': 42, 'creation_filetime': 9}, 'signaled': True}
        self.assertFalse(guard.snapshot_held_roster_valid({'held_roster': [root, late], 'pids': []}, [root, reused]))

    def test_sticky_survivor_rejects_later_gone(self):
        self.assertTrue(guard.post_parent_live_observation(True, False, False))
        self.assertFalse(guard.post_parent_live_observation(False, False, False))
        self.assertFalse(guard.post_parent_live_observation(True, True, False))
        self.assertFalse(guard.post_parent_live_observation(True, False, True))
        self.job.live, self.job.proc = False, None
        decision = guard.seed_prior_binding(self.ledger, self._prior(post_parent_live=True), 42, 'dotnet.exe', 12.0)
        self.assertEqual(decision['status'], 'REJECT')
        self.assertFalse(self.ledger.known)


if __name__ == '__main__':
    unittest.main()
