"""Nightly internet learning topics for Hermes (user decision 2026-11-25).

Revision ID: 0005_learning_topics
Revises: 0004_learning_events
"""
from alembic import op
import sqlalchemy as sa
from sqlalchemy.dialects import postgresql

revision = "0005_learning_topics"
down_revision = "0004_learning_events"
branch_labels = None
depends_on = None


def upgrade() -> None:
    op.create_table(
        "learning_topics",
        sa.Column("topic_id", postgresql.UUID(as_uuid=True), primary_key=True),
        sa.Column("topic_key", sa.String(255), nullable=False),
        sa.Column("night", sa.Date(), nullable=False),
        sa.Column("origin", sa.String(32), nullable=False),
        sa.Column("topic", sa.Text(), nullable=False),
        sa.Column("status", sa.String(16), nullable=False, server_default="pending"),
        sa.Column("result", sa.Text()),
        sa.Column("error", sa.Text()),
        sa.Column("requested_at", sa.DateTime(timezone=True), server_default=sa.func.now(), nullable=False),
        sa.Column("completed_at", sa.DateTime(timezone=True)),
        sa.UniqueConstraint("topic_key", "night", name="uq_learning_topics_key_night"),
        sa.CheckConstraint("status IN ('pending', 'learning', 'completed', 'failed')",
                           name="ck_learning_topics_status"),
    )


def downgrade() -> None:
    op.drop_table("learning_topics")
