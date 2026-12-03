"""Add incident severity, event correlation, and evidence references.

Revision ID: 0002_incident_management
Revises: 0001_initial_schema
"""
from alembic import op
import sqlalchemy as sa
from sqlalchemy.dialects import postgresql

revision = "0002_incident_management"
down_revision = "0001_initial_schema"
branch_labels = None
depends_on = None


def upgrade() -> None:
    op.add_column("incidents", sa.Column("severity", sa.String(16), server_default="unclassified", nullable=False))
    op.add_column("incidents", sa.Column("confidence", sa.String(16), server_default="low", nullable=False))
    op.add_column("incidents", sa.Column("classification", postgresql.JSONB(), server_default="{}", nullable=False))
    op.create_table(
        "incident_events",
        sa.Column("incident_id", postgresql.UUID(as_uuid=True), sa.ForeignKey("incidents.incident_id", ondelete="CASCADE"), primary_key=True),
        sa.Column("event_id", postgresql.UUID(as_uuid=True), sa.ForeignKey("events.event_id", ondelete="RESTRICT"), primary_key=True),
        sa.Column("relationship_type", sa.String(32), nullable=False),
        sa.Column("reason", sa.Text(), nullable=False),
        sa.Column("linked_by", sa.String(128), nullable=False),
        sa.Column("linked_at", sa.DateTime(timezone=True), server_default=sa.func.now(), nullable=False),
    )
    op.create_index("ix_incident_events_event_id", "incident_events", ["event_id"])
    op.create_table(
        "incident_evidence",
        sa.Column("evidence_id", postgresql.UUID(as_uuid=True), primary_key=True),
        sa.Column("incident_id", postgresql.UUID(as_uuid=True), sa.ForeignKey("incidents.incident_id", ondelete="CASCADE"), nullable=False),
        sa.Column("evidence_type", sa.String(32), nullable=False),
        sa.Column("reference", sa.String(2048), nullable=False),
        sa.Column("availability", sa.String(24), nullable=False),
        sa.Column("description", sa.Text()),
        sa.Column("added_by", sa.String(128), nullable=False),
        sa.Column("added_at", sa.DateTime(timezone=True), server_default=sa.func.now(), nullable=False),
        sa.CheckConstraint("availability IN ('available', 'archived', 'expired_deleted')", name="ck_incident_evidence_availability"),
    )
    op.create_index("ix_incident_evidence_incident_id", "incident_evidence", ["incident_id", "added_at"])


def downgrade() -> None:
    op.drop_index("ix_incident_evidence_incident_id", table_name="incident_evidence")
    op.drop_table("incident_evidence")
    op.drop_index("ix_incident_events_event_id", table_name="incident_events")
    op.drop_table("incident_events")
    op.drop_column("incidents", "classification")
    op.drop_column("incidents", "confidence")
    op.drop_column("incidents", "severity")
