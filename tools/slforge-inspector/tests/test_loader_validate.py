"""Tests for the NDJSON loader and envelope/field validation."""

import sys
import tempfile
import unittest
from unittest import mock
from pathlib import Path

TOOL_DIR = Path(__file__).resolve().parent.parent
if str(TOOL_DIR) not in sys.path:
    sys.path.insert(0, str(TOOL_DIR))

from slforge_inspector.errors import InputError, SchemaError  # noqa: E402
from slforge_inspector.loader import load_inputs, parse_ndjson  # noqa: E402
from slforge_inspector.validate import collect_records  # noqa: E402

FIXTURES = TOOL_DIR / "fixtures"


def _codes(problems):
    return [problem.code for problem in problems]


class ParseNdjsonTests(unittest.TestCase):
    def test_blank_lines_and_comments_are_ignored(self):
        text = "\n# a comment\n   \n{\"a\": 1}\n# another\n{\"b\": 2}\n"
        documents, problems = parse_ndjson(text)
        self.assertEqual(problems, [])
        self.assertEqual([document.value for document in documents], [{"a": 1}, {"b": 2}])
        self.assertEqual([document.line for document in documents], [4, 6])

    def test_invalid_json_is_reported_with_line(self):
        documents, problems = parse_ndjson("{not json}\n{\"ok\": true}\n")
        self.assertEqual(len(documents), 1)
        self.assertEqual(_codes(problems), ["invalid-json"])
        self.assertEqual(problems[0].line, 1)

    def test_non_finite_numbers_are_rejected(self):
        for token in ("NaN", "Infinity", "-Infinity"):
            with self.subTest(token=token):
                documents, problems = parse_ndjson(
                    '{"schemaVersion":1,"record":"callback.completed","durationMs":%s}\n' % token
                )
                self.assertEqual(documents, [])
                self.assertEqual(_codes(problems), ["invalid-json"])

    def test_leading_utf8_bom_is_tolerated(self):
        text = '\ufeff{"schemaVersion":1,"record":"plugin.registered","pluginId":"p"}\n'
        documents, problems = parse_ndjson(text)
        self.assertEqual(problems, [])
        record_set = collect_records(documents, problems)
        self.assertEqual(record_set.problems, ())
        self.assertEqual(len(record_set.records), 1)

    def test_non_object_line_is_kept_for_validation(self):
        documents, problems = parse_ndjson("[1, 2, 3]\n")
        self.assertEqual(problems, [])
        self.assertEqual(len(documents), 1)
        record_set = collect_records(documents)
        self.assertEqual(_codes(record_set.problems), ["invalid-record"])
        self.assertEqual(record_set.records, ())


class LoadInputsTests(unittest.TestCase):
    def test_fixture_dir_is_sorted_and_complete(self):
        documents, problems, paths = load_inputs((), (FIXTURES,))
        self.assertEqual(problems, [])
        self.assertEqual(
            [path.name for path in paths],
            ["synthetic-reload.ndjson", "synthetic-session.ndjson", "synthetic-sparse.ndjson"],
        )
        self.assertEqual(len(documents), 11 + 52 + 1)

    def test_document_order_is_global(self):
        documents, _, _ = load_inputs((), (FIXTURES,))
        self.assertEqual([document.order for document in documents], list(range(len(documents))))
        self.assertEqual(documents[0].source, "synthetic-reload.ndjson")

    def test_missing_fixture_dir_raises_input_error(self):
        with self.assertRaises(InputError):
            load_inputs((), (FIXTURES / "does-not-exist",))

    def test_missing_input_file_raises_input_error(self):
        with self.assertRaises(InputError):
            load_inputs((FIXTURES / "does-not-exist.ndjson",), ())

    def test_diagnostic_file_decode_failure_is_reported_as_input_error(self):
        failure = UnicodeDecodeError("utf-8", b"x", 0, 1, "synthetic decode failure")
        with mock.patch.object(Path, "read_text", side_effect=failure):
            with self.assertRaisesRegex(InputError, "cannot read input") as cm:
                load_inputs((FIXTURES / "synthetic-session.ndjson",), ())
        self.assertIs(cm.exception.__cause__, failure)

    def test_input_files_keep_given_order(self):
        documents, _, paths = load_inputs(
            (FIXTURES / "synthetic-sparse.ndjson", FIXTURES / "synthetic-reload.ndjson"), ()
        )
        self.assertEqual([path.name for path in paths], ["synthetic-sparse.ndjson", "synthetic-reload.ndjson"])
        self.assertEqual(documents[0].value["pluginId"], "solo.plugin")


class ValidationTests(unittest.TestCase):
    def test_fixtures_validate_without_problems(self):
        documents, read_problems, _ = load_inputs((), (FIXTURES,))
        record_set = collect_records(documents, read_problems)
        self.assertEqual(record_set.problems, ())
        self.assertEqual(len(record_set.records), 64)
        self.assertEqual(record_set.unknown_records, ())

    def test_duplicate_seq_within_one_file_is_reported_but_records_kept(self):
        text = (
            '{"schemaVersion":1,"seq":1,"record":"plugin.registered","pluginId":"p"}\n'
            '{"schemaVersion":1,"seq":1,"record":"plugin.unloaded","pluginId":"p"}\n'
        )
        documents, problems = parse_ndjson(text)
        record_set = collect_records(documents, problems)
        self.assertEqual(_codes(record_set.problems), ["duplicate-seq"])
        self.assertEqual(len(record_set.records), 2)

    def test_same_seq_in_different_files_is_allowed(self):
        body = '{"schemaVersion":1,"seq":1,"record":"plugin.registered","pluginId":"%s"}\n'
        with tempfile.TemporaryDirectory() as directory:
            directory_path = Path(directory)
            (directory_path / "a.ndjson").write_text(body % "a", encoding="utf-8")
            (directory_path / "b.ndjson").write_text(body % "b", encoding="utf-8")
            documents, problems, _ = load_inputs((), (directory_path,))
        record_set = collect_records(documents, problems)
        self.assertEqual(record_set.problems, ())
        self.assertEqual(len(record_set.records), 2)

    def test_negative_seq_is_invalid(self):
        documents, problems = parse_ndjson(
            '{"schemaVersion":1,"seq":-1,"record":"plugin.registered","pluginId":"p"}\n'
        )
        record_set = collect_records(documents, problems)
        self.assertEqual(_codes(record_set.problems), ["invalid-field"])
        # A bad envelope field is reported, but the record's data is still
        # usable and stays in the report (tolerant validation).
        self.assertEqual(len(record_set.records), 1)

    def test_missing_or_wrong_schema_version_is_reported(self):
        text = (
            '{"record":"plugin.registered","pluginId":"p"}\n'
            '{"schemaVersion":2,"record":"plugin.registered","pluginId":"p"}\n'
            '{"schemaVersion":true,"record":"plugin.registered","pluginId":"p"}\n'
        )
        documents, problems = parse_ndjson(text)
        record_set = collect_records(documents, problems)
        self.assertEqual(
            _codes(record_set.problems),
            ["missing-schema-version", "unsupported-schema-version", "unsupported-schema-version"],
        )
        # Missing-version records are reported but keep their usable data; a
        # record that declares another supported-version contract is skipped.
        self.assertEqual([record["pluginId"] for record in record_set.records], ["p"])

    def test_unknown_record_is_kept_as_unknown(self):
        documents, problems = parse_ndjson(
            '{"schemaVersion":1,"record":"future.metric","pluginId":"p","value":1}\n'
        )
        record_set = collect_records(documents, problems)
        self.assertEqual(_codes(record_set.problems), ["unknown-record"])
        self.assertEqual(len(record_set.unknown_records), 1)
        self.assertEqual(record_set.records, ())

    def test_missing_required_fields(self):
        documents, problems = parse_ndjson(
            '{"schemaVersion":1,"record":"generation","generationId":"g1"}\n'
            '{"schemaVersion":1,"record":"callback.exception","pluginId":"p"}\n'
        )
        record_set = collect_records(documents, problems)
        self.assertEqual(_codes(record_set.problems), ["invalid-field", "invalid-field"])
        self.assertIn("pluginId", record_set.problems[0].message)
        self.assertIn("callback", record_set.problems[1].message)

    def test_invalid_enum_values_are_reported(self):
        text = (
            '{"schemaVersion":1,"record":"generation","generationId":"g","pluginId":"p","state":"exploded"}\n'
            '{"schemaVersion":1,"record":"subscription","subscriptionId":"s","pluginId":"p","action":"delete"}\n'
            '{"schemaVersion":1,"record":"call.executed","pluginId":"p","callback":"c","outcome":"maybe"}\n'
            '{"schemaVersion":1,"record":"plugin","pluginId":"p","state":"zombie"}\n'
            '{"schemaVersion":1,"record":"commandQueue","pluginId":"p","action":"exploded"}\n'
        )
        documents, problems = parse_ndjson(text)
        record_set = collect_records(documents, problems)
        self.assertEqual(_codes(record_set.problems), ["invalid-field"] * 5)
        self.assertEqual(record_set.records, ())

    def test_invalid_numeric_fields_are_reported(self):
        text = (
            '{"schemaVersion":1,"record":"callback.completed","pluginId":"p","callback":"c","durationMs":-1}\n'
            '{"schemaVersion":1,"record":"callback.completed","pluginId":"p","callback":"c","durationMs":"1"}\n'
            '{"schemaVersion":1,"record":"commandQueue","pluginId":"p","queueDepth":1.5}\n'
            '{"schemaVersion":1,"record":"timer.registered","pluginId":"p","timerId":"t","intervalTicks":-2}\n'
            '{"schemaVersion":1,"record":"plugin.registered","pluginId":"p","tick":"now"}\n'
        )
        documents, problems = parse_ndjson(text)
        record_set = collect_records(documents, problems)
        self.assertEqual(_codes(record_set.problems), ["invalid-field"] * 5)
        self.assertEqual(record_set.records, ())

    def test_optional_fields_are_allowed_to_be_absent(self):
        documents, problems = parse_ndjson(
            '{"schemaVersion":1,"record":"callback.completed","pluginId":"p","callback":"c"}\n'
        )
        record_set = collect_records(documents, problems)
        self.assertEqual(record_set.problems, ())
        self.assertEqual(len(record_set.records), 1)

    def test_strict_mode_raises_with_all_problems(self):
        text = (
            '{"schemaVersion":1,"record":"plugin.registered","pluginId":"p"}\n'
            '{"schemaVersion":1,"record":"future.metric"}\n'
        )
        documents, problems = parse_ndjson(text)
        with self.assertRaises(SchemaError) as context:
            collect_records(documents, problems, strict=True)
        error = context.exception
        self.assertEqual(_codes(error.problems), ["unknown-record"])
        self.assertIn("strict", str(error))


if __name__ == "__main__":
    unittest.main()
