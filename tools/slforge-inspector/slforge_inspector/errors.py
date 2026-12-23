"""Error types for the inspector input boundary."""


class InspectorError(Exception):
    """Base class for inspector failures that should be shown to the user."""


class InputError(InspectorError):
    """An input file or argument could not be read or is not valid input."""


class SchemaError(InspectorError):
    """Input contains schema problems and strict mode was requested."""

    def __init__(self, message, problems=()):
        super().__init__(message)
        self.problems = tuple(problems)


class ReportError(InspectorError):
    """The report could not be rendered."""
