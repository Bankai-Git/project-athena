from datetime import UTC, datetime
from typing import Any
from uuid import UUID, uuid4

from sqlalchemy import func, select
from sqlalchemy.engine import Engine
from sqlalchemy.orm import Session

from app.database.models import (
    AuditRecordModel,
    IncidentModel,
    LearningRecordModel,
    LearningRevisionModel,
    OutboxRecordModel,
)


class IncidentRepository:
    def __init__(self, engine: Engine) -> None:
        self._engine = engine

    def create(
        self,
        *,
        title: str,
        summary: str | None = None,
        primary_event_id: UUID | None = None,
    ) -> IncidentModel:
        incident = IncidentModel(
            incident_id=uuid4(),
            title=title,
            status="open",
            summary=summary,
            primary_event_id=primary_event_id,
        )
        with Session(self._engine, expire_on_commit=False) as session, session.begin():
            session.add(incident)
            session.flush()
            session.expunge(incident)
        return incident

    def get(self, incident_id: UUID) -> IncidentModel | None:
        with Session(self._engine) as session:
            incident = session.get(IncidentModel, incident_id)
            if incident is not None:
                session.expunge(incident)
            return incident


class AuditRepository:
    def __init__(self, engine: Engine) -> None:
        self._engine = engine

    def append(
        self,
        *,
        actor: str,
        action: str,
        entity_type: str,
        entity_id: UUID | None = None,
        details: dict[str, Any] | None = None,
    ) -> AuditRecordModel:
        record = AuditRecordModel(
            audit_id=uuid4(),
            actor=actor,
            action=action,
            entity_type=entity_type,
            entity_id=entity_id,
            details=details or {},
        )
        with Session(self._engine) as session, session.begin():
            session.add(record)
            session.flush()
            session.expunge(record)
        return record

    def list_for_entity(
        self, entity_type: str, entity_id: UUID, *, limit: int = 100
    ) -> list[AuditRecordModel]:
        with Session(self._engine) as session:
            records = list(
                session.scalars(
                    select(AuditRecordModel)
                    .where(
                        AuditRecordModel.entity_type == entity_type,
                        AuditRecordModel.entity_id == entity_id,
                    )
                    .order_by(AuditRecordModel.occurred_at.desc())
                    .limit(limit)
                )
            )
            for record in records:
                session.expunge(record)
            return records


class LearningRepository:
    def __init__(self, engine: Engine) -> None:
        self._engine = engine

    def create(
        self,
        *,
        title: str,
        content: str,
        actor: str,
        evidence_refs: list[dict[str, Any]] | None = None,
    ) -> LearningRecordModel:
        learning_id = uuid4()
        record = LearningRecordModel(
            learning_id=learning_id,
            title=title,
            status="active",
            current_revision=1,
        )
        revision = LearningRevisionModel(
            revision_id=uuid4(),
            learning_id=learning_id,
            revision=1,
            content=content,
            evidence_refs=evidence_refs or [],
            actor=actor,
        )
        with Session(self._engine) as session, session.begin():
            session.add_all([record, revision])
            session.flush()
            session.expunge(record)
        return record

    def revise(
        self,
        learning_id: UUID,
        *,
        content: str,
        actor: str,
        change_summary: str | None = None,
        evidence_refs: list[dict[str, Any]] | None = None,
    ) -> LearningRecordModel | None:
        with Session(self._engine) as session, session.begin():
            record = session.scalar(
                select(LearningRecordModel)
                .where(LearningRecordModel.learning_id == learning_id)
                .with_for_update()
            )
            if record is None:
                return None
            revision_number = record.current_revision + 1
            session.add(
                LearningRevisionModel(
                    revision_id=uuid4(),
                    learning_id=learning_id,
                    revision=revision_number,
                    content=content,
                    evidence_refs=evidence_refs or [],
                    change_summary=change_summary,
                    actor=actor,
                )
            )
            record.current_revision = revision_number
            record.status = "active"
            record.updated_at = datetime.now(UTC)
            session.flush()
            session.expunge(record)
        return record

    def set_status(self, learning_id: UUID, status: str) -> bool:
        if status not in {"active", "superseded", "outdated"}:
            raise ValueError("Unsupported learning status.")
        with Session(self._engine) as session, session.begin():
            record = session.get(LearningRecordModel, learning_id)
            if record is None:
                return False
            record.status = status
            record.updated_at = datetime.now(UTC)
            return True


class OutboxRepository:
    def __init__(self, engine: Engine) -> None:
        self._engine = engine

    def enqueue(self, message_type: str, payload: dict[str, Any]) -> UUID:
        outbox_id = uuid4()
        with Session(self._engine) as session, session.begin():
            session.add(
                OutboxRecordModel(
                    outbox_id=outbox_id,
                    message_type=message_type,
                    payload=payload,
                    status="pending",
                    attempts=0,
                )
            )
        return outbox_id

    def claim_due(
        self, *, limit: int = 20, message_types: tuple[str, ...] | None = None
    ) -> list[OutboxRecordModel]:
        if limit < 1:
            raise ValueError("limit must be positive.")
        conditions = [
            OutboxRecordModel.status == "pending",
            OutboxRecordModel.available_at <= func.now(),
        ]
        if message_types:
            conditions.append(OutboxRecordModel.message_type.in_(message_types))
        with Session(self._engine, expire_on_commit=False) as session, session.begin():
            records = list(
                session.scalars(
                    select(OutboxRecordModel)
                    .where(*conditions)
                    .order_by(OutboxRecordModel.available_at)
                    .limit(limit)
                    .with_for_update(skip_locked=True)
                )
            )
            for record in records:
                record.status = "processing"
                record.attempts += 1
            return records

    def mark_delivered(self, outbox_id: UUID) -> bool:
        with Session(self._engine) as session, session.begin():
            record = session.get(OutboxRecordModel, outbox_id)
            if record is None:
                return False
            record.status = "delivered"
            record.delivered_at = datetime.now(UTC)
            return True

    def mark_failed(
        self, outbox_id: UUID, *, error: str, retry_at: datetime | None = None
    ) -> bool:
        with Session(self._engine) as session, session.begin():
            record = session.get(OutboxRecordModel, outbox_id)
            if record is None:
                return False
            record.status = "pending" if retry_at is not None else "failed"
            record.available_at = retry_at or record.available_at
            record.last_error = error[:4000]
            return True
