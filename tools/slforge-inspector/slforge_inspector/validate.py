"""Validation of NDJSON documents against the inspector's synthetic schema.

The inspector is deliberately tolerant: a bad record or a malformed line is
reported as a problem instead of disappearing. The report's other views still
include the records that validated. ``strict=True`` turns any problem into a
:class:`SchemaError`, which the CLI maps to a non-zero exit code.

Only the envelope is validated here; individual record fields are validated by
the aggregate step according to the record type. See
``docs/dx/inspector/SCHEMA.md`` for the record catalogue.
"""

from .errors import SchemaError
from .model import RecordProblem, RecordSet

SUPPORTED_SCHEMA_VERSION = 1

KNOWN_RECORD_TYPES = frozenset(
    {
        "plugin",
        "plugin.registered",
        "plugin.unloaded",
        "plugin.reloaded",
        "plugin.operationFailed",
        "generation",
        "subscription",
        "call.scheduled",
        "call.executed",
        "call.succeeded",
        "call.failed",
        "callback.completed",
        "callback.exception",
        "commandQueue",
        "timer.registered",
        "timer.cancelled",
        "staleHandle",
    }
)

# The minimum set of required string fields for each record type. Other fields
# are optional and documented in SCHEMA.md; the aggregate step treats missing
# optional fields as unavailable. These requirements keep a record from being
# silently placed under the wrong plugin.
REQUIRED_FIELDS = {
    "plugin": ("pluginId",),
    "plugin.registered": ("pluginId",),
    "plugin.unloaded": ("pluginId",),
    "plugin.reloaded": ("pluginId",),
    "plugin.operationFailed": ("pluginId", "operation", "reason"),
    "generation": ("generationId", "pluginId", "state"),
    "subscription": ("subscriptionId", "action", "pluginId"),
    "call.scheduled": ("pluginId", "callback"),
    "call.executed": ("pluginId", "callback", "outcome"),
    "call.succeeded": ("pluginId", "callback"),
    "call.failed": ("pluginId", "callback"),
    "callback.completed": ("pluginId", "callback"),
    "callback.exception": ("pluginId", "callback", "exceptionType"),
    "commandQueue": ("pluginId",),
    "timer.registered": ("pluginId", "timerId"),
    "timer.cancelled": ("pluginId", "timerId"),
    "staleHandle": ("pluginId", "handleId"),
}

# Enumerations used by the views. Unknown values are reported by the aggregate
# step rather than rejected here, so future runtime values do not break reports.
GENERATION_STATES = frozenset({"loaded", "unloaded", "reloaded"})
PLUGIN_STATES = frozenset({"loaded", "unloaded", "reloaded"})
SUBSCRIPTION_ACTIONS = frozenset({"register", "unregister"})
CALL_OUTCOMES = frozenset(
    {"executed", "skippedStale", "skippedInvalidToken", "rejected"}
)
TIMER_STATES = frozenset({"registered", "cancelled"})
QUEUE_ACTIONS = frozenset({"enqueued", "completed", "failed", "cancelled", "skipped"})
# Optional integer fields that must be integers when present. Non-negative
# fields are checked separately below.
INT_FIELDS = frozenset(
    {"tsMicros", "tick", "dueAtTick", "intervalTicks", "queueDepth", "durationTicks"}
)
NON_NEGATIVE_INT_FIELDS = frozenset({"intervalTicks", "queueDepth", "durationTicks"})
# Callback duration is the only float field; it must be a finite, non-negative
# number (milliseconds). Non-finite JSON constants are already rejected by the
# loader.
DURATION_FIELD = "durationMs"


def _is_int(value):
    return isinstance(value, int) and not isinstance(value, bool)


def _check_enums(record, value):
    """Return a message when a known record carries an invalid enum value."""
    if record == "generation" and value["state"] not in GENERATION_STATES:
        return 'generation state %r is not one of %s' % (
            value["state"],
            ", ".join(sorted(GENERATION_STATES)),
        )
    if record == "subscription" and value["action"] not in SUBSCRIPTION_ACTIONS:
        return 'subscription action %r is not one of %s' % (
            value["action"],
            ", ".join(sorted(SUBSCRIPTION_ACTIONS)),
        )
    if record == "call.executed" and value["outcome"] not in CALL_OUTCOMES:
        return 'call outcome %r is not one of %s' % (
            value["outcome"],
            ", ".join(sorted(CALL_OUTCOMES)),
        )
    if record == "commandQueue":
        action = value.get("action")
        if action is not None and action not in QUEUE_ACTIONS:
            return 'commandQueue action %r is not one of %s' % (
                action,
                ", ".join(sorted(QUEUE_ACTIONS)),
            )
    if record in ("plugin", "plugin.registered", "plugin.unloaded", "plugin.reloaded"):
        state = value.get("state")
        if state is not None and state not in PLUGIN_STATES:
            return 'plugin state %r is not one of %s' % (
                state,
                ", ".join(sorted(PLUGIN_STATES)),
            )
    return None


def _check_numeric_fields(value):
    """Return a message for the first invalid optional numeric field."""
    for field in INT_FIELDS:
        if field in value:
            candidate = value[field]
            if not _is_int(candidate):
                return '"%s" must be an integer when present' % field
            if field in NON_NEGATIVE_INT_FIELDS and candidate < 0:
                return '"%s" must be non-negative' % field
    if DURATION_FIELD in value:
        candidate = value[DURATION_FIELD]
        if (
            not isinstance(candidate, (int, float))
            or isinstance(candidate, bool)
            or candidate != candidate
            or candidate in (float("inf"), float("-inf"))
        ):
            return '"%s" must be a finite number when present' % DURATION_FIELD
        if candidate < 0:
            return '"%s" must be non-negative' % DURATION_FIELD
    return None


def collect_records(documents, read_problems=(), strict=False):
    """Validate decoded documents and return a :class:`RecordSet`.

    Reads are processed in the order supplied. Problems are appended in input
    order. If ``strict`` is true and any problem exists, raises
    :class:`SchemaError` carrying the problem list.
    """
    problems = list(read_problems)
    records = []
    unknown = []
    seen_types = set()
    # seq is scoped to one input file: each file is its own event stream.
    seen_sequences = {}

    for document in documents:
        line = document.line
        value = document.value
        source = document.source
        prefix = (source + ": ") if source else ""

        def problem(code, message):
            problems.append(RecordProblem(line, code, prefix + message))

        if not isinstance(value, dict):
            problem("invalid-record", "each NDJSON line must be a JSON object")
            continue

        record = value.get("record")
        if not isinstance(record, str):
            problem("missing-record", 'object has no string "record" field')
            continue

        version = value.get("schemaVersion")
        if version is None:
            problem("missing-schema-version", 'object has no "schemaVersion" field')
        elif not _is_int(version) or version != SUPPORTED_SCHEMA_VERSION:
            problem(
                "unsupported-schema-version",
                "schemaVersion must be %d, got %r" % (SUPPORTED_SCHEMA_VERSION, version),
            )
            # An unsupported version may mean different record semantics; do
            # not feed it into the views, but keep the problem visible.
            continue

        if "tsMicros" in value and not _is_int(value["tsMicros"]):
            problem("invalid-field", '"tsMicros" must be an integer when present')

        seq = value.get("seq")
        if seq is not None:
            if not _is_int(seq) or seq < 0:
                problem("invalid-field", '"seq" must be a non-negative integer')
                seq = None
            else:
                key = (source, seq)
                if key in seen_sequences:
                    problem(
                        "duplicate-seq",
                        "seq %d was already used at line %d in this input"
                        % (seq, seen_sequences[key]),
                    )
                else:
                    seen_sequences[key] = line

        if record not in KNOWN_RECORD_TYPES:
            unknown.append(value)
            problem("unknown-record", "unknown record type %r" % record)
            continue

        missing = [
            field
            for field in REQUIRED_FIELDS.get(record, ())
            if not isinstance(value.get(field), str)
        ]
        if missing:
            problem(
                "invalid-field",
                'record %r is missing required string field(s): %s'
                % (record, ", ".join(missing)),
            )
            continue

        field_problem = _check_enums(record, value)
        if field_problem is not None:
            problem("invalid-field", field_problem)
            continue

        numeric_problem = _check_numeric_fields(value)
        if numeric_problem is not None:
            problem("invalid-field", numeric_problem)
            continue

        seen_types.add(record)
        accepted = dict(value)
        accepted["_order"] = document.order
        records.append(accepted)

    if strict and problems:
        raise SchemaError(
            "%d input problem(s) in strict mode" % len(problems), problems
        )

    return RecordSet(
        records=tuple(records),
        problems=tuple(problems),
        unknown_records=tuple(unknown),
        seen_types=frozenset(seen_types),
    )
