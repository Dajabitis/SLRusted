"""Build the deterministic inspector report from validated records.

The report has one independent view per requested area. Each view carries an
``available`` flag and a ``records`` count so that "no data was supplied" is
distinguishable from "the measured value is zero". When a view is unavailable its
inner lists are empty and its numeric data fields are ``None`` (rendered as
``unavailable`` in Markdown), never zero.

Ordering rules (so two runs over the same input are byte-identical):

* records are processed in input order: input files in the order given, lines
  in file order. ``seq`` is validated per input file and reported, but the
  declared sequence only orders records within the file they were written in;
* list views sort by stable identifiers (plugin id, callback name, ...); the
  call and failure views sort by count descending, then identifiers;
* dictionaries with dynamic keys are built in sorted key order.

No wall clock, random value, locale or file path enters the report.
"""

from . import __version__
from .percentiles import PERCENTILE_METHOD, duration_summary
from .validate import PLUGIN_STATES

REPORT_VERSION = 1
BOUNDARY_NOTE = (
    "Offline inspection of supplied synthetic/NDJSON data only. The inspector "
    "never connects to the SLForge runtime, never imports runtime assemblies and "
    "never executes plugins. Values describe the input records, not a live game "
    "or server."
)
CALL_RECORD_TYPES = (
    "call.scheduled",
    "call.executed",
    "call.succeeded",
    "call.failed",
    "callback.completed",
    "callback.exception",
)
CALL_COUNTERS = (
    ("scheduled", "call.scheduled"),
    ("executed", "call.executed"),
    ("succeeded", "call.succeeded"),
    ("failed", "call.failed"),
    ("completed", "callback.completed"),
    ("exceptions", "callback.exception"),
)
QUEUE_ACTIONS = ("enqueued", "completed", "failed", "cancelled", "skipped")


def _opt_int(record, key):
    value = record.get(key)
    if isinstance(value, int) and not isinstance(value, bool):
        return value
    return None


def _opt_str(record, key):
    value = record.get(key)
    return value if isinstance(value, str) else None


def _ordered(records):
    """Return records in input order (see module docstring).

    ``_order`` is an internal position attached during validation and never
    appears in a report. Records that did not pass through validation fall back
    to ``(seq, tsMicros)`` then stable input order.
    """
    def key(record):
        position = record.get("_order")
        if isinstance(position, int) and not isinstance(position, bool):
            return (0, position, 0, 0)
        return (
            1,
            _opt_int(record, "seq") if _opt_int(record, "seq") is not None else -1,
            _opt_int(record, "tsMicros") if _opt_int(record, "tsMicros") is not None else -1,
            0,
        )

    return sorted(records, key=key)


def _group(records, key_fn):
    grouped = {}
    for record in records:
        grouped.setdefault(key_fn(record), []).append(record)
    return grouped


def _by_type(records):
    grouped = {}
    for record in records:
        grouped.setdefault(record["record"], []).append(record)
    return grouped


def _empty_duration():
    return {"method": PERCENTILE_METHOD, "count": 0, "p50": None, "p95": None, "p99": None}


def _duration_block(records):
    """Percentiles over callback.completed.durationMs, flagging missing samples."""
    durations = []
    for record in records:
        if "durationMs" in record:
            durations.append(record["durationMs"])
    block = duration_summary(durations)
    block["missing"] = sum(1 for record in records if "durationMs" not in record)
    return block


def _view(available, records, **fields):
    view = {"available": available, "records": records}
    view.update(fields)
    return view


def build_report(record_set, *, title="SLForge Inspector Report"):
    """Return the report as a JSON-ready dict."""
    records = _ordered(record_set.records)
    types = _by_type(records)
    problems = [problem.as_dict() for problem in record_set.problems]
    callbacks = _build_calls(types)
    subscriptions = _build_subscriptions(types)
    generations = _build_generations(types)
    plugins = _build_plugins(types, subscriptions)
    command_queues = _build_command_queues(types)
    timers = _build_timers(types)
    stale_handles = _build_stale_handles(types)
    exceptions = _build_exceptions(types)
    failures = _build_failures(types)
    unload_reload = _build_unload_reload(types, generations)

    record_counts = {name: len(types[name]) for name in sorted(types)}
    report = {
        "reportVersion": REPORT_VERSION,
        "tool": {"name": "slforge-inspector", "version": __version__},
        "title": title,
        "boundary": BOUNDARY_NOTE,
        "summary": {
            "records": len(records),
            "recordTypes": record_counts,
            "problems": len(problems),
            "unknownRecords": len(record_set.unknown_records),
            "plugins": len(plugins["items"]),
            "generations": len(generations["items"]),
        },
        "plugins": plugins,
        "generations": generations,
        "unloadReload": unload_reload,
        "subscriptions": subscriptions,
        "calls": callbacks,
        "exceptions": exceptions,
        "commandQueues": command_queues,
        "timers": timers,
        "staleHandles": stale_handles,
        "failures": failures,
        "problems": problems,
    }
    return report


# ---------------------------------------------------------------------------
# plugins / generations / unload-reload
# ---------------------------------------------------------------------------

PLUGIN_EVENT_STATES = {
    "plugin.registered": "loaded",
    "plugin.unloaded": "unloaded",
    "plugin.reloaded": "reloaded",
}


def _plugin_state_events(types):
    """Plugin records and state events, merged back into global input order.

    Grouping by type loses the interleaving between ``plugin.registered``,
    ``plugin.unloaded`` and ``plugin.reloaded``; state transitions must follow
    input order, so merge on the internal position attached during validation.
    """
    events = list(types.get("plugin", []))
    for record_type in PLUGIN_EVENT_STATES:
        events.extend(types.get(record_type, []))
    return sorted(events, key=lambda record: record.get("_order", 0))


def _plugin_state(record):
    record_type = record["record"]
    if record_type in PLUGIN_EVENT_STATES:
        return PLUGIN_EVENT_STATES[record_type]
    state = record.get("state")
    return state if isinstance(state, str) and state in PLUGIN_STATES else None


def _build_plugins(types, subscriptions):
    state_by_plugin = {}
    for record in _plugin_state_events(types):
        plugin_id = record["pluginId"]
        state = _plugin_state(record)
        if state is not None:
            state_by_plugin[plugin_id] = (state, _opt_int(record, "tick"))
    generation_by_plugin = {}
    for record in types.get("generation", []):
        plugin_id = record["pluginId"]
        if isinstance(record.get("generationId"), str):
            generation_by_plugin[plugin_id] = record["generationId"]
    active_subs = {}
    for item in subscriptions["items"]:
        if item["state"] == "active":
            active_subs[item["pluginId"]] = active_subs.get(item["pluginId"], 0) + 1

    plugin_ids = set()
    for group in types.values():
        plugin_ids.update(r["pluginId"] for r in group if isinstance(r.get("pluginId"), str))
    plugin_ids.update(state_by_plugin)
    plugin_ids.update(generation_by_plugin)

    items = []
    by_state = {}
    for plugin_id in sorted(plugin_ids):
        state, state_tick = state_by_plugin.get(plugin_id, (None, None))
        by_state[state or "unknown"] = by_state.get(state or "unknown", 0) + 1
        items.append(
            {
                "pluginId": plugin_id,
                "state": state,
                "stateTick": state_tick,
                "generationId": generation_by_plugin.get(plugin_id),
                "activeSubscriptions": (
                    active_subs.get(plugin_id, 0) if subscriptions["available"] else None
                ),
            }
        )
    available = bool(items)
    return _view(
        available,
        len(_plugin_state_events(types)),
        items=items,
        byState=dict(sorted(by_state.items())) if available else None,
    )


def _build_generations(types):
    grouped = _group(types.get("generation", []), lambda r: r["generationId"])
    items = []
    for generation_id in sorted(grouped):
        group = grouped[generation_id]
        loaded_at = None
        unloaded_at = None
        reload_count = 0
        state_tick = None
        plugin_id = None
        for record in group:
            state = record["state"]
            tick = _opt_int(record, "tick")
            plugin_id = record["pluginId"]
            state_tick = tick
            if state == "loaded":
                loaded_at = tick if tick is not None else loaded_at
            elif state == "reloaded":
                loaded_at = tick if tick is not None else loaded_at
                reload_count += 1
            elif state == "unloaded":
                unloaded_at = tick if tick is not None else unloaded_at
            if "loadedAtTick" in record and loaded_at is None:
                loaded_at = _opt_int(record, "loadedAtTick")
            if "unloadedAtTick" in record and state == "unloaded":
                unloaded_at = _opt_int(record, "unloadedAtTick")
        last = group[-1]
        items.append(
            {
                "generationId": generation_id,
                "pluginId": plugin_id,
                "state": last["state"],
                "stateTick": state_tick,
                "loadedAtTick": loaded_at,
                "unloadedAtTick": unloaded_at,
                "reloadCount": reload_count,
                "events": len(group),
            }
        )
    by_state = {}
    for item in items:
        by_state[item["state"]] = by_state.get(item["state"], 0) + 1
    available = "generation" in types
    return _view(
        available,
        len(types.get("generation", [])),
        items=items,
        byState=dict(sorted(by_state.items())) if available else None,
    )


def _build_unload_reload(types, generations):
    generation_records = types.get("generation", [])
    unload_events = sum(1 for record in generation_records if record["state"] == "unloaded")
    reload_events = sum(1 for record in generation_records if record["state"] == "reloaded")
    per_plugin = {}
    for record in generation_records:
        entry = per_plugin.setdefault(record["pluginId"], {"unloadEvents": 0, "reloadEvents": 0})
        if record["state"] == "unloaded":
            entry["unloadEvents"] += 1
        elif record["state"] == "reloaded":
            entry["reloadEvents"] += 1
    by_plugin = [
        {"pluginId": plugin_id, "unloadEvents": data["unloadEvents"], "reloadEvents": data["reloadEvents"]}
        for plugin_id, data in sorted(per_plugin.items())
    ]
    unloaded_generations = sorted(
        item["generationId"] for item in generations["items"] if item["state"] == "unloaded"
    )
    available = bool(generation_records)
    return _view(
        available,
        len(generation_records),
        unloadEvents=unload_events if available else None,
        reloadEvents=reload_events if available else None,
        byPlugin=by_plugin,
        unloadedGenerations=unloaded_generations,
    )


# ---------------------------------------------------------------------------
# subscriptions
# ---------------------------------------------------------------------------


def _build_subscriptions(types):
    grouped = _group(types.get("subscription", []), lambda r: r["subscriptionId"])
    items = []
    for subscription_id in sorted(grouped):
        group = grouped[subscription_id]
        active = False
        registered_at = None
        unregistered_at = None
        reason = None
        current = group[0]
        event_type = _opt_str(group[0], "eventType")
        for record in group:
            action = record["action"]
            if action == "register":
                active = True
                registered_at = _opt_int(record, "tick")
                unregistered_at = None
                reason = None
            else:  # unregister; validated to be one of the two actions
                active = False
                unregistered_at = _opt_int(record, "tick")
                reason = _opt_str(record, "reason")
            if _opt_str(record, "eventType") is not None:
                event_type = _opt_str(record, "eventType")
            current = record
        items.append(
            {
                "subscriptionId": subscription_id,
                "pluginId": current["pluginId"],
                "eventType": event_type,
                "state": "active" if active else "inactive",
                "registeredAtTick": registered_at,
                "unregisteredAtTick": unregistered_at,
                "reason": reason,
            }
        )
    by_plugin = {}
    for item in items:
        entry = by_plugin.setdefault(item["pluginId"], {"active": 0, "inactive": 0})
        entry[item["state"]] += 1
    by_event = {}
    for item in items:
        if item["eventType"] is not None:
            by_event[item["eventType"]] = by_event.get(item["eventType"], 0) + 1
    active = sum(1 for item in items if item["state"] == "active")
    available = "subscription" in types
    return _view(
        available,
        len(types.get("subscription", [])),
        items=items,
        active=active if available else None,
        inactive=(len(items) - active) if available else None,
        byPlugin=[
            {"pluginId": plugin_id, **data} for plugin_id, data in sorted(by_plugin.items())
        ],
        byEventType=dict(sorted(by_event.items())),
    )


# ---------------------------------------------------------------------------
# calls / durations
# ---------------------------------------------------------------------------


def _build_calls(types):
    seen = any(record_type in types for record_type in CALL_RECORD_TYPES)
    per_callback = {}
    for counter, record_type in CALL_COUNTERS:
        for record in types.get(record_type, []):
            key = (record["pluginId"], record["callback"])
            bucket = per_callback.setdefault(key, {name: 0 for name, _ in CALL_COUNTERS})
            bucket[counter] += 1
    completed = types.get("callback.completed", [])
    overall = _duration_block(completed)
    # Per-callback durations through a separate pass over completed records.
    durations_by_key = _group(
        [record for record in completed if "durationMs" in record],
        lambda r: (r["pluginId"], r["callback"]),
    )
    missing_by_key = {}
    for record in completed:
        if "durationMs" not in record:
            key = (record["pluginId"], record["callback"])
            missing_by_key[key] = missing_by_key.get(key, 0) + 1

    callback_items = []
    for (plugin_id, callback), counters in per_callback.items():
        block = _duration_block(durations_by_key.get((plugin_id, callback), []))
        block["missing"] += missing_by_key.get((plugin_id, callback), 0)
        item = {"pluginId": plugin_id, "callback": callback}
        item.update(counters)
        item["durationMs"] = block
        callback_items.append(item)
    callback_items.sort(key=lambda item: (-item["executed"], -item["failed"], item["pluginId"], item["callback"]))

    totals = {name: 0 for name, _ in CALL_COUNTERS}
    by_plugin = {}
    for item in callback_items:
        for name, _ in CALL_COUNTERS:
            totals[name] += item[name]
        entry = by_plugin.setdefault(item["pluginId"], {name: 0 for name, _ in CALL_COUNTERS})
        for name, _ in CALL_COUNTERS:
            entry[name] += item[name]
    return _view(
        seen,
        sum(len(types.get(record_type, [])) for record_type in CALL_RECORD_TYPES),
        totals=totals if seen else None,
        byPlugin=[
            {"pluginId": plugin_id, **data}
            for plugin_id, data in sorted(by_plugin.items())
        ] if seen else [],
        byCallback=callback_items if seen else [],
        durationMs=overall,
    )


# ---------------------------------------------------------------------------
# exceptions
# ---------------------------------------------------------------------------


def _build_exceptions(types):
    grouped = {}
    for record in types.get("callback.exception", []):
        key = (
            record["pluginId"],
            record["callback"],
            record["exceptionType"],
            _opt_str(record, "message"),
        )
        grouped.setdefault(key, []).append(record)
    items = []
    for (plugin_id, callback, exception_type, message), group in grouped.items():
        items.append(
            {
                "pluginId": plugin_id,
                "callback": callback,
                "exceptionType": exception_type,
                "message": message,
                "count": len(group),
                "firstSeq": _opt_int(group[0], "seq"),
                "lastSeq": _opt_int(group[-1], "seq"),
            }
        )
    items.sort(
        key=lambda item: (
            -item["count"],
            item["pluginId"],
            item["callback"],
            item["exceptionType"],
            item["message"] or "",
        )
    )
    available = "callback.exception" in types
    return _view(
        available,
        len(types.get("callback.exception", [])),
        total=(sum(item["count"] for item in items) if available else None),
        items=items,
    )


# ---------------------------------------------------------------------------
# command queues
# ---------------------------------------------------------------------------


def _build_command_queues(types):
    grouped = _group(types.get("commandQueue", []), lambda r: r["pluginId"])
    items = []
    for plugin_id in sorted(grouped):
        group = grouped[plugin_id]
        counts = {action: 0 for action in QUEUE_ACTIONS}
        max_depth = None
        last_depth = None
        commands = {}
        failures = {}
        for record in group:
            action = _opt_str(record, "action")
            if action in counts:
                counts[action] += 1
            depth = _opt_int(record, "queueDepth")
            if depth is not None:
                max_depth = depth if max_depth is None else max(max_depth, depth)
                last_depth = depth
            command = _opt_str(record, "command")
            command_key = command if command is not None else "(unspecified)"
            command_counts = commands.setdefault(command_key, {name: 0 for name in QUEUE_ACTIONS})
            if action in command_counts:
                command_counts[action] += 1
            if action == "failed":
                reason = _opt_str(record, "reason") or "(unspecified)"
                failures[(command_key, reason)] = failures.get((command_key, reason), 0) + 1
        item = {
            "pluginId": plugin_id,
            "enqueued": counts["enqueued"],
            "completed": counts["completed"],
            "failed": counts["failed"],
            "cancelled": counts["cancelled"],
            "skipped": counts["skipped"],
            "maxQueueDepth": max_depth,
            "lastQueueDepth": last_depth,
            "byCommand": [
                {"command": command, **data} for command, data in sorted(commands.items())
            ],
            "failures": [
                {"command": command, "reason": reason, "count": count}
                for (command, reason), count in sorted(
                    failures.items(), key=lambda pair: (-pair[1], pair[0][0], pair[0][1])
                )
            ],
        }
        items.append(item)
    available = "commandQueue" in types
    return _view(
        available,
        len(types.get("commandQueue", [])),
        items=items if available else [],
    )


# ---------------------------------------------------------------------------
# timers
# ---------------------------------------------------------------------------


def _build_timers(types):
    grouped = _group(
        types.get("timer.registered", []) + types.get("timer.cancelled", []),
        lambda r: (r["pluginId"], r["timerId"]),
    )
    items = []
    for (plugin_id, timer_id) in sorted(grouped):
        group = _ordered(grouped[(plugin_id, timer_id)])
        registered = [r for r in group if r["record"] == "timer.registered"]
        state = "registered" if group[-1]["record"] == "timer.registered" else "cancelled"
        latest = group[-1]
        # Registration details come from the latest registration event.
        registration = registered[-1] if registered else None
        items.append(
            {
                "pluginId": plugin_id,
                "timerId": timer_id,
                "state": state,
                "dueAtTick": _opt_int(registration, "dueAtTick") if registration else None,
                "intervalTicks": _opt_int(registration, "intervalTicks") if registration else None,
                "callback": _opt_str(registration, "callback") if registration else None,
                "scope": _opt_str(registration, "scope") if registration else None,
                "token": _opt_str(registration, "token") if registration else None,
                "label": _opt_str(registration, "label") if registration else None,
                "stateTick": _opt_int(latest, "tick"),
                "reason": _opt_str(latest, "reason") if state == "cancelled" else None,
            }
        )
    active = [item for item in items if item["state"] == "registered"]
    active.sort(key=lambda item: (item["dueAtTick"] is None, item["dueAtTick"] or 0, item["pluginId"], item["timerId"]))
    available = bool(types.get("timer.registered") or types.get("timer.cancelled"))
    by_state = (
        {"registered": len(active), "cancelled": len(items) - len(active)} if available else None
    )
    return _view(
        available,
        len(types.get("timer.registered", [])) + len(types.get("timer.cancelled", [])),
        items=items,
        activeTimers=active,
        byState=by_state,
    )


# ---------------------------------------------------------------------------
# stale handles
# ---------------------------------------------------------------------------


def _build_stale_handles(types):
    stale_records = types.get("staleHandle", [])
    items = [
        {
            "pluginId": record["pluginId"],
            "handleId": record["handleId"],
            "kind": _opt_str(record, "kind"),
            "generationId": _opt_str(record, "generationId"),
            "reason": _opt_str(record, "reason"),
            "tick": _opt_int(record, "tick"),
            "seq": _opt_int(record, "seq"),
        }
        for record in sorted(
            stale_records,
            key=lambda r: (
                r["pluginId"],
                r["handleId"],
                _opt_int(r, "tick") if _opt_int(r, "tick") is not None else -1,
                _opt_int(r, "seq") if _opt_int(r, "seq") is not None else -1,
            ),
        )
    ]
    calls_present = any(record_type in types for record_type in CALL_RECORD_TYPES)
    skipped_stale = (
        sum(1 for record in types.get("call.executed", []) if record.get("outcome") == "skippedStale")
        if calls_present
        else None
    )
    queue_present = "commandQueue" in types
    queue_skipped = (
        sum(1 for record in types.get("commandQueue", []) if record.get("action") == "skipped")
        if queue_present
        else None
    )
    available = bool(stale_records) or calls_present or queue_present
    return _view(
        available,
        len(stale_records),
        items=items,
        references={
            "callSkippedStale": skipped_stale,
            "commandQueueSkipped": queue_skipped,
        },
    )


# ---------------------------------------------------------------------------
# operation failure reasons
# ---------------------------------------------------------------------------


def _build_failures(types):
    entries = []

    def add(plugin_id, operation, target, reason, record):
        entries.append(
            {
                "pluginId": plugin_id,
                "operation": operation,
                "target": target,
                "reason": reason,
                "tick": _opt_int(record, "tick"),
            }
        )

    for record in types.get("call.failed", []):
        add(
            record["pluginId"],
            "callback",
            record["callback"],
            _opt_str(record, "reason") or "(unspecified)",
            record,
        )
    for record in types.get("commandQueue", []):
        if record.get("action") == "failed":
            add(
                record["pluginId"],
                "command",
                _opt_str(record, "command"),
                _opt_str(record, "reason") or "(unspecified)",
                record,
            )
    for record in types.get("plugin.operationFailed", []):
        add(
            record["pluginId"],
            record["operation"],
            _opt_str(record, "target"),
            record["reason"],
            record,
        )

    grouped = {}
    for entry in entries:
        key = (entry["pluginId"], entry["operation"], entry["target"], entry["reason"])
        grouped.setdefault(key, []).append(entry)
    items = []
    for (plugin_id, operation, target, reason), group in grouped.items():
        items.append(
            {
                "pluginId": plugin_id,
                "operation": operation,
                "target": target,
                "reason": reason,
                "count": len(group),
                "firstTick": _opt_int(group[0], "tick"),
                "lastTick": _opt_int(group[-1], "tick"),
            }
        )
    items.sort(
        key=lambda item: (
            -item["count"],
            item["pluginId"],
            item["operation"],
            item["target"] or "",
            item["reason"],
        )
    )
    by_operation = {}
    for item in items:
        by_operation[item["operation"]] = by_operation.get(item["operation"], 0) + item["count"]
    available = bool(entries) or any(
        name in types for name in ("call.failed", "commandQueue", "plugin.operationFailed")
    )
    return _view(
        available,
        len(entries),
        total=len(entries) if available else None,
        items=items,
        byOperation=dict(sorted(by_operation.items())),
    )
