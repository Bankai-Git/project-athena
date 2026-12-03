"""/clear in the Discord chat: the AI forgets the history, the audit stays (2026-11-25).

Revision ID: 0009_chat_clear
Revises: 0008_chat
"""
from alembic import op
import sqlalchemy as sa

revision = "0009_chat_clear"
down_revision = "0008_chat"
branch_labels = None
depends_on = None


def upgrade() -> None:
    op.add_column("chat_threads", sa.Column("cleared_at", sa.DateTime(timezone=True)))
    op.add_column("chat_threads", sa.Column("cleared_by", sa.String(64)))


def downgrade() -> None:
    op.drop_column("chat_threads", "cleared_by")
    op.drop_column("chat_threads", "cleared_at")
