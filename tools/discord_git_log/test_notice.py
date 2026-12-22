"""Offline tests; injected fake transports, no credentials or network."""
import copy
import datetime as dt
import hashlib
import json
import unittest
from unittest.mock import Mock
import notice

REF = "refs/heads/main"
BEFORE, HEAD = "1" * 40, "2" * 40
PUBLIC = "Improved local stability checks. Validation is in progress."
FAKE_WEBHOOK = "https://discord.com/api/webhooks/1234567890123456789/fake-test-token"
WEBHOOK_ID = "1234567890123456789"
MESSAGE_ID = "9876543210123456789"
NOW = dt.datetime(2026, 12, 22, 18, tzinfo=dt.timezone.utc)
REPO_ID, OWNER_ID = 24680, 13579
CAPTURE_ID, DELIVERY_ID = "1001", "1003"


def push():
    env = {"GITHUB_EVENT_NAME": "push", "GITHUB_RUN_ATTEMPT": "1", "GITHUB_RUN_ID": CAPTURE_ID,
           "GITHUB_REF": REF, "GITHUB_SHA": HEAD}
    event = {"ref": REF, "before": BEFORE, "after": HEAD, "created": False,
             "deleted": False, "forced": False, "size": 2,
             "commits": [{"id": "3" * 40, "message": "INTERNAL commit one", "author": {"name": "Private Author"}},
                         {"id": HEAD, "message": "INTERNAL commit two"}],
             "head_commit": {"id": HEAD, "message": "INTERNAL commit two"}}
    return env, event


def request_inputs(mode="publish"):
    capture = notice.capture_push(*push(), NOW.date())
    env = {"GITHUB_EVENT_NAME": "workflow_dispatch", "GITHUB_RUN_ATTEMPT": "1", "GITHUB_RUN_ID": DELIVERY_ID,
           "GITHUB_REF": REF, "GITHUB_SHA": HEAD, "GITHUB_ACTOR": "private-user", "GITHUB_ACTOR_ID": str(OWNER_ID),
           "GITHUB_REPOSITORY": "private/repository", "DISCORD_GIT_LOG_ENABLED": "true"}
    event = {"repository": {"id": REPO_ID, "private": True, "default_branch": "main",
                            "owner": {"id": OWNER_ID, "type": "User"}},
             "inputs": {"mode": mode, "push_run_id": CAPTURE_ID, "head": HEAD}}
    approval = {**capture, "webhook_id": WEBHOOK_ID, "channel_id": notice.CHANNEL_ID, "summary": PUBLIC}
    env["DISCORD_GIT_LOG_APPROVAL"] = json.dumps(approval)
    if mode == "live-test":
        env.update(DISCORD_GIT_LOG_ENABLED="false", DISCORD_GIT_LOG_TEST_ENABLED="true")
        event["inputs"].update(push_run_id="", head="")
        env["DISCORD_GIT_LOG_TEST_APPROVAL"] = json.dumps(
            {"anchor_run_id": CAPTURE_ID, "anchor_head": HEAD, "webhook_id": WEBHOOK_ID, "channel_id": notice.CHANNEL_ID,
             "payload_sha256": hashlib.sha256(notice.canonical(notice.synthetic())).hexdigest()})
    return env, event, capture


def history_mock(request):
    common = {"repository": {"id": REPO_ID}, "workflow_id": 1234, "path": notice.WORKFLOW,
              "head_branch": "main", "head_sha": HEAD, "run_attempt": 1, "actor": {"id": OWNER_ID},
              "created_at": "2026-12-22T17:00:00Z"}
    anchor = {**common, "id": int(CAPTURE_ID), "run_number": 10, "event": "push",
              "status": "completed", "conclusion": "success", "display_title": "capture"}
    current = {**common, "id": int(DELIVERY_ID), "run_number": 12, "event": "workflow_dispatch",
               "display_title": request["key"]}
    prior = {**common, "id": 1002, "run_number": 11, "event": "workflow_dispatch", "display_title": "dry-run"}
    rows = [current, prior, anchor]
    def get(env, key):
        if key == "runs/" + DELIVERY_ID:
            return current
        if key == "runs/" + CAPTURE_ID:
            return anchor
        if key == "runs/" + CAPTURE_ID + "/artifacts?per_page=100&page=1":
            return {"total_count":1,"artifacts":[{"name":"approved-push-metadata","expired":False,
                    "workflow_run":{"id":int(CAPTURE_ID),"head_sha":HEAD}}]}
        if key == "workflows/1234/runs?per_page=100&page=1":
            return {"total_count": len(rows), "workflow_runs": rows}
        raise ValueError("unavailable")
    return get, rows, current, anchor


class NoticeTests(unittest.TestCase):
    def approved(self):
        return notice.approved_request(*request_inputs(), NOW.date())

    def test_capture_is_minimal_and_strict(self):
        env, event = push()
        capture = notice.capture_push(env, event, NOW.date())
        self.assertEqual(capture, {"run_id": CAPTURE_ID, "before": BEFORE, "head": HEAD, "count": 2,
                                   "date": "2026-12-22"})
        for private in ("Private Author", "INTERNAL commit"):
            self.assertNotIn(private, json.dumps(capture))
        for key in ("created", "deleted", "forced"):
            env, event = push(); event[key] = True
            self.assertIsNone(notice.capture_push(env, event, NOW.date()))
        env, event = push(); event["commits"][0]["id"] = HEAD
        self.assertIsNone(notice.capture_push(env, event, NOW.date()))
        env, event = push(); event["size"] = 3
        self.assertIsNone(notice.capture_push(env, event, NOW.date()))
        for value in (None, {}, 123):
            env, event = push(); event["commits"][0]["message"] = value
            self.assertIsNone(notice.capture_push(env, event, NOW.date()))
            env, event = push(); event["commits"][1]["message"] = value
            event["head_commit"]["message"] = value
            self.assertIsNone(notice.capture_push(env, event, NOW.date()))
        env, event = push(); event["head_commit"] = []
        self.assertIsNone(notice.capture_push(env, event, NOW.date()))

    def test_owner_only_main_and_first_attempt(self):
        for mode in ("publish", "live-test"):
            for key, value in (("GITHUB_ACTOR_ID", "999"), ("GITHUB_RUN_ATTEMPT", "2"),
                               ("GITHUB_REF", "refs/heads/another"), ("GITHUB_EVENT_NAME", "push")):
                env, event, capture = request_inputs(mode); env[key] = value
                self.assertIsNone(notice.approved_request(env, event, capture, NOW.date()))
            env, event, capture = request_inputs(mode); event["repository"]["owner"]["type"] = "Organization"
            self.assertIsNone(notice.approved_request(env, event, capture, NOW.date()))

    def test_matching_approval_exact_public_payload_only(self):
        payload = self.approved()["payload"]
        self.assertEqual(payload["allowed_mentions"], {"parse": []})
        self.assertEqual(payload["embeds"][0]["description"], PUBLIC)
        self.assertEqual(payload["embeds"][0]["fields"][0]["value"], "2")
        for private in (CAPTURE_ID, BEFORE, HEAD, "private-user", "private/repository", FAKE_WEBHOOK):
            self.assertNotIn(private, json.dumps(payload))

    def test_bad_approval_and_unapproved_summary_denied(self):
        for key, value in (("run_id", "999"), ("before", HEAD), ("head", BEFORE), ("count", 3),
                           ("date", "2026-12-21"), ("summary", "@everyone"), ("summary", "private-user"),
                           ("summary", "https://example.invalid"), ("summary", "main"), ("channel_id", MESSAGE_ID)):
            env, event, capture = request_inputs(); approval = json.loads(env["DISCORD_GIT_LOG_APPROVAL"])
            approval[key] = value; env["DISCORD_GIT_LOG_APPROVAL"] = json.dumps(approval)
            self.assertIsNone(notice.approved_request(env, event, capture, NOW.date()))

    def test_default_off_and_mutually_exclusive_modes(self):
        env, event, capture = request_inputs(); env["DISCORD_GIT_LOG_ENABLED"] = ""
        self.assertIsNone(notice.approved_request(env, event, capture, NOW.date()))
        for mode, other in (("publish", "DISCORD_GIT_LOG_TEST_ENABLED"), ("live-test", "DISCORD_GIT_LOG_ENABLED")):
            env, event, capture = request_inputs(mode); env[other] = "true"
            self.assertIsNone(notice.approved_request(env, event, capture, NOW.date()))

    def test_fixed_live_test_payload_and_expiry(self):
        env, event, capture = request_inputs("live-test")
        request = notice.approved_request(env, event, capture, NOW.date())
        self.assertEqual(request["key"], "live-test")
        self.assertEqual(request["payload"], notice.synthetic())
        self.assertEqual(request["payload"]["embeds"][0]["fields"][0]["value"], "0")
        self.assertIsNone(notice.approved_request(env, event, capture, NOW.date()+dt.timedelta(days=1)))
        event["inputs"]["message"] = "unapproved"
        self.assertIsNone(notice.approved_request(env, event, capture, NOW.date()))

    def test_preflight_webhook_target_mismatch_denied(self):
        request = self.approved()
        target = {"id": WEBHOOK_ID, "channel_id": notice.CHANNEL_ID, "name": "SLRusted GitHub"}
        get = Mock(return_value=target)
        self.assertTrue(notice.target_matches(request, FAKE_WEBHOOK, get))
        get.assert_called_once_with(FAKE_WEBHOOK)
        for key, value in (("id", MESSAGE_ID), ("channel_id", MESSAGE_ID), ("name", "other")):
            self.assertFalse(notice.target_matches(request, FAKE_WEBHOOK, Mock(return_value={**target, key:value})))
        self.assertFalse(notice.target_matches(request, FAKE_WEBHOOK, Mock(side_effect=OSError())))

    def test_omitted_optional_dispatch_inputs_only_for_no_push_modes(self):
        for mode in ("dry-run", "live-test"):
            for inputs in ({"mode": mode}, {"mode": mode, "head": ""},
                           {"mode": mode, "push_run_id": ""}, {"mode": mode, "head": "", "push_run_id": ""}):
                self.assertEqual(notice._dispatch_inputs({"inputs": inputs}),
                                 {"mode": mode, "head": "", "push_run_id": ""})
            for value in (None, False, 0, [], {}, "unexpected"):
                self.assertIsNone(notice._dispatch_inputs({"inputs": {"mode": mode, "head": value}}))
                self.assertIsNone(notice._dispatch_inputs({"inputs": {"mode": mode, "push_run_id": value}}))
            self.assertIsNone(notice._dispatch_inputs({"inputs": {"mode": mode, "extra": ""}}))
        env, event, capture = request_inputs("live-test")
        event["inputs"] = {"mode": "live-test"}
        self.assertIsNotNone(notice.approved_request(env, event, capture, NOW.date()))
        env, event, capture = request_inputs()
        for key in ("push_run_id", "head"):
            candidate = copy.deepcopy(event)
            del candidate["inputs"][key]
            self.assertIsNone(notice.approved_request(env, candidate, capture, NOW.date()))
        for value in (None, "", 42, False, "wrong"):
            for key in ("push_run_id", "head"):
                candidate = copy.deepcopy(event)
                candidate["inputs"][key] = value
                self.assertIsNone(notice.approved_request(env, candidate, capture, NOW.date()))
        self.assertIsNone(notice._dispatch_inputs({"inputs": {}}))

    def test_history_complete_single_attempt_and_duplicate(self):
        for mode in ("publish", "live-test"):
            env, event, capture = request_inputs(mode)
            request = notice.approved_request(env, event, capture, NOW.date())
            get, rows, current, anchor = history_mock(request)
            self.assertTrue(notice.history_admits(env, event, request, NOW, get))
            # Historical failed/canceled/unknown run with exact key consumes admission.
            rows[1]["display_title"] = request["key"]
            rows[1]["conclusion"] = "failure"
            self.assertFalse(notice.history_admits(env, event, request, NOW, get))

    def test_history_missing_gap_expiry_untrusted_and_unavailable(self):
        env, event, capture = request_inputs(); request = self.approved()
        get, rows, current, anchor = history_mock(request)
        rows.pop(1)
        self.assertFalse(notice.history_admits(env, event, request, NOW, get))
        get, rows, current, anchor = history_mock(request)
        anchor["created_at"] = "2026-12-20T17:00:00Z"
        self.assertFalse(notice.history_admits(env, event, request, NOW, get))
        get, rows, current, anchor = history_mock(request)
        current["workflow_id"] = 555
        self.assertFalse(notice.history_admits(env, event, request, NOW, get))
        self.assertFalse(notice.history_admits(env, event, request, NOW, Mock(side_effect=OSError())))

    def test_history_documented_main_path_and_test_anchor_sha(self):
        env, event, capture = request_inputs("live-test")
        request = notice.approved_request(env, event, capture, NOW.date())
        self.assertEqual(request["expected_head"], HEAD)
        get, rows, current, anchor = history_mock(request)
        for row in rows:
            row["path"] = notice.WORKFLOW + "@main"
        self.assertTrue(notice.history_admits(env, event, request, NOW, get))
        current["path"] = notice.WORKFLOW + "@other"
        self.assertFalse(notice.history_admits(env, event, request, NOW, get))
        current["path"] = notice.WORKFLOW + "@main"
        anchor["head_sha"] = BEFORE
        self.assertFalse(notice.history_admits(env, event, request, NOW, get))
        approval = json.loads(env["DISCORD_GIT_LOG_TEST_APPROVAL"])
        del approval["anchor_head"]
        env["DISCORD_GIT_LOG_TEST_APPROVAL"] = json.dumps(approval)
        self.assertIsNone(notice.approved_request(env, event, capture, NOW.date()))

    def test_history_incomplete_or_duplicate_records(self):
        env, event, capture = request_inputs(); request = self.approved()
        get, rows, current, anchor = history_mock(request)
        rows.append(rows[1])
        self.assertFalse(notice.history_admits(env, event, request, NOW, get))
        get, rows, current, anchor = history_mock(request)
        def truncated(env, key):
            result = get(env, key)
            if "workflows/" in key:
                result["total_count"] += 1
            return result
        self.assertFalse(notice.history_admits(env, event, request, NOW, truncated))

    def test_dry_run_is_synthetic_not_release(self):
        payload = notice.synthetic()
        self.assertEqual(payload["allowed_mentions"], {"parse": []})
        self.assertEqual(payload["embeds"][0]["fields"][0]["value"], "0")
        self.assertIn("Dry-run example only", payload["embeds"][0]["description"])

    def reply(self):
        return {"id": MESSAGE_ID, "channel_id": notice.CHANNEL_ID, "webhook_id": WEBHOOK_ID,
                "content": "", "embeds": [{**self.approved()["payload"]["embeds"][0], "type": "rich"}]}

    def reply_bytes(self):
        return json.dumps(self.reply()).encode()

    def test_one_success_mock(self):
        post = Mock(return_value=(200, None, self.reply_bytes()))
        sleep = Mock()
        self.assertTrue(notice.deliver(self.approved(), FAKE_WEBHOOK, post=post, sleep=sleep))
        post.assert_called_once()
        sleep.assert_not_called()
        url, body = post.call_args.args
        self.assertEqual(json.loads(body), self.approved()["payload"])
        self.assertNotIn(FAKE_WEBHOOK.encode(), body)

    def test_explicit_429_at_most_one_retry_same_bytes(self):
        post = Mock(side_effect=[(429, "0.5", b""), (200, None, self.reply_bytes())])
        sleep = Mock()
        self.assertTrue(notice.deliver(self.approved(), FAKE_WEBHOOK, post=post, sleep=sleep))
        self.assertEqual(post.call_count, 2)
        self.assertEqual(post.call_args_list[0], post.call_args_list[1])
        sleep.assert_called_once_with(0.5)
        post = Mock(return_value=(429, "0", b""))
        self.assertFalse(notice.deliver(self.approved(), FAKE_WEBHOOK, post=post, sleep=Mock()))
        self.assertEqual(post.call_count, 2)

    def test_ambiguous_network_or_server_failure_not_retried(self):
        for result in ((None, None, b""), (500, None, b""), (302, None, b""), (400, None, b""), (429, "11", b""),
                       (429, None, b""), (429, "nan", b""), (204, None, b"")):
            post, sleep = Mock(return_value=result), Mock()
            self.assertFalse(notice.deliver(self.approved(), FAKE_WEBHOOK, post=post, sleep=sleep))
            post.assert_called_once()
            sleep.assert_not_called()
        post = Mock(side_effect=TimeoutError())
        self.assertFalse(notice.deliver(self.approved(), FAKE_WEBHOOK, post=post, sleep=Mock()))
        post.assert_called_once()

    def test_unconfirmed_reply_no_retry_and_no_success(self):
        variants = [b"", b"not-json", b"x" * (notice.MAX_REPLY + 1)]
        for field, value in (("id", "invalid"), ("channel_id", MESSAGE_ID), ("webhook_id", MESSAGE_ID),
                             ("content", "extra")):
            reply = self.reply()
            reply[field] = value
            variants.append(json.dumps(reply).encode())
        for field, value in (("description", "changed"), ("footer", {"text": "wrong"}),
                             ("color", 0), ("url", "https://example.invalid"),
                             ("fields", [{"name": "Commits", "value": "999"}])):
            reply = self.reply()
            reply["embeds"][0][field] = value
            variants.append(json.dumps(reply).encode())
        for body in variants:
            post, sleep = Mock(return_value=(200, None, body)), Mock()
            self.assertFalse(notice.deliver(self.approved(), FAKE_WEBHOOK, post=post, sleep=sleep))
            post.assert_called_once()
            sleep.assert_not_called()

    def test_bad_webhook_or_exact_secret_text_never_sent(self):
        for url in ("", "http://discord.com/api/webhooks/123/a", "https://example.invalid/api/webhooks/123/a",
                    FAKE_WEBHOOK + "?thread_id=1", FAKE_WEBHOOK + "\n",
                    FAKE_WEBHOOK.replace(WEBHOOK_ID, MESSAGE_ID)):
            post = Mock()
            self.assertFalse(notice.deliver(self.approved(), url, post=post, sleep=Mock()))
            post.assert_not_called()
        payload = copy.deepcopy(self.approved())
        payload["payload"]["embeds"][0]["description"] = "fake-test-token"
        post = Mock()
        self.assertFalse(notice.deliver(payload, FAKE_WEBHOOK, post=post, sleep=Mock()))
        post.assert_not_called()


if __name__ == "__main__":
    unittest.main(verbosity=2)
