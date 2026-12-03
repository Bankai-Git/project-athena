"""Schema learning: the skill catalogue, its history and admin update requests (2026-11-27).

The schema itself is created by noras-database/init/07-create-learning-schema.sql (owned by
Core's role); this migration creates the tables in it.

Revision ID: 0012_learning_schema
Revises: 0011_learning_internet
"""
from alembic import op
import sqlalchemy as sa
from sqlalchemy.dialects.postgresql import JSONB, UUID

revision = "0012_learning_schema"
down_revision = "0011_learning_internet"
branch_labels = None
depends_on = None
S = "learning"


def upgrade() -> None:
    ts = lambda n, **k: sa.Column(n, sa.DateTime(timezone=True), **k)  # noqa: E731
    txt = lambda n: sa.Column(n, sa.Text, nullable=False, server_default="")  # noqa: E731
    op.create_table(
        "skills",
        sa.Column("name", sa.String(64), primary_key=True),
        txt("description"), txt("content"),
        sa.Column("device", sa.String(128), nullable=False, server_default=""),
        sa.Column("device_class", sa.String(64), nullable=False, server_default=""),
        sa.Column("layers", sa.String(64), nullable=False, server_default=""),
        sa.Column("kind", sa.String(64), nullable=False, server_default=""),
        sa.Column("sources", JSONB, nullable=False, server_default="[]"),
        sa.Column("confidence", sa.String(16), nullable=False, server_default=""),
        ts("created_at"),
        sa.Column("created_by", sa.String(128), nullable=False, server_default=""),
        sa.Column("session_kind", sa.String(32), nullable=False, server_default=""),
        txt("topic"),
        sa.Column("topic_origin", sa.String(32), nullable=False, server_default=""),
        sa.Column("topic_by", sa.String(128), nullable=False, server_default=""),
        ts("updated_at"),
        sa.Column("patch_count", sa.Integer, nullable=False, server_default="0"),
        sa.Column("cert_status", sa.String(16), nullable=False, server_default="pending"),
        txt("cert_reason"), ts("cert_at"),
        sa.Column("certifier", sa.String(128), nullable=False, server_default=""),
        ts("next_update"), ts("deleted_at"),
        sa.Column("deleted_by", sa.String(128)),
        ts("synced_at", nullable=False, server_default=sa.func.now()),
        schema=S,
    )
    op.create_table(
        "skill_events",
        sa.Column("event_id", UUID(as_uuid=True), primary_key=True),
        sa.Column("skill", sa.String(64), nullable=False, index=True),
        ts("at", nullable=False),
        sa.Column("event", sa.String(32), nullable=False),
        sa.Column("actor", sa.String(128), nullable=False, server_default=""),
        sa.Column("detail", JSONB, nullable=False, server_default="{}"),
        sa.UniqueConstraint("skill", "at", "event", name="uq_skill_events"),
        schema=S,
    )
    op.create_table(
        "update_requests",
        sa.Column("request_id", UUID(as_uuid=True), primary_key=True),
        sa.Column("skill", sa.String(64), nullable=False),
        sa.Column("requested_by", sa.String(128), nullable=False),
        ts("requested_at", nullable=False),
        sa.Column("status", sa.String(16), nullable=False, server_default="queued"),
        sa.Column("topic_id", UUID(as_uuid=True)),
        schema=S,
    )


def downgrade() -> None:
    for t in ("update_requests", "skill_events", "skills"):
        op.drop_table(t, schema=S)
