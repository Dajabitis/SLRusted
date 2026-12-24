"""Plain data structures shared by the loader, validator and report builder."""

from dataclasses import dataclass


@dataclass(frozen=True)
class RecordProblem:
    """A problem found while reading or validating input.

    ``line`` is 1-based in the source NDJSON file; ``None`` when the problem is
    not tied to a line (for example a whole-file read failure). A problem never
    removes a record from the report: records remain visible and the problem is
    listed so it is not hidden.
    """

    line: int | None
    code: str
    message: str

    def as_dict(self):
        return {"line": self.line, "code": self.code, "message": self.message}


@dataclass(frozen=True)
class Document:
    """One JSON value decoded from one NDJSON line.

    ``line`` is 1-based within its source file. ``source`` is the file name when
    the document came from :func:`loader.load_inputs` (empty for a direct
    :func:`loader.parse_ndjson` call). ``order`` is the global position of the
    document in load order and is used to keep reports deterministic across
    multiple input files.
    """

    line: int
    value: object
    source: str = ""
    order: int = 0


@dataclass(frozen=True)
class RecordSet:
    """Validated event records plus every read/validation problem."""

    records: tuple
    problems: tuple
    # Records whose ``record`` type is not known to this version. They are kept
    # so a caller can notice them and strict mode can reject them, but they do
    # not contribute to any view.
    unknown_records: tuple
    # Types of supported records that were seen, for data-availability checks.
    seen_types: frozenset
