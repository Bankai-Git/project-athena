from collections import defaultdict
from dataclasses import dataclass
from math import ceil, sqrt
from uuid import UUID


@dataclass(frozen=True, slots=True)
class PatternSettings:
    window_seconds: int
    baseline_windows: int
    minimum_baseline_windows: int
    minimum_events: int
    sigma_multiplier: float

    def __post_init__(self) -> None:
        if self.window_seconds <= 0 or self.baseline_windows < 2:
            raise ValueError("Window size must be positive and baseline needs at least two windows.")
        if not 2 <= self.minimum_baseline_windows <= self.baseline_windows:
            raise ValueError("minimum_baseline_windows must fit within baseline_windows.")
        if self.minimum_events < 1 or self.sigma_multiplier <= 0:
            raise ValueError("minimum_events and sigma_multiplier must be positive.")


@dataclass(frozen=True, slots=True)
class PatternSignal:
    source: str
    event_type: str
    window_start: int
    observed_count: int
    baseline_mean: float
    threshold: int
    evidence_event_ids: tuple[UUID, ...]
    status: str = "observation"


class PatternDetector:
    """Detect count spikes against completed windows; emits signals, never incidents."""

    def __init__(self, settings: PatternSettings) -> None:
        self._settings = settings
        self._buckets: dict[tuple[str, str], dict[int, list[UUID]]] = defaultdict(dict)
        self._emitted: set[tuple[str, str, int]] = set()

    def observe(self, source: str, event_type: str, event_id: UUID, timestamp: int) -> PatternSignal | None:
        window = timestamp // self._settings.window_seconds
        key = (source, event_type)
        buckets = self._buckets[key]
        buckets.setdefault(window, []).append(event_id)
        baseline_windows = [
            buckets.get(index, [])
            for index in range(window - self._settings.baseline_windows, window)
        ]
        nonempty = [len(items) for items in baseline_windows if items]
        current = buckets[window]
        signal_key = (source, event_type, window)
        if (
            len(nonempty) < self._settings.minimum_baseline_windows
            or signal_key in self._emitted
        ):
            self._prune(buckets, window)
            return None

        mean = sum(nonempty) / len(nonempty)
        variance = sum((count - mean) ** 2 for count in nonempty) / len(nonempty)
        threshold = max(
            self._settings.minimum_events,
            ceil(mean + self._settings.sigma_multiplier * sqrt(variance)),
        )
        self._prune(buckets, window)
        if len(current) < threshold:
            return None
        self._emitted.add(signal_key)
        return PatternSignal(
            source=source,
            event_type=event_type,
            window_start=window * self._settings.window_seconds,
            observed_count=len(current),
            baseline_mean=mean,
            threshold=threshold,
            evidence_event_ids=tuple(current),
        )

    def _prune(self, buckets: dict[int, list[UUID]], current_window: int) -> None:
        oldest = current_window - self._settings.baseline_windows
        for window in tuple(buckets):
            if window < oldest:
                del buckets[window]
