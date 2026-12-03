"""Alert analysis status 'skipped': the problem resolved before Hermes got to it (2026-11-26).

After a crash or power loss, boot-time problems (services restarting, Hermes not yet
up) recover within minutes; they are now skipped instead of analyzed.

Revision ID: 0010_analysis_skipped
Revises: 0009_chat_clear
"""
from alembic import op

revision = "0010_analysis_skipped"
down_revision = "0009_chat_clear"
branch_labels = None
depends_on = None


def upgrade() -> None:
    op.drop_constraint("ck_alert_analyses_status", "alert_analyses", type_="check")
    op.create_check_constraint(
        "ck_alert_analyses_status", "alert_analyses",
        "status IN ('pending', 'analyzing', 'completed', 'failed', 'skipped')")


def downgrade() -> None:
    op.execute("UPDATE alert_analyses SET status = 'failed' WHERE status = 'skipped'")
    op.drop_constraint("ck_alert_analyses_status", "alert_analyses", type_="check")
    op.create_check_constraint(
        "ck_alert_analyses_status", "alert_analyses",
        "status IN ('pending', 'analyzing', 'completed', 'failed')")
