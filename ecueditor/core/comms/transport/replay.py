from __future__ import annotations
import json
from pathlib import Path
from typing import Mapping, Sequence, Union
from ecueditor.core.comms.transport.base import SerialParams
from ecueditor.core.errors import CommsError, CommsTimeout
from ecueditor.core.plugins.registry import register

_Resp = Union[bytes, bytearray, Sequence[bytes]]

@register("transports", "replay")
class ReplayTransport:
    """No-hardware transport: maps a written request to a scripted response (or response queue).

    Values are normalized to a list; each write pops the next until one remains (which repeats).
    This makes flaky/retry scenarios scriptable, e.g. {req: [bad_frame, good_frame]}.
    """
    name = "replay"

    def __init__(self, script: Mapping[bytes, _Resp] | None = None) -> None:
        self._script: dict[bytes, list[bytes]] = {}
        for key, val in (script or {}).items():
            self._script[bytes(key)] = self._as_list(val)
        self._rx = bytearray()
        self._open = False
        self.written: list[bytes] = []

    @staticmethod
    def _as_list(val: _Resp) -> list[bytes]:
        if isinstance(val, (bytes, bytearray)):
            return [bytes(val)]
        return [bytes(v) for v in val]

    def load_script(self, script: Mapping[bytes, _Resp]) -> None:
        for key, val in script.items():
            self._script[bytes(key)] = self._as_list(val)

    @classmethod
    def from_file(cls, path: str | Path) -> "ReplayTransport":
        """JSON of hex strings: {"120400": "12..." | ["12..","12.."]}."""
        script: dict[bytes, _Resp] = {}
        try:
            raw = json.loads(Path(path).read_text(encoding="utf-8-sig"))
            if not isinstance(raw, dict):
                raise ValueError("expected an object mapping requests to responses")
            for request, responses in raw.items():
                if isinstance(responses, str):
                    responses = [responses]
                if not isinstance(responses, list) or not all(isinstance(r, str) for r in responses):
                    raise ValueError(f"expected a hex string or list of hex strings for {request!r}")
                script[bytes.fromhex(request)] = [bytes.fromhex(r) for r in responses]
        except (OSError, ValueError) as exc:
            raise CommsError(f"Cannot read replay script {path}: {exc}") from exc
        return cls(script)

    def open(self, port: str, params: SerialParams) -> None:
        self._open = True

    def write(self, data: bytes) -> None:
        data = bytes(data)
        self.written.append(data)
        queue = self._script.get(data)
        if not queue:
            return                      # unknown request -> silence (caller times out)
        resp = queue.pop(0) if len(queue) > 1 else queue[0]
        self._rx += resp

    def read(self, n: int, timeout_ms: int) -> bytes:
        if len(self._rx) < n:
            self._rx.clear()
            raise CommsTimeout(f"replay short read: wanted {n}, had fewer")
        out = bytes(self._rx[:n])
        del self._rx[:n]
        return out

    def flush_input(self) -> None:
        self._rx.clear()

    def close(self) -> None:
        self._open = False

    @property
    def is_open(self) -> bool:
        return self._open
