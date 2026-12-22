"""Offline tests; injected fake transport only, no real webhook or network."""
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
TIMESTAMP = "2026-12-22T23:59:59+00:00"
WEBHOOK_ID = "1234567890123456789"
MESSAGE_ID = "9876543210123456789"


def inputs():
    event = {"ref": REF, "before": BEFORE, "after": HEAD, "created": False,
             "deleted": False, "forced": False, "size": 2,
             "commits": [{"id": "3" * 40, "message": "INTERNAL commit one",
                          "author": {"name": "Private Author", "email": "internal@example.invalid"}},
                         {"id": HEAD, "message": "INTERNAL commit two"}],
             "head_commit": {"id": HEAD, "message": "INTERNAL commit two"}}
    approval = {"ref": REF, "before": BEFORE, "head": HEAD, "summary": PUBLIC,
                "webhook_id": WEBHOOK_ID, "channel_id": notice.CHANNEL_ID}
    env = {"GITHUB_EVENT_NAME": "push", "GITHUB_RUN_ATTEMPT": "1",
           "GITHUB_REF": REF, "GITHUB_SHA": HEAD, "GITHUB_ACTOR": "private-user",
           "GITHUB_REPOSITORY": "private/repository",
           "DISCORD_GIT_LOG_ENABLED": "true",
           "DISCORD_GIT_LOG_ALLOWED_REFS": json.dumps([REF]),
           "DISCORD_GIT_LOG_APPROVAL": json.dumps(approval)}
    return env, event


class NoticeTests(unittest.TestCase):
    def approved(self):
        env, event = inputs()
        return notice.plan(env, event, TIMESTAMP)

    def test_exact_owner_approval_public_payload_only(self):
        payload = self.approved()["payload"]
        self.assertEqual(payload["allowed_mentions"], {"parse": []})
        embed = payload["embeds"][0]
        self.assertEqual(len(payload["embeds"]), 1)
        self.assertEqual((embed["title"], embed["description"], embed["color"], embed["footer"]["text"]),
                         (notice.TITLE, PUBLIC, 0xC77B42, notice.FOOTER))
        self.assertEqual(embed["fields"], [{"name": "Commits", "value": "2", "inline": True},
                                           {"name": "Date (UTC)", "value": "2026-12-22", "inline": True}])
        encoded = json.dumps(payload)
        for private in (REF, BEFORE, HEAD, "INTERNAL commit", "Private Author",
                        "internal@example.invalid", "private-user", "private/repository", FAKE_WEBHOOK):
            self.assertNotIn(private, encoded)

    def test_missing_and_invalid_approval_never_release(self):
        for value in ("", "{}", "{bad json}", "null", '{"ref":"x","ref":"y"}'):
            env, event = inputs()
            env["DISCORD_GIT_LOG_APPROVAL"] = value
            self.assertIsNone(notice.plan(env, event, TIMESTAMP))
        for key in ("ref", "head", "before"):
            env, event = inputs()
            approval = json.loads(env["DISCORD_GIT_LOG_APPROVAL"])
            approval[key] = "mismatch"
            env["DISCORD_GIT_LOG_APPROVAL"] = json.dumps(approval)
            self.assertIsNone(notice.plan(env, event, TIMESTAMP))

    def test_default_off_and_exact_allowlist(self):
        for key, value in (("DISCORD_GIT_LOG_ENABLED", ""), ("DISCORD_GIT_LOG_ENABLED", "TRUE"),
                           ("DISCORD_GIT_LOG_ALLOWED_REFS", "[]"),
                           ("DISCORD_GIT_LOG_ALLOWED_REFS", '["refs/heads/*"]'),
                           ("DISCORD_GIT_LOG_ALLOWED_REFS", '["refs/heads/another"]'),
                           ("DISCORD_GIT_LOG_ALLOWED_REFS", '"refs/heads/private-branch"')):
            env, event = inputs()
            env[key] = value
            self.assertIsNone(notice.plan(env, event, TIMESTAMP))

    def test_other_branch_rejected_even_with_matching_approval(self):
        env, event = inputs()
        other = "refs/heads/other"
        env["GITHUB_REF"] = event["ref"] = other
        env["DISCORD_GIT_LOG_ALLOWED_REFS"] = json.dumps([other])
        approval = json.loads(env["DISCORD_GIT_LOG_APPROVAL"])
        approval["ref"] = other
        env["DISCORD_GIT_LOG_APPROVAL"] = json.dumps(approval)
        self.assertIsNone(notice.plan(env, event, TIMESTAMP))
        env, event = inputs()
        env["DISCORD_GIT_LOG_ALLOWED_REFS"] = json.dumps([REF, other])
        self.assertIsNone(notice.plan(env, event, TIMESTAMP))

    def test_dispatch_rerun_and_nonmatching_event_context(self):
        for key, value in (("GITHUB_EVENT_NAME", "workflow_dispatch"), ("GITHUB_RUN_ATTEMPT", "2"),
                           ("GITHUB_REF", "refs/heads/other"), ("GITHUB_SHA", BEFORE)):
            env, event = inputs()
            env[key] = value
            self.assertIsNone(notice.plan(env, event, TIMESTAMP))

    def test_created_deleted_forced_and_truncated_pushes(self):
        for key in ("created", "deleted", "forced"):
            env, event = inputs()
            event[key] = True
            self.assertIsNone(notice.plan(env, event, TIMESTAMP))
        for changes in ({"size": 3}, {"commits": []}, {"commits": [{}] * 2048}):
            env, event = inputs()
            event.update(changes)
            self.assertIsNone(notice.plan(env, event, TIMESTAMP))

    def test_mentions_metadata_urls_and_raw_commit_text_rejected(self):
        for text in ("@everyone", "<@1234>", "See https://example.invalid",
                     "Private Author worked.", "INTERNAL commit one", "private-user",
                     "main", "private/repository", "abcdef1234567890", "line\nbreak"):
            env, event = inputs()
            approval = json.loads(env["DISCORD_GIT_LOG_APPROVAL"])
            approval["summary"] = text
            env["DISCORD_GIT_LOG_APPROVAL"] = json.dumps(approval)
            self.assertIsNone(notice.plan(env, event, TIMESTAMP))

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

    def test_gate_digest_binds_text_date_target_and_environment(self):
        env, event = inputs()
        envelope = notice.plan(env, event, TIMESTAMP)
        env.update(DISCORD_GIT_LOG_ENV_READY="true",
                   DISCORD_GIT_LOG_GATE_TIMESTAMP=TIMESTAMP,
                   DISCORD_GIT_LOG_GATE_DIGEST=notice.approval_digest(envelope))
        self.assertEqual(notice.admitted_envelope(env, event), envelope)
        for key, value in (("summary", "A different approved draft."), ("webhook_id", MESSAGE_ID),
                           ("channel_id", MESSAGE_ID)):
            changed = env.copy()
            approval = json.loads(changed["DISCORD_GIT_LOG_APPROVAL"])
            approval[key] = value
            changed["DISCORD_GIT_LOG_APPROVAL"] = json.dumps(approval)
            self.assertIsNone(notice.admitted_envelope(changed, event))
        for key, value in (("DISCORD_GIT_LOG_GATE_TIMESTAMP", "2026-12-23T00:00:00+00:00"),
                           ("DISCORD_GIT_LOG_GATE_DIGEST", "0" * 64),
                           ("DISCORD_GIT_LOG_ENV_READY", "false")):
            changed = env.copy(); changed[key] = value
            self.assertIsNone(notice.admitted_envelope(changed, event))

    def test_malformed_duplicate_and_missing_head_records(self):
        for changes in ({"head_commit": None}, {"head_commit": {"id": HEAD, "message": "wrong"}},
                        {"commits": [{"id": HEAD, "message": "x"}, {"id": HEAD, "message": "x"}]},
                        {"commits": [{"id": "bad", "message": "x"}, {"id": HEAD, "message": "x"}]},
                        {"commits": [{"id": "3"*40, "message": "x"}, {"id": "4"*40, "message": "x"}]}):
            env, event = inputs()
            event.update(changes)
            self.assertIsNone(notice.plan(env, event, TIMESTAMP))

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

    def manual_inputs(self):
        env = {"GITHUB_EVENT_NAME": "workflow_dispatch", "GITHUB_RUN_ATTEMPT": "1",
               "GITHUB_RUN_ID": "314159265", "GITHUB_REF": "refs/heads/main",
               "DISCORD_GIT_LOG_TEST_ENABLED": "true", "DISCORD_GIT_LOG_ENV_READY": "true"}
        approval = {"run_id": env["GITHUB_RUN_ID"], "ref": env["GITHUB_REF"],
                    "webhook_id": WEBHOOK_ID, "channel_id": notice.CHANNEL_ID,
                    "payload_sha256": hashlib.sha256(notice.canonical(notice.synthetic())).hexdigest()}
        env["DISCORD_GIT_LOG_TEST_APPROVAL"] = json.dumps(approval)
        return env, {"inputs": {"mode": "live-test"}}

    def test_manual_live_test_fixed_exact_owner_demo(self):
        env, event = self.manual_inputs()
        envelope = notice.approved_test_envelope(env, event)
        self.assertEqual(envelope, {"webhook_id": WEBHOOK_ID, "channel_id": notice.CHANNEL_ID,
                                    "payload": notice.synthetic()})
        self.assertEqual(envelope["payload"]["allowed_mentions"], {"parse": []})
        self.assertEqual(envelope["payload"]["embeds"][0]["fields"][0]["value"], "0")
        self.assertEqual(envelope["payload"]["embeds"][0]["fields"][1]["value"], "2026-12-22")
        self.assertEqual(envelope["payload"]["embeds"][0]["description"],
                         "Dry-run example only. Internal validation is in progress; this is not a release announcement.")

    def test_manual_test_mode_and_one_time_run_gate(self):
        for key, value in (("GITHUB_EVENT_NAME", "push"), ("GITHUB_RUN_ATTEMPT", "2"),
                           ("GITHUB_RUN_ID", "314159266"), ("GITHUB_REF", "refs/heads/other"),
                           ("DISCORD_GIT_LOG_TEST_ENABLED", ""), ("DISCORD_GIT_LOG_ENV_READY", "false"),
                           ("DISCORD_GIT_LOG_TEST_APPROVAL", "{}")):
            env, event = self.manual_inputs()
            env[key] = value
            self.assertIsNone(notice.approved_test_envelope(env, event))
        for mode in ("dry-run", "", "send-anything"):
            env, event = self.manual_inputs()
            event["inputs"]["mode"] = mode
            self.assertIsNone(notice.approved_test_envelope(env, event))
        env, event = self.manual_inputs()
        event["inputs"]["message"] = "unapproved payload"
        self.assertIsNone(notice.approved_test_envelope(env, event))

    def test_manual_test_other_branch_rejected_even_with_matching_approval(self):
        env, event = self.manual_inputs()
        env["GITHUB_REF"] = "refs/heads/other"
        approval = json.loads(env["DISCORD_GIT_LOG_TEST_APPROVAL"])
        approval["ref"] = env["GITHUB_REF"]
        env["DISCORD_GIT_LOG_TEST_APPROVAL"] = json.dumps(approval)
        self.assertIsNone(notice.approved_test_envelope(env, event))

    def test_manual_test_denies_automatic_gate_enabled(self):
        for value in ("true", "TRUE", "True"):
            env, event = self.manual_inputs()
            env["DISCORD_GIT_LOG_ENABLED"] = value
            self.assertIsNone(notice.approved_test_envelope(env, event))
        env, event = self.manual_inputs()
        env["DISCORD_GIT_LOG_ENABLED"] = "false"
        self.assertIsNotNone(notice.approved_test_envelope(env, event))

    def test_manual_test_approval_target_payload_and_no_arbitrary_text(self):
        for key, value in (("payload_sha256", "0" * 64), ("channel_id", MESSAGE_ID),
                           ("webhook_id", "not-an-id"), ("summary", "unapproved message")):
            env, event = self.manual_inputs()
            approval = json.loads(env["DISCORD_GIT_LOG_TEST_APPROVAL"])
            approval[key] = value
            env["DISCORD_GIT_LOG_TEST_APPROVAL"] = json.dumps(approval)
            self.assertIsNone(notice.approved_test_envelope(env, event))

    def test_manual_confirmed_response_mock_only(self):
        env, event = self.manual_inputs()
        envelope = notice.approved_test_envelope(env, event)
        reply = {"id": MESSAGE_ID, "channel_id": notice.CHANNEL_ID, "content": "",
                 "embeds": envelope["payload"]["embeds"]}
        post = Mock(return_value=(200, None, json.dumps(reply).encode()))
        self.assertTrue(notice.deliver(envelope, FAKE_WEBHOOK, post=post, sleep=Mock()))
        post.assert_called_once()
        self.assertEqual(json.loads(post.call_args.args[1]), notice.synthetic())
        reply["channel_id"] = MESSAGE_ID
        post = Mock(return_value=(200, None, json.dumps(reply).encode()))
        self.assertFalse(notice.deliver(envelope, FAKE_WEBHOOK, post=post, sleep=Mock()))
        post.assert_called_once()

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
