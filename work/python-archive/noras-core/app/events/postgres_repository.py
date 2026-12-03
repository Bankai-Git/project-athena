from datetime import UTC, datetime

from sqlalchemy import and_, or_, select
from sqlalchemy.dialects.postgresql import insert
from sqlalchemy.engine import Engine
from sqlalchemy.orm import Session

from app.database.models import EventModel
from app.events.domain import EventConflictError, StoredEvent


class PostgresEventRepository:
    def __init__(self, engine: Engine) -> None:
        self._engine = engine

    def store_if_new(self, event: StoredEvent) -> tuple[StoredEvent, bool]:
        values = {
            "event_id": event.event_id,
            "source": event.source,
            "source_event_id": event.source_event_id,
            "event_type": event.event_type,
            "occurred_at": event.occurred_at,
            "received_at": event.received_at,
            "payload": event.payload,
            "fingerprint": event.fingerprint,
        }
        statement = (
            insert(EventModel)
            .values(**values)
            .on_conflict_do_nothing(constraint="uq_events_source_event")
            .returning(EventModel)
        )

        with Session(self._engine) as session, session.begin():
            inserted = session.execute(statement).scalar_one_or_none()
            if inserted is not None:
                return self._to_stored_event(inserted), True

            existing = session.execute(
                select(EventModel).where(
                    EventModel.source == event.source,
                    EventModel.source_event_id == event.source_event_id,
                )
            ).scalar_one()
            if existing.fingerprint != event.fingerprint:
                raise EventConflictError
            return self._to_stored_event(existing), False

    def list_selected_logs_since(self, since: datetime) -> list[StoredEvent]:
        """Load the bounded durable log-event history used to rebuild a pattern baseline."""
        with Session(self._engine) as session:
            rows = session.scalars(
                select(EventModel)
                .where(
                    or_(
                        EventModel.payload["_noras_selected_log"].as_boolean().is_(True),
                        and_(
                            EventModel.payload["evidence_reference"].as_string().is_not(None),
                            EventModel.payload["timestamp_quality"].as_string().is_not(None),
                            EventModel.payload["severity"].as_string().is_not(None),
                        ),
                    ),
                    EventModel.occurred_at >= since,
                    EventModel.occurred_at <= datetime.now(UTC),
                )
                .order_by(EventModel.occurred_at, EventModel.event_id)
            )
            return [self._to_stored_event(row) for row in rows]

    @staticmethod
    def _to_stored_event(row: EventModel) -> StoredEvent:
        return StoredEvent(
            event_id=row.event_id,
            source=row.source,
            source_event_id=row.source_event_id,
            event_type=row.event_type,
            occurred_at=row.occurred_at,
            received_at=row.received_at,
            payload=row.payload,
            fingerprint=row.fingerprint,
        )
