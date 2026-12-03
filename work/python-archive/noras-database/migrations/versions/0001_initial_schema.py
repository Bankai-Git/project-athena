"""Initial N.O.R.A.S. relational schema.

Revision ID: 0001_initial_schema
Revises:
"""
from alembic import op
import sqlalchemy as sa
from sqlalchemy.dialects import postgresql

revision = "0001_initial_schema"
down_revision = None
branch_labels = None
depends_on = None


def upgrade() -> None:
    op.create_table(
        "events",
        sa.Column("event_id", postgresql.UUID(as_uuid=True), primary_key=True),
        sa.Column("source", sa.String(128), nullable=False),
        sa.Column("source_event_id", sa.String(256), nullable=False),
        sa.Column("event_type", sa.String(128), nullable=False),
        sa.Column("occurred_at", sa.DateTime(timezone=True), nullable=False),
        sa.Column("received_at", sa.DateTime(timezone=True), server_default=sa.func.now(), nullable=False),
        sa.Column("payload", postgresql.JSONB(), nullable=False),
        sa.Column("fingerprint", sa.String(64), nullable=False),
        sa.UniqueConstraint("source", "source_event_id", name="uq_events_source_event"),
    )
    op.create_index("ix_events_occurred_at", "events", ["occurred_at"])
    op.create_index("ix_events_event_type_occurred_at", "events", ["event_type", "occurred_at"])

    op.create_table(
        "incidents",
        sa.Column("incident_id", postgresql.UUID(as_uuid=True), primary_key=True),
        sa.Column("title", sa.String(250), nullable=False),
        sa.Column("status", sa.String(32), nullable=False),
        sa.Column("summary", sa.Text()),
        sa.Column("primary_event_id", postgresql.UUID(as_uuid=True), sa.ForeignKey("events.event_id", ondelete="SET NULL")),
        sa.Column("created_at", sa.DateTime(timezone=True), server_default=sa.func.now(), nullable=False),
        sa.Column("updated_at", sa.DateTime(timezone=True), server_default=sa.func.now(), nullable=False),
        sa.Column("resolved_at", sa.DateTime(timezone=True)),
    )
    op.create_index("ix_incidents_status_updated_at", "incidents", ["status", "updated_at"])

    op.create_table(
        "audit_records",
        sa.Column("audit_id", postgresql.UUID(as_uuid=True), primary_key=True),
        sa.Column("actor", sa.String(128), nullable=False),
        sa.Column("action", sa.String(128), nullable=False),
        sa.Column("entity_type", sa.String(64), nullable=False),
        sa.Column("entity_id", postgresql.UUID(as_uuid=True)),
        sa.Column("occurred_at", sa.DateTime(timezone=True), server_default=sa.func.now(), nullable=False),
        sa.Column("details", postgresql.JSONB(), nullable=False),
    )
    op.create_index("ix_audit_records_entity", "audit_records", ["entity_type", "entity_id", "occurred_at"])
    op.create_index("ix_audit_records_occurred_at", "audit_records", ["occurred_at"])

    op.create_table(
        "learning_records",
        sa.Column("learning_id", postgresql.UUID(as_uuid=True), primary_key=True),
        sa.Column("title", sa.String(250), nullable=False),
        sa.Column("status", sa.String(16), nullable=False),
        sa.Column("current_revision", sa.Integer(), nullable=False),
        sa.Column("created_at", sa.DateTime(timezone=True), server_default=sa.func.now(), nullable=False),
        sa.Column("updated_at", sa.DateTime(timezone=True), server_default=sa.func.now(), nullable=False),
        sa.CheckConstraint("status IN ('active', 'superseded', 'outdated')", name="ck_learning_records_status"),
    )
    op.create_index("ix_learning_records_status_updated_at", "learning_records", ["status", "updated_at"])

    op.create_table(
        "learning_revisions",
        sa.Column("revision_id", postgresql.UUID(as_uuid=True), primary_key=True),
        sa.Column("learning_id", postgresql.UUID(as_uuid=True), sa.ForeignKey("learning_records.learning_id", ondelete="RESTRICT"), nullable=False),
        sa.Column("revision", sa.Integer(), nullable=False),
        sa.Column("content", sa.Text(), nullable=False),
        sa.Column("evidence_refs", postgresql.JSONB(), nullable=False),
        sa.Column("change_summary", sa.Text()),
        sa.Column("actor", sa.String(128), nullable=False),
        sa.Column("created_at", sa.DateTime(timezone=True), server_default=sa.func.now(), nullable=False),
        sa.UniqueConstraint("learning_id", "revision", name="uq_learning_revision"),
    )

    op.create_table(
        "outbox_records",
        sa.Column("outbox_id", postgresql.UUID(as_uuid=True), primary_key=True),
        sa.Column("message_type", sa.String(128), nullable=False),
        sa.Column("payload", postgresql.JSONB(), nullable=False),
        sa.Column("status", sa.String(16), nullable=False),
        sa.Column("attempts", sa.Integer(), nullable=False),
        sa.Column("available_at", sa.DateTime(timezone=True), server_default=sa.func.now(), nullable=False),
        sa.Column("created_at", sa.DateTime(timezone=True), server_default=sa.func.now(), nullable=False),
        sa.Column("delivered_at", sa.DateTime(timezone=True)),
        sa.Column("last_error", sa.Text()),
        sa.CheckConstraint("status IN ('pending', 'processing', 'delivered', 'failed')", name="ck_outbox_records_status"),
    )
    op.create_index("ix_outbox_records_ready", "outbox_records", ["status", "available_at"])


def downgrade() -> None:
    op.drop_index("ix_outbox_records_ready", table_name="outbox_records")
    op.drop_table("outbox_records")
    op.drop_table("learning_revisions")
    op.drop_index("ix_learning_records_status_updated_at", table_name="learning_records")
    op.drop_table("learning_records")
    op.drop_index("ix_audit_records_occurred_at", table_name="audit_records")
    op.drop_index("ix_audit_records_entity", table_name="audit_records")
    op.drop_table("audit_records")
    op.drop_index("ix_incidents_status_updated_at", table_name="incidents")
    op.drop_table("incidents")
    op.drop_index("ix_events_event_type_occurred_at", table_name="events")
    op.drop_index("ix_events_occurred_at", table_name="events")
    op.drop_table("events")
