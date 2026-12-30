"""NDJSON reader for the inspector input boundary.

Input is NDJSON: one JSON object per line, UTF-8 (a leading byte-order mark is
tolerated). Blank lines and lines starting with ``#`` are ignored. Nothing is executed or imported; the reader only decodes
JSON text into plain Python values. Non-finite numbers (``NaN``, ``Infinity``)
are rejected because they are not valid JSON and would make reports
machine-dependent.
"""

import json
from pathlib import Path

from .errors import InputError
from .model import Document, RecordProblem


def _reject_constant(token):
    raise ValueError("non-finite number %r is not valid JSON" % token)


def parse_ndjson(text, source="", order_base=0):
    """Parse NDJSON text into ``(documents, problems)``.

    ``documents`` is a list of :class:`Document` for every non-empty,
    non-comment line whose JSON decoded successfully (the value may still be a
    non-object; validation reports that). ``problems`` lists decode failures.
    ``source`` names the file in diagnostics; ``order_base`` offsets document
    order so multiple files keep their load order.
    """
    if text.startswith("\ufeff"):
        # Tolerate a UTF-8 byte-order mark written by common Windows editors;
        # it is not part of the first record.
        text = text[1:]
    documents = []
    problems = []
    for line_number, raw in enumerate(text.splitlines(), start=1):
        stripped = raw.strip()
        if not stripped or stripped.startswith("#"):
            continue
        try:
            value = json.loads(stripped, parse_constant=_reject_constant)
        except (json.JSONDecodeError, ValueError) as exc:
            problems.append(
                RecordProblem(
                    line=line_number,
                    code="invalid-json",
                    message="%sinvalid JSON: %s"
                    % ((source + ": ") if source else "", exc),
                )
            )
            continue
        documents.append(
            Document(
                line=line_number,
                value=value,
                source=source,
                order=order_base + len(documents),
            )
        )
    return documents, problems


def load_text_file(path):
    """Read one input file as UTF-8 text, raising :class:`InputError` on failure."""
    path = Path(path)
    try:
        return path.read_text(encoding="utf-8")
    except (OSError, UnicodeDecodeError) as exc:
        raise InputError("cannot read input %s: %s" % (path, exc)) from exc


def load_inputs(input_paths=(), fixture_dirs=()):
    """Load and parse every selected input.

    ``input_paths`` are files; ``fixture_dirs`` contribute every ``*.ndjson``
    file directly inside them, sorted by file name for deterministic ordering.
    Returns ``(documents, problems, loaded_paths)`` where ``loaded_paths`` are
    resolved paths in load order. Raises :class:`InputError` when a file or
    directory cannot be read; unreadable *content* is reported as problems.
    """
    paths = [Path(item) for item in input_paths]
    for directory in fixture_dirs:
        directory_path = Path(directory)
        if not directory_path.is_dir():
            raise InputError("fixture directory does not exist: %s" % directory_path)
        try:
            entries = sorted(
                (entry for entry in directory_path.iterdir() if entry.is_file() and entry.suffix == ".ndjson"),
                key=lambda entry: entry.name,
            )
        except OSError as exc:
            raise InputError("cannot list fixture directory %s: %s" % (directory_path, exc)) from exc
        paths.extend(entries)

    documents = []
    problems = []
    loaded_paths = []
    for path in paths:
        text = load_text_file(path)
        file_documents, file_problems = parse_ndjson(
            text, source=path.name, order_base=len(documents)
        )
        # Messages carry the file name only: absolute paths would make reports
        # machine-dependent, and the line number is meaningful within the file.
        problems.extend(file_problems)
        documents.extend(file_documents)
        loaded_paths.append(path)
    return documents, problems, loaded_paths
