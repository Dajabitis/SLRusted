"""Command-line entry point for the offline SLForge Inspector.

Exit codes:
  0  report generated (input problems are listed but do not fail unless --strict)
  2  usage error, unreadable input, or output write failure
  3  input problems in --strict mode

The tool reads files and writes reports only. It never loads plugins, never
imports runtime assemblies and never contacts a game/server.
"""

import argparse
import sys

from . import __version__
from .aggregate import build_report
from .errors import InputError, SchemaError
from .json_report import render_json
from .loader import load_inputs
from .markdown import render_markdown
from .validate import collect_records

EXIT_OK = 0
EXIT_INPUT = 2
EXIT_STRICT = 3


def _build_parser():
    parser = argparse.ArgumentParser(
        prog="slforge-inspector",
        description=(
            "Offline SLForge data inspector. Reads synthetic NDJSON fixtures and "
            "emits deterministic JSON and Markdown reports. Does not connect to a "
            "runtime or execute plugin code."
        ),
    )
    parser.add_argument(
        "--input",
        action="append",
        default=[],
        metavar="FILE",
        help="NDJSON input file (repeatable).",
    )
    parser.add_argument(
        "--fixture-dir",
        action="append",
        default=[],
        metavar="DIR",
        help="Load every *.ndjson file directly in DIR, sorted by name (repeatable).",
    )
    parser.add_argument(
        "--json",
        dest="json_out",
        metavar="FILE",
        help='Write the JSON report to FILE; use "-" for stdout.',
    )
    parser.add_argument(
        "--markdown",
        dest="markdown_out",
        metavar="FILE",
        help='Write the Markdown report to FILE; use "-" for stdout.',
    )
    parser.add_argument(
        "--title",
        default="SLForge Inspector Report",
        help="Report title (default: %(default)s).",
    )
    parser.add_argument(
        "--strict",
        action="store_true",
        help="Fail with exit code 3 when any input problem is found.",
    )
    parser.add_argument("--version", action="version", version="slforge-inspector " + __version__)
    return parser


def _write_output(destination, text):
    if destination == "-":
        sys.stdout.write(text)
        return
    try:
        with open(destination, "w", encoding="utf-8", newline="\n") as handle:
            handle.write(text)
    except OSError as exc:
        raise InputError("cannot write %s: %s" % (destination, exc)) from exc


def main(argv=None):
    parser = _build_parser()
    args = parser.parse_args(argv)

    if not args.input and not args.fixture_dir:
        parser.error("at least one --input FILE or --fixture-dir DIR is required")

    try:
        documents, read_problems, loaded_paths = load_inputs(args.input, args.fixture_dir)
    except InputError as exc:
        print("slforge-inspector: %s" % exc, file=sys.stderr)
        return EXIT_INPUT

    try:
        record_set = collect_records(documents, read_problems, strict=args.strict)
    except SchemaError as exc:
        print("slforge-inspector: strict mode: %s" % exc, file=sys.stderr)
        for problem in exc.problems:
            print(
                "  line %s [%s]: %s"
                % (
                    problem.line if problem.line is not None else "?",
                    problem.code,
                    problem.message,
                ),
                file=sys.stderr,
            )
        return EXIT_STRICT

    report = build_report(record_set, title=args.title)
    json_text = render_json(report)
    markdown_text = render_markdown(report)

    try:
        if args.json_out:
            _write_output(args.json_out, json_text)
        if args.markdown_out:
            _write_output(args.markdown_out, markdown_text)
        if not args.json_out and not args.markdown_out:
            sys.stdout.write(json_text)
    except InputError as exc:
        print("slforge-inspector: %s" % exc, file=sys.stderr)
        return EXIT_INPUT

    if record_set.problems and not args.strict:
        print(
            "slforge-inspector: %d input problem(s) listed in the report"
            % len(record_set.problems),
            file=sys.stderr,
        )
    return EXIT_OK
