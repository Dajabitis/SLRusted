"""Deterministic Markdown rendering of the inspector report.

The Markdown view is a human-readable projection of the same report dict the
JSON view serializes. Unavailable data is written as ``unavailable``; it is
never rendered as zero. No wall clock or locale-dependent formatting is used.
"""


def _text(value):
    if value is None:
        return "unavailable"
    return str(value)


def _num(value):
    if value is None:
        return "unavailable"
    if isinstance(value, bool):
        return "true" if value else "false"
    if isinstance(value, float):
        if value.is_integer():
            return str(int(value))
        return repr(value)
    return str(value)


def _cell(value):
    return _text(value).replace("|", "\\|").replace("\r", " ").replace("\n", " ")


def _table(headers, rows):
    lines = ["| " + " | ".join(headers) + " |", "|" + "|".join("---" for _ in headers) + "|"]
    for row in rows:
        lines.append("| " + " | ".join(_cell(cell) for cell in row) + " |")
    return "\n".join(lines)


def _section(title, body):
    return "## %s\n\n%s\n" % (title, body)


def _unavailable(reason):
    return "*Unavailable: %s.*" % reason


def render_markdown(report):
    """Render a report dict as Markdown with a trailing newline."""
    lines = []
    lines.append("# %s" % report["title"])
    lines.append("")
    lines.append(
        "`%s` %s — report schema %s"
        % (report["tool"]["name"], report["tool"]["version"], report["reportVersion"])
    )
    lines.append("")
    lines.append("> %s" % report["boundary"])
    lines.append("")

    summary = report["summary"]
    summary_rows = [
        ["Records", _num(summary["records"])],
        ["Input problems", _num(summary["problems"])],
        ["Unknown records", _num(summary["unknownRecords"])],
        ["Plugins", _num(summary["plugins"])],
        ["Generations", _num(summary["generations"])],
    ]
    lines.append(_section("Summary", _table(["Measure", "Value"], summary_rows)))
    if summary["recordTypes"]:
        type_rows = [[name, _num(count)] for name, count in summary["recordTypes"].items()]
        lines.append(_section("Records by type", _table(["Record type", "Count"], type_rows)))
    lines.append(
        "Duration percentiles use the **nearest-rank** method over "
        "`callback.completed.durationMs` records (milliseconds). With no "
        "samples, p50/p95/p99 are `unavailable`, never zero."
    )
    lines.append("")

    # Plugins and generations
    plugins = report["plugins"]
    if plugins["available"]:
        rows = [
            [
                item["pluginId"],
                _text(item["state"]),
                _num(item["stateTick"]),
                _text(item["generationId"]),
                _num(item["activeSubscriptions"]),
            ]
            for item in plugins["items"]
        ]
        body = _table(
            ["Plugin", "State", "State tick", "Generation", "Active subscriptions"], rows
        )
        if plugins["byState"]:
            body += "\n\nStates: " + ", ".join(
                "%s=%d" % (state, count) for state, count in plugins["byState"].items()
            )
    else:
        body = _unavailable("no plugin records in the input")
    lines.append(_section("Plugins", body))

    generations = report["generations"]
    if generations["available"]:
        rows = [
            [
                item["generationId"],
                item["pluginId"],
                item["state"],
                _num(item["stateTick"]),
                _num(item["loadedAtTick"]),
                _num(item["unloadedAtTick"]),
                _num(item["reloadCount"]),
                _num(item["events"]),
            ]
            for item in generations["items"]
        ]
        body = _table(
            [
                "Generation",
                "Plugin",
                "State",
                "State tick",
                "Loaded at",
                "Unloaded at",
                "Reloads",
                "Events",
            ],
            rows,
        )
    else:
        body = _unavailable("no generation records in the input")
    lines.append(_section("Generations", body))

    unload = report["unloadReload"]
    if unload["available"]:
        rows = [
            [item["pluginId"], _num(item["unloadEvents"]), _num(item["reloadEvents"])]
            for item in unload["byPlugin"]
        ]
        body = _table(["Plugin", "Unload events", "Reload events"], rows)
        body += "\n\n- Unload events: %s" % _num(unload["unloadEvents"])
        body += "\n- Reload events: %s" % _num(unload["reloadEvents"])
        if unload["unloadedGenerations"]:
            body += "\n- Generations currently unloaded: " + ", ".join(
                "`%s`" % generation for generation in unload["unloadedGenerations"]
            )
        else:
            body += "\n- Generations currently unloaded: none"
    else:
        body = _unavailable("no generation records in the input")
    lines.append(_section("Unload / reload state", body))

    # Subscriptions
    subscriptions = report["subscriptions"]
    if subscriptions["available"]:
        rows = [
            [
                item["subscriptionId"],
                item["pluginId"],
                _text(item["eventType"]),
                item["state"],
                _num(item["registeredAtTick"]),
                _num(item["unregisteredAtTick"]),
                _text(item["reason"]),
            ]
            for item in subscriptions["items"]
        ]
        body = _table(
            [
                "Subscription",
                "Plugin",
                "Event type",
                "State",
                "Registered at",
                "Unregistered at",
                "Reason",
            ],
            rows,
        )
        body += "\n\n- Active: %s" % _num(subscriptions["active"])
        body += "\n- Inactive: %s" % _num(subscriptions["inactive"])
    else:
        body = _unavailable("no subscription records in the input")
    lines.append(_section("Event subscriptions", body))

    # Calls and durations
    calls = report["calls"]
    if calls["available"]:
        totals = calls["totals"]
        overview_rows = [
            ["Scheduled", _num(totals["scheduled"])],
            ["Executed", _num(totals["executed"])],
            ["Succeeded", _num(totals["succeeded"])],
            ["Failed", _num(totals["failed"])],
            ["Completed", _num(totals["completed"])],
            ["Exceptions", _num(totals["exceptions"])],
        ]
        body = _table(["Call counter", "Value"], overview_rows)
        duration = calls["durationMs"]
        body += "\n\n- Duration samples: %s" % _num(duration["count"])
        body += "\n- Percentile method: `%s`" % duration["method"]
        body += "\n- p50: %s ms" % _num(duration["p50"])
        body += "\n- p95: %s ms" % _num(duration["p95"])
        body += "\n- p99: %s ms" % _num(duration["p99"])
        body += "\n- Completed records without `durationMs`: %s" % _num(duration["missing"])
        if calls["byCallback"]:
            rows = []
            for item in calls["byCallback"]:
                p = item["durationMs"]
                rows.append(
                    [
                        item["pluginId"],
                        item["callback"],
                        _num(item["scheduled"]),
                        _num(item["executed"]),
                        _num(item["succeeded"]),
                        _num(item["failed"]),
                        _num(item["completed"]),
                        _num(item["exceptions"]),
                        _num(p["p50"]),
                        _num(p["p95"]),
                        _num(p["p99"]),
                    ]
                )
            body += "\n\n" + _table(
                [
                    "Plugin",
                    "Callback",
                    "Scheduled",
                    "Executed",
                    "Succeeded",
                    "Failed",
                    "Completed",
                    "Exceptions",
                    "p50 ms",
                    "p95 ms",
                    "p99 ms",
                ],
                rows,
            )
        else:
            body += "\n\nNo per-callback rows."
    else:
        body = _unavailable("no call or callback records in the input")
    lines.append(_section("Call counts and callback durations", body))

    # Exceptions
    exceptions = report["exceptions"]
    if exceptions["available"]:
        rows = [
            [
                item["pluginId"],
                item["callback"],
                item["exceptionType"],
                _text(item["message"]),
                _num(item["count"]),
                _num(item["firstSeq"]),
                _num(item["lastSeq"]),
            ]
            for item in exceptions["items"]
        ]
        body = _table(
            ["Plugin", "Callback", "Exception type", "Message", "Count", "First seq", "Last seq"],
            rows,
        )
        body += "\n\n- Total exceptions: %s" % _num(exceptions["total"])
    else:
        body = _unavailable("no callback.exception records in the input")
    lines.append(_section("Exceptions", body))

    # Command queues
    queues = report["commandQueues"]
    if queues["available"]:
        rows = [
            [
                item["pluginId"],
                _num(item["enqueued"]),
                _num(item["completed"]),
                _num(item["failed"]),
                _num(item["cancelled"]),
                _num(item["skipped"]),
                _num(item["maxQueueDepth"]),
                _num(item["lastQueueDepth"]),
            ]
            for item in queues["items"]
        ]
        body = _table(
            [
                "Plugin",
                "Enqueued",
                "Completed",
                "Failed",
                "Cancelled",
                "Skipped",
                "Max depth",
                "Last depth",
            ],
            rows,
        )
        command_rows = []
        for item in queues["items"]:
            for command in item["byCommand"]:
                command_rows.append(
                    [
                        item["pluginId"],
                        command["command"],
                        _num(command["enqueued"]),
                        _num(command["completed"]),
                        _num(command["failed"]),
                        _num(command["cancelled"]),
                        _num(command["skipped"]),
                    ]
                )
        if command_rows:
            body += "\n\n" + _table(
                ["Plugin", "Command", "Enqueued", "Completed", "Failed", "Cancelled", "Skipped"],
                command_rows,
            )
    else:
        body = _unavailable("no commandQueue records in the input")
    lines.append(_section("Command queues", body))

    # Timers
    timers = report["timers"]
    if timers["available"]:
        rows = [
            [
                item["pluginId"],
                item["timerId"],
                item["callback"],
                _num(item["dueAtTick"]),
                _num(item["intervalTicks"]),
                _text(item["scope"]),
                _text(item["token"]),
                _text(item["label"]),
            ]
            for item in timers["activeTimers"]
        ]
        body = _table(
            ["Plugin", "Timer", "Callback", "Due tick", "Interval", "Scope", "Token", "Label"],
            rows,
        )
        body += "\n\n- Active timers: %s" % _num(timers["byState"]["registered"])
        body += "\n- Cancelled timers: %s" % _num(timers["byState"]["cancelled"])
    else:
        body = _unavailable("no timer records in the input")
    lines.append(_section("Active timers", body))

    # Stale handles
    stale = report["staleHandles"]
    if stale["available"]:
        if stale["items"]:
            rows = [
                [
                    item["pluginId"],
                    item["handleId"],
                    _text(item["kind"]),
                    _text(item["reason"]),
                    _text(item["generationId"]),
                    _num(item["tick"]),
                ]
                for item in stale["items"]
            ]
            body = _table(
                ["Plugin", "Handle", "Kind", "Reason", "Generation", "Tick"], rows
            )
        else:
            body = "No stale-handle records."
        refs = stale["references"]
        body += (
            "\n\n- Stale callbacks skipped (`call.executed` outcome `skippedStale`): %s"
            % _num(refs["callSkippedStale"])
        )
        body += "\n- Skipped command-queue entries: %s" % _num(refs["commandQueueSkipped"])
    else:
        body = _unavailable("no stale-handle, call or command-queue records in the input")
    lines.append(_section("Stale handles", body))

    # Failures
    failures = report["failures"]
    if failures["available"]:
        if failures["items"]:
            rows = [
                [
                    item["pluginId"],
                    item["operation"],
                    _text(item["target"]),
                    item["reason"],
                    _num(item["count"]),
                    _num(item["firstTick"]),
                    _num(item["lastTick"]),
                ]
                for item in failures["items"]
            ]
            body = _table(
                ["Plugin", "Operation", "Target", "Reason", "Count", "First tick", "Last tick"],
                rows,
            )
        else:
            body = "No operation failures."
        body += "\n\n- Total failures: %s" % _num(failures["total"])
        if failures["byOperation"]:
            body += "\n- By operation: " + ", ".join(
                "%s=%d" % (operation, count)
                for operation, count in failures["byOperation"].items()
            )
    else:
        body = _unavailable("no failure-bearing records in the input")
    lines.append(_section("Operation failure reasons", body))

    # Input problems
    problems = report["problems"]
    if problems:
        rows = [[_num(item["line"]), item["code"], item["message"]] for item in problems]
        body = _table(["Line", "Code", "Message"], rows)
    else:
        body = "No input problems."
    lines.append(_section("Input problems", body))

    return "\n".join(lines).rstrip() + "\n"
