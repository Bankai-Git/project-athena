"""learning.practical_exams: the practical exam of each learning session (2026-11-27).

Revision ID: 0013_practical_exams
Revises: 0012_learning_schema
"""
from alembic import op
import sqlalchemy as sa
from sqlalchemy.dialects.postgresql import JSONB, UUID

revision = "0013_practical_exams"
down_revision = "0012_learning_schema"
branch_labels = None
depends_on = None


def upgrade() -> None:
    op.create_table(
        "practical_exams",
        sa.Column("exam_id", UUID(as_uuid=True), primary_key=True),
        sa.Column("session_start", sa.DateTime(timezone=True), nullable=False, index=True),
        sa.Column("started_at", sa.DateTime(timezone=True), nullable=False),
        sa.Column("finished_at", sa.DateTime(timezone=True)),
        sa.Column("status", sa.String(16), nullable=False),
        sa.Column("details", JSONB, nullable=False, server_default="{}"),
        schema="learning",
    )


def downgrade() -> None:
    op.drop_table("practical_exams", schema="learning")
