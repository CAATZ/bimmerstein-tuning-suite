from __future__ import annotations

import csv
import math
from pathlib import Path

from ecueditor.core.dyno.run import ENGINE_SPEED, THROTTLE_ANGLE, VEHICLE_SPEED
from ecueditor.core.errors import ECUEditorError
from ecueditor.core.logger.engine import Sample
from ecueditor.core.logger.playback import channel_id_from_header

_TIME_SCALE_MS = {
    "time": 1.0, "time (ms)": 1.0, "time (msec)": 1.0, "time (milliseconds)": 1.0,
    "time/s": 1000.0, "seconds": 1000.0, "time (s)": 1000.0,
    "time (sec)": 1000.0, "time (seconds)": 1000.0,
}
_CHANNEL_NAMES = {
    ENGINE_SPEED: ("engine speed", "rpm"),
    THROTTLE_ANGLE: ("throttle",),
    VEHICLE_SPEED: ("vehicle speed",),
}


def load_dyno_samples(path: str | Path) -> list[Sample]:
    """Read a logger CSV using its recorded channel IDs or legacy name headers."""
    with Path(path).open(encoding="utf-8-sig", newline="") as stream:
        rows = csv.reader(stream)
        headers = next(rows, None)
        if headers is None:
            return []
        time_col = None
        columns: dict[str, int] = {}
        for i, header in enumerate(headers):
            label = header.strip().lower()
            if label in _TIME_SCALE_MS:
                if time_col is not None:
                    raise ECUEditorError(f"ambiguous time columns: {headers[time_col]!r} and {header!r}")
                time_col, time_scale = i, _TIME_SCALE_MS[label]
                continue
            channel = channel_id_from_header(header)
            if channel in _CHANNEL_NAMES:
                columns[channel] = i
            elif channel == header:
                for channel, names in _CHANNEL_NAMES.items():
                    if label.startswith(names):
                        columns.setdefault(channel, i)
        if time_col is None:
            raise ECUEditorError(f"no recognized time column in {path}")

        samples: list[Sample] = []
        for row in rows:
            if not row:
                continue
            try:
                values = {cid: float(row[i]) for cid, i in columns.items() if row[i].strip()}
                ts = float(row[time_col]) * time_scale
                if not math.isfinite(ts) or not all(map(math.isfinite, values.values())):
                    raise ValueError("expected finite numbers")
            except (ValueError, IndexError) as exc:
                raise ECUEditorError(f"malformed CSV row {rows.line_num} in {path}: {exc}") from exc
            samples.append(Sample(ts, values))
    return samples
