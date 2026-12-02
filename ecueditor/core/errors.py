from __future__ import annotations


class ECUEditorError(Exception):
    ...


class DefinitionError(ECUEditorError):
    ...


class NoMatchingRomError(ECUEditorError):
    def __init__(self, message: str, choices: tuple[str, ...] = ()) -> None:
        super().__init__(message)
        self.choices = choices


class TableError(ECUEditorError):
    ...


class ScalingError(ECUEditorError):
    ...


class ChecksumError(ECUEditorError):
    ...


class CommsError(ECUEditorError):
    ...


class CommsTimeout(CommsError):
    ...
