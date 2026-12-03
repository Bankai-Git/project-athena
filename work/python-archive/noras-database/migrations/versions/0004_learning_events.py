"""Track resolved problems that an administrator confirmed, sent to Hermes to learn from.

Revision ID: 0004_learning_events
Revises: 0003_alert_analyses
"""
from alembic import op
import sqlalchemy as sa
from sqlalchemy.dialects import postgresql

revision = "0004_learning_events"
down_revision = "0003_alert_analyses"
branch_labels = None
depends_on = None


def upgrade() -> None:
    op.create_table(
        "learning_events",
        sa.Column("learning_id", postgresql.UUID(as_uuid=True), primary_key=True),
        sa.Column("zabbix_event_id", sa.String(20), nullable=False),
        sa.Column("host", sa.String(255), nullable=False),
        sa.Column("problem_name", sa.Text(), nullable=False),
        sa.Column("admin_note", sa.Text(), nullable=False),
        sa.Column("status", sa.String(16), nullable=False, server_default="pending"),
        sa.Column("result", sa.Text()),
        sa.Column("error", sa.Text()),
        sa.Column("requested_at", sa.DateTime(timezone=True), server_default=sa.func.now(), nullable=False),
        sa.Column("completed_at", sa.DateTime(timezone=True)),
        sa.UniqueConstraint("zabbix_event_id", name="uq_learning_events_zabbix_event"),
        sa.CheckConstraint("status IN ('pending', 'learning', 'completed', 'failed')",
                           name="ck_learning_events_status"),
    )


def downgrade() -> None:
    op.drop_table("learning_events")
