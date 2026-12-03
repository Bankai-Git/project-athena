from datetime import date, datetime
from typing import Any
from uuid import UUID

from sqlalchemy import (
    CheckConstraint,
    Date,
    DateTime,
    ForeignKey,
    Index,
    Integer,
    String,
    Text,
    UniqueConstraint,
    func,
)
from sqlalchemy import Boolean
from sqlalchemy.dialects.postgresql import JSONB, UUID as PGUUID
from sqlalchemy.orm import DeclarativeBase, Mapped, mapped_column


class Base(DeclarativeBase):
    pass


class EventModel(Base):
    __tablename__ = "events"
    __table_args__ = (
        UniqueConstraint("source", "source_event_id", name="uq_events_source_event"),
        Index("ix_events_occurred_at", "occurred_at"),
        Index("ix_events_event_type_occurred_at", "event_type", "occurred_at"),
    )

    event_id: Mapped[UUID] = mapped_column(PGUUID(as_uuid=True), primary_key=True)
    source: Mapped[str] = mapped_column(String(128), nullable=False)
    source_event_id: Mapped[str] = mapped_column(String(256), nullable=False)
    event_type: Mapped[str] = mapped_column(String(128), nullable=False)
    occurred_at: Mapped[datetime] = mapped_column(DateTime(timezone=True), nullable=False)
    received_at: Mapped[datetime] = mapped_column(
        DateTime(timezone=True), nullable=False, server_default=func.now()
    )
    payload: Mapped[dict[str, Any]] = mapped_column(JSONB, nullable=False)
    fingerprint: Mapped[str] = mapped_column(String(64), nullable=False)


class IncidentModel(Base):
    __tablename__ = "incidents"
    __table_args__ = (
        Index("ix_incidents_status_updated_at", "status", "updated_at"),
    )

    incident_id: Mapped[UUID] = mapped_column(PGUUID(as_uuid=True), primary_key=True)
    title: Mapped[str] = mapped_column(String(250), nullable=False)
    status: Mapped[str] = mapped_column(String(32), nullable=False, default="open")
    severity: Mapped[str] = mapped_column(
        String(16), nullable=False, default="unclassified", server_default="unclassified"
    )
    confidence: Mapped[str] = mapped_column(
        String(16), nullable=False, default="low", server_default="low"
    )
    classification: Mapped[dict[str, Any]] = mapped_column(
        JSONB, nullable=False, default=dict, server_default="{}"
    )
    summary: Mapped[str | None] = mapped_column(Text)
    primary_event_id: Mapped[UUID | None] = mapped_column(
        PGUUID(as_uuid=True), ForeignKey("events.event_id", ondelete="SET NULL")
    )
    created_at: Mapped[datetime] = mapped_column(
        DateTime(timezone=True), nullable=False, server_default=func.now()
    )
    updated_at: Mapped[datetime] = mapped_column(
        DateTime(timezone=True), nullable=False, server_default=func.now()
    )
    resolved_at: Mapped[datetime | None] = mapped_column(DateTime(timezone=True))


class IncidentEventModel(Base):
    __tablename__ = "incident_events"
    __table_args__ = (Index("ix_incident_events_event_id", "event_id"),)

    incident_id: Mapped[UUID] = mapped_column(
        PGUUID(as_uuid=True),
        ForeignKey("incidents.incident_id", ondelete="CASCADE"),
        primary_key=True,
    )
    event_id: Mapped[UUID] = mapped_column(
        PGUUID(as_uuid=True),
        ForeignKey("events.event_id", ondelete="RESTRICT"),
        primary_key=True,
    )
    relationship_type: Mapped[str] = mapped_column(String(32), nullable=False)
    reason: Mapped[str] = mapped_column(Text, nullable=False)
    linked_by: Mapped[str] = mapped_column(String(128), nullable=False)
    linked_at: Mapped[datetime] = mapped_column(
        DateTime(timezone=True), nullable=False, server_default=func.now()
    )


class IncidentEvidenceModel(Base):
    __tablename__ = "incident_evidence"
    __table_args__ = (
        CheckConstraint(
            "availability IN ('available', 'archived', 'expired_deleted')",
            name="ck_incident_evidence_availability",
        ),
        Index("ix_incident_evidence_incident_id", "incident_id", "added_at"),
    )

    evidence_id: Mapped[UUID] = mapped_column(PGUUID(as_uuid=True), primary_key=True)
    incident_id: Mapped[UUID] = mapped_column(
        PGUUID(as_uuid=True),
        ForeignKey("incidents.incident_id", ondelete="CASCADE"),
        nullable=False,
    )
    evidence_type: Mapped[str] = mapped_column(String(32), nullable=False)
    reference: Mapped[str] = mapped_column(String(2048), nullable=False)
    availability: Mapped[str] = mapped_column(String(24), nullable=False)
    description: Mapped[str | None] = mapped_column(Text)
    added_by: Mapped[str] = mapped_column(String(128), nullable=False)
    added_at: Mapped[datetime] = mapped_column(
        DateTime(timezone=True), nullable=False, server_default=func.now()
    )


class AuditRecordModel(Base):
    __tablename__ = "audit_records"
    __table_args__ = (
        Index("ix_audit_records_entity", "entity_type", "entity_id", "occurred_at"),
        Index("ix_audit_records_occurred_at", "occurred_at"),
    )

    audit_id: Mapped[UUID] = mapped_column(PGUUID(as_uuid=True), primary_key=True)
    actor: Mapped[str] = mapped_column(String(128), nullable=False)
    action: Mapped[str] = mapped_column(String(128), nullable=False)
    entity_type: Mapped[str] = mapped_column(String(64), nullable=False)
    entity_id: Mapped[UUID | None] = mapped_column(PGUUID(as_uuid=True))
    occurred_at: Mapped[datetime] = mapped_column(
        DateTime(timezone=True), nullable=False, server_default=func.now()
    )
    details: Mapped[dict[str, Any]] = mapped_column(JSONB, nullable=False, default=dict)


class LearningRecordModel(Base):
    __tablename__ = "learning_records"
    __table_args__ = (
        CheckConstraint(
            "status IN ('active', 'superseded', 'outdated')",
            name="ck_learning_records_status",
        ),
        Index("ix_learning_records_status_updated_at", "status", "updated_at"),
    )

    learning_id: Mapped[UUID] = mapped_column(PGUUID(as_uuid=True), primary_key=True)
    title: Mapped[str] = mapped_column(String(250), nullable=False)
    status: Mapped[str] = mapped_column(String(16), nullable=False, default="active")
    current_revision: Mapped[int] = mapped_column(Integer, nullable=False, default=1)
    created_at: Mapped[datetime] = mapped_column(
        DateTime(timezone=True), nullable=False, server_default=func.now()
    )
    updated_at: Mapped[datetime] = mapped_column(
        DateTime(timezone=True), nullable=False, server_default=func.now()
    )


class LearningRevisionModel(Base):
    __tablename__ = "learning_revisions"
    __table_args__ = (
        UniqueConstraint("learning_id", "revision", name="uq_learning_revision"),
    )

    revision_id: Mapped[UUID] = mapped_column(PGUUID(as_uuid=True), primary_key=True)
    learning_id: Mapped[UUID] = mapped_column(
        PGUUID(as_uuid=True),
        ForeignKey("learning_records.learning_id", ondelete="RESTRICT"),
        nullable=False,
    )
    revision: Mapped[int] = mapped_column(Integer, nullable=False)
    content: Mapped[str] = mapped_column(Text, nullable=False)
    evidence_refs: Mapped[list[dict[str, Any]]] = mapped_column(
        JSONB, nullable=False, default=list
    )
    change_summary: Mapped[str | None] = mapped_column(Text)
    actor: Mapped[str] = mapped_column(String(128), nullable=False)
    created_at: Mapped[datetime] = mapped_column(
        DateTime(timezone=True), nullable=False, server_default=func.now()
    )


class OutboxRecordModel(Base):
    __tablename__ = "outbox_records"
    __table_args__ = (
        CheckConstraint(
            "status IN ('pending', 'processing', 'delivered', 'failed')",
            name="ck_outbox_records_status",
        ),
        Index("ix_outbox_records_ready", "status", "available_at"),
    )

    outbox_id: Mapped[UUID] = mapped_column(PGUUID(as_uuid=True), primary_key=True)
    message_type: Mapped[str] = mapped_column(String(128), nullable=False)
    payload: Mapped[dict[str, Any]] = mapped_column(JSONB, nullable=False)
    status: Mapped[str] = mapped_column(String(16), nullable=False, default="pending")
    attempts: Mapped[int] = mapped_column(Integer, nullable=False, default=0)
    available_at: Mapped[datetime] = mapped_column(
        DateTime(timezone=True), nullable=False, server_default=func.now()
    )
    created_at: Mapped[datetime] = mapped_column(
        DateTime(timezone=True), nullable=False, server_default=func.now()
    )
    delivered_at: Mapped[datetime | None] = mapped_column(DateTime(timezone=True))
    last_error: Mapped[str | None] = mapped_column(Text)


class AlertAnalysisModel(Base):
    """Hermes AI analysis of one Zabbix problem, and its delivery back to Zabbix."""

    __tablename__ = "alert_analyses"
    __table_args__ = (
        UniqueConstraint("event_id", name="uq_alert_analyses_event"),
        CheckConstraint(
            "status IN ('pending', 'analyzing', 'completed', 'failed', 'skipped')",
            name="ck_alert_analyses_status",
        ),
        Index("ix_alert_analyses_zabbix_event_id", "zabbix_event_id"),
        Index("ix_alert_analyses_status_requested_at", "status", "requested_at"),
    )

    analysis_id: Mapped[UUID] = mapped_column(PGUUID(as_uuid=True), primary_key=True)
    event_id: Mapped[UUID] = mapped_column(
        PGUUID(as_uuid=True), ForeignKey("events.event_id", ondelete="RESTRICT"), nullable=False
    )
    zabbix_event_id: Mapped[str] = mapped_column(String(20), nullable=False)
    status: Mapped[str] = mapped_column(String(16), nullable=False, default="pending")
    model: Mapped[str | None] = mapped_column(String(128))
    result: Mapped[str | None] = mapped_column(Text)
    error: Mapped[str | None] = mapped_column(Text)
    requested_at: Mapped[datetime] = mapped_column(
        DateTime(timezone=True), nullable=False, server_default=func.now()
    )
    completed_at: Mapped[datetime | None] = mapped_column(DateTime(timezone=True))
    zabbix_delivered_at: Mapped[datetime | None] = mapped_column(DateTime(timezone=True))
    zabbix_delivery_error: Mapped[str | None] = mapped_column(Text)


class LearningEventModel(Base):
    """A resolved problem with an administrator's confirmation, sent to Hermes to learn from."""

    __tablename__ = "learning_events"
    __table_args__ = (
        UniqueConstraint("zabbix_event_id", name="uq_learning_events_zabbix_event"),
        CheckConstraint("status IN ('pending', 'learning', 'completed', 'failed')",
                        name="ck_learning_events_status"),
    )

    learning_id: Mapped[UUID] = mapped_column(PGUUID(as_uuid=True), primary_key=True)
    zabbix_event_id: Mapped[str] = mapped_column(String(20), nullable=False)
    host: Mapped[str] = mapped_column(String(255), nullable=False)
    problem_name: Mapped[str] = mapped_column(Text, nullable=False)
    admin_note: Mapped[str] = mapped_column(Text, nullable=False)
    status: Mapped[str] = mapped_column(String(16), nullable=False, default="pending")
    result: Mapped[str | None] = mapped_column(Text)
    error: Mapped[str | None] = mapped_column(Text)
    requested_at: Mapped[datetime] = mapped_column(
        DateTime(timezone=True), nullable=False, server_default=func.now()
    )
    completed_at: Mapped[datetime | None] = mapped_column(DateTime(timezone=True))


class LearningTopicModel(Base):
    """One nightly internet-learning topic for Hermes (one row per topic per night)."""

    __tablename__ = "learning_topics"
    __table_args__ = (
        UniqueConstraint("topic_key", "session_start", name="uq_learning_topics_key_session"),
        CheckConstraint("status IN ('pending', 'learning', 'completed', 'failed')",
                        name="ck_learning_topics_status"),
    )

    topic_id: Mapped[UUID] = mapped_column(PGUUID(as_uuid=True), primary_key=True)
    topic_key: Mapped[str] = mapped_column(String(255), nullable=False)
    night: Mapped[date] = mapped_column(Date, nullable=False)
    origin: Mapped[str] = mapped_column(String(32), nullable=False)
    topic: Mapped[str] = mapped_column(Text, nullable=False)
    status: Mapped[str] = mapped_column(String(16), nullable=False, default="pending")
    result: Mapped[str | None] = mapped_column(Text)
    error: Mapped[str | None] = mapped_column(Text)
    requested_at: Mapped[datetime] = mapped_column(
        DateTime(timezone=True), nullable=False, server_default=func.now()
    )
    completed_at: Mapped[datetime | None] = mapped_column(DateTime(timezone=True))
    session_start: Mapped[datetime | None] = mapped_column(DateTime(timezone=True))


class LearningExamModel(Base):
    """The nightly exam of what Hermes learned: questions and certification by the external AI."""

    __tablename__ = "learning_exams"
    __table_args__ = (
        CheckConstraint("status IN ('running', 'completed', 'no_learning', 'failed')",
                        name="ck_learning_exams_status"),
    )

    exam_id: Mapped[UUID] = mapped_column(PGUUID(as_uuid=True), primary_key=True)
    night: Mapped[date] = mapped_column(Date, nullable=False)
    status: Mapped[str] = mapped_column(String(16), nullable=False, default="running")
    questions: Mapped[int | None] = mapped_column(Integer)
    correct: Mapped[int | None] = mapped_column(Integer)
    certified: Mapped[bool | None] = mapped_column(Boolean)
    certificate: Mapped[dict | None] = mapped_column(JSONB)
    details: Mapped[dict | None] = mapped_column(JSONB)
    report: Mapped[str | None] = mapped_column(Text)
    error: Mapped[str | None] = mapped_column(Text)
    started_at: Mapped[datetime] = mapped_column(
        DateTime(timezone=True), nullable=False, server_default=func.now()
    )
    finished_at: Mapped[datetime | None] = mapped_column(DateTime(timezone=True))
    reported_at: Mapped[datetime | None] = mapped_column(DateTime(timezone=True))


class LearningOutageModel(Base):
    """Internet lost during a learning session (migration 0011, 2026-11-26)."""

    __tablename__ = "learning_outages"

    outage_id: Mapped[UUID] = mapped_column(PGUUID(as_uuid=True), primary_key=True)
    session_start: Mapped[datetime] = mapped_column(DateTime(timezone=True), nullable=False)
    started_at: Mapped[datetime] = mapped_column(DateTime(timezone=True), nullable=False)
    ended_at: Mapped[datetime | None] = mapped_column(DateTime(timezone=True))
    detail: Mapped[str | None] = mapped_column(Text)


class LearningMakeupOfferModel(Base):
    """"Make up the lost learning?" asked on Discord, one per session (migration 0011)."""

    __tablename__ = "learning_makeup_offers"

    offer_id: Mapped[UUID] = mapped_column(PGUUID(as_uuid=True), primary_key=True)
    session_start: Mapped[datetime] = mapped_column(DateTime(timezone=True), nullable=False, unique=True)
    lost_minutes: Mapped[int] = mapped_column(Integer, nullable=False)
    offered_at: Mapped[datetime | None] = mapped_column(DateTime(timezone=True))
    expires_at: Mapped[datetime] = mapped_column(DateTime(timezone=True), nullable=False)
    decision: Mapped[str | None] = mapped_column(String(16))
    decided_by: Mapped[str | None] = mapped_column(String(64))
    decided_at: Mapped[datetime | None] = mapped_column(DateTime(timezone=True))


class LearningMakeupWindowModel(Base):
    """An approved make-up learning session; Core and memory-guard honour it (migration 0011)."""

    __tablename__ = "learning_makeup_windows"

    makeup_id: Mapped[UUID] = mapped_column(PGUUID(as_uuid=True), primary_key=True)
    for_session: Mapped[datetime | None] = mapped_column(DateTime(timezone=True))
    start_at: Mapped[datetime] = mapped_column(DateTime(timezone=True), nullable=False)
    end_at: Mapped[datetime] = mapped_column(DateTime(timezone=True), nullable=False)
    approved_by: Mapped[str] = mapped_column(String(64), nullable=False)
    created_at: Mapped[datetime] = mapped_column(DateTime(timezone=True), nullable=False,
                                                 server_default=func.now())


class DailyReportModel(Base):
    """The morning summary of the previous 24 hours, as sent to Discord."""

    __tablename__ = "daily_reports"

    report_date: Mapped[date] = mapped_column(Date, primary_key=True)
    period_from: Mapped[datetime] = mapped_column(DateTime(timezone=True), nullable=False)
    period_to: Mapped[datetime] = mapped_column(DateTime(timezone=True), nullable=False)
    data: Mapped[dict] = mapped_column(JSONB, nullable=False)
    report: Mapped[str] = mapped_column(Text, nullable=False)
    attempts: Mapped[int] = mapped_column(Integer, nullable=False, default=0)
    sent_at: Mapped[datetime | None] = mapped_column(DateTime(timezone=True))
    error: Mapped[str | None] = mapped_column(Text)
    created_at: Mapped[datetime] = mapped_column(
        DateTime(timezone=True), nullable=False, server_default=func.now()
    )


# ----------------------------------------------------------------- schema learning (migration 0012)
class SkillModel(Base):
    """One network skill Hermes learned, as catalogued by Core (app/analysis/skills.py)."""

    __tablename__ = "skills"
    __table_args__ = {"schema": "learning"}

    name: Mapped[str] = mapped_column(String(64), primary_key=True)
    description: Mapped[str] = mapped_column(Text, nullable=False, default="")
    content: Mapped[str] = mapped_column(Text, nullable=False, default="")
    device: Mapped[str] = mapped_column(String(128), nullable=False, default="")
    device_class: Mapped[str] = mapped_column(String(64), nullable=False, default="")
    layers: Mapped[str] = mapped_column(String(64), nullable=False, default="")
    kind: Mapped[str] = mapped_column(String(64), nullable=False, default="")
    sources: Mapped[list[Any]] = mapped_column(JSONB, nullable=False, default=list)
    confidence: Mapped[str] = mapped_column(String(16), nullable=False, default="")
    created_at: Mapped[datetime | None] = mapped_column(DateTime(timezone=True))
    created_by: Mapped[str] = mapped_column(String(128), nullable=False, default="")
    session_kind: Mapped[str] = mapped_column(String(32), nullable=False, default="")
    topic: Mapped[str] = mapped_column(Text, nullable=False, default="")
    topic_origin: Mapped[str] = mapped_column(String(32), nullable=False, default="")
    topic_by: Mapped[str] = mapped_column(String(128), nullable=False, default="")
    updated_at: Mapped[datetime | None] = mapped_column(DateTime(timezone=True))
    patch_count: Mapped[int] = mapped_column(Integer, nullable=False, default=0)
    cert_status: Mapped[str] = mapped_column(String(16), nullable=False, default="pending")
    cert_reason: Mapped[str] = mapped_column(Text, nullable=False, default="")
    cert_at: Mapped[datetime | None] = mapped_column(DateTime(timezone=True))
    certifier: Mapped[str] = mapped_column(String(128), nullable=False, default="")
    next_update: Mapped[datetime | None] = mapped_column(DateTime(timezone=True))
    deleted_at: Mapped[datetime | None] = mapped_column(DateTime(timezone=True))
    deleted_by: Mapped[str | None] = mapped_column(String(128))
    synced_at: Mapped[datetime] = mapped_column(DateTime(timezone=True), nullable=False,
                                                server_default=func.now())


class SkillEventModel(Base):
    """History of a skill: created, patched, certified, update requested, deleted."""

    __tablename__ = "skill_events"
    __table_args__ = (UniqueConstraint("skill", "at", "event", name="uq_skill_events"),
                      {"schema": "learning"})

    event_id: Mapped[UUID] = mapped_column(PGUUID(as_uuid=True), primary_key=True)
    skill: Mapped[str] = mapped_column(String(64), nullable=False, index=True)
    at: Mapped[datetime] = mapped_column(DateTime(timezone=True), nullable=False)
    event: Mapped[str] = mapped_column(String(32), nullable=False)
    actor: Mapped[str] = mapped_column(String(128), nullable=False, default="")
    detail: Mapped[dict[str, Any]] = mapped_column(JSONB, nullable=False, default=dict)


class SkillUpdateRequestModel(Base):
    """An administrator asked to re-learn a skill (password-checked, app/api/skills_admin.py)."""

    __tablename__ = "update_requests"
    __table_args__ = {"schema": "learning"}

    request_id: Mapped[UUID] = mapped_column(PGUUID(as_uuid=True), primary_key=True)
    skill: Mapped[str] = mapped_column(String(64), nullable=False)
    requested_by: Mapped[str] = mapped_column(String(128), nullable=False)
    requested_at: Mapped[datetime] = mapped_column(DateTime(timezone=True), nullable=False)
    status: Mapped[str] = mapped_column(String(16), nullable=False, default="queued")
    topic_id: Mapped[UUID | None] = mapped_column(PGUUID(as_uuid=True))


class PracticalExamModel(Base):
    """The practical exam of a learning session (app/analysis/practical.py, migration 0013)."""

    __tablename__ = "practical_exams"
    __table_args__ = {"schema": "learning"}

    exam_id: Mapped[UUID] = mapped_column(PGUUID(as_uuid=True), primary_key=True)
    session_start: Mapped[datetime] = mapped_column(DateTime(timezone=True), nullable=False, index=True)
    started_at: Mapped[datetime] = mapped_column(DateTime(timezone=True), nullable=False)
    finished_at: Mapped[datetime | None] = mapped_column(DateTime(timezone=True))
    status: Mapped[str] = mapped_column(String(16), nullable=False)
    details: Mapped[dict[str, Any]] = mapped_column(JSONB, nullable=False, default=dict)
