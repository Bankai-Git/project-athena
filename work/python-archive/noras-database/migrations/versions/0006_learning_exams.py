"""Nightly exam of what Hermes learned, set and certified by the external AI (2026-11-25).

Revision ID: 0006_learning_exams
Revises: 0005_learning_topics
"""
from alembic import op
import sqlalchemy as sa
from sqlalchemy.dialects import postgresql

revision = "0006_learning_exams"
down_revision = "0005_learning_topics"
branch_labels = None
depends_on = None


def upgrade() -> None:
    op.create_table(
        "learning_exams",
        sa.Column("exam_id", postgresql.UUID(as_uuid=True), primary_key=True),
        sa.Column("night", sa.Date(), nullable=False),
        sa.Column("status", sa.String(16), nullable=False, server_default="running"),
        sa.Column("questions", sa.Integer()),
        sa.Column("correct", sa.Integer()),
        sa.Column("certified", sa.Boolean()),
        sa.Column("certificate", postgresql.JSONB()),
        sa.Column("details", postgresql.JSONB()),
        sa.Column("report", sa.Text()),
        sa.Column("error", sa.Text()),
        sa.Column("started_at", sa.DateTime(timezone=True), server_default=sa.func.now(), nullable=False),
        sa.Column("finished_at", sa.DateTime(timezone=True)),
        sa.Column("reported_at", sa.DateTime(timezone=True)),
        sa.UniqueConstraint("night", name="uq_learning_exams_night"),
        sa.CheckConstraint("status IN ('running', 'completed', 'no_learning', 'failed')",
                           name="ck_learning_exams_status"),
    )


def downgrade() -> None:
    op.drop_table("learning_exams")
