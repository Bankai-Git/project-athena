"""Discord chat with the AI about alerts (user decision 2026-11-25).

Revision ID: 0008_chat
Revises: 0007_daily_reports
"""
from alembic import op
import sqlalchemy as sa

revision = "0008_chat"
down_revision = "0007_daily_reports"
branch_labels = None
depends_on = None


def upgrade() -> None:
    op.create_table(
        "chat_threads",
        sa.Column("thread_id", sa.String(32), primary_key=True),       # Discord thread/channel id
        sa.Column("zabbix_event_id", sa.String(20)),
        sa.Column("host", sa.String(255)),
        sa.Column("context", sa.Text()),                               # masked alert + data
        sa.Column("created_by", sa.String(64)),
        sa.Column("created_at", sa.DateTime(timezone=True), server_default=sa.func.now(), nullable=False),
    )
    op.create_table(
        "chat_messages",
        sa.Column("message_id", sa.BigInteger(), primary_key=True, autoincrement=True),
        sa.Column("thread_id", sa.String(32), nullable=False, index=True),
        sa.Column("role", sa.String(16), nullable=False),
        sa.Column("author", sa.String(64)),
        sa.Column("content", sa.Text(), nullable=False),               # masked, as sent to the AI
        sa.Column("model", sa.String(128)),
        sa.Column("created_at", sa.DateTime(timezone=True), server_default=sa.func.now(), nullable=False),
        sa.CheckConstraint("role IN ('user', 'assistant')", name="ck_chat_messages_role"),
    )


def downgrade() -> None:
    op.drop_table("chat_messages")
    op.drop_table("chat_threads")
