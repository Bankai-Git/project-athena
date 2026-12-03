"""Store Hermes AI analyses of Zabbix alerts and their delivery back to Zabbix.

Revision ID: 0003_alert_analyses
Revises: 0002_incident_management
"""
from alembic import op
import sqlalchemy as sa
from sqlalchemy.dialects import postgresql

revision = "0003_alert_analyses"
down_revision = "0002_incident_management"
branch_labels = None
depends_on = None


def upgrade() -> None:
    op.create_table(
        "alert_analyses",
        sa.Column("analysis_id", postgresql.UUID(as_uuid=True), primary_key=True),
        sa.Column("event_id", postgresql.UUID(as_uuid=True),
                  sa.ForeignKey("events.event_id", ondelete="RESTRICT"), nullable=False),
        sa.Column("zabbix_event_id", sa.String(20), nullable=False),
        sa.Column("status", sa.String(16), nullable=False, server_default="pending"),
        sa.Column("model", sa.String(128)),
        sa.Column("result", sa.Text()),
        sa.Column("error", sa.Text()),
        sa.Column("requested_at", sa.DateTime(timezone=True), server_default=sa.func.now(), nullable=False),
        sa.Column("completed_at", sa.DateTime(timezone=True)),
        sa.Column("zabbix_delivered_at", sa.DateTime(timezone=True)),
        sa.Column("zabbix_delivery_error", sa.Text()),
        sa.UniqueConstraint("event_id", name="uq_alert_analyses_event"),
        sa.CheckConstraint("status IN ('pending', 'analyzing', 'completed', 'failed')",
                           name="ck_alert_analyses_status"),
    )
    op.create_index("ix_alert_analyses_zabbix_event_id", "alert_analyses", ["zabbix_event_id"])
    op.create_index("ix_alert_analyses_status_requested_at", "alert_analyses", ["status", "requested_at"])


def downgrade() -> None:
    op.drop_index("ix_alert_analyses_status_requested_at", table_name="alert_analyses")
    op.drop_index("ix_alert_analyses_zabbix_event_id", table_name="alert_analyses")
    op.drop_table("alert_analyses")
