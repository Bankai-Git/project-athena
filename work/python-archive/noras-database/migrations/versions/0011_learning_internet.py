"""Learning survives Internet loss: outages, make-up windows/offers, per-session keys (2026-11-26).

* learning_outages: when the Internet was lost during a learning session (reports, Zabbix).
* learning_makeup_offers: after a session lost learning time, Core asks the administrator on
  Discord whether to make it up; one offer per session.
* learning_makeup_windows: an approved make-up session (start/end). Core and the Hermes
  memory-guard both honour it, so no file or .env edit is needed any more.
* A topic or an exam belongs to a learning SESSION (its start time), not to a calendar date:
  a make-up during the day and the next night no longer collide.

Revision ID: 0011_learning_internet
Revises: 0010_analysis_skipped
"""
from alembic import op
import sqlalchemy as sa
from sqlalchemy.dialects.postgresql import UUID

revision = "0011_learning_internet"
down_revision = "0010_analysis_skipped"
branch_labels = None
depends_on = None


def upgrade() -> None:
    op.add_column("learning_topics", sa.Column("session_start", sa.DateTime(timezone=True)))
    op.drop_constraint("uq_learning_topics_key_night", "learning_topics", type_="unique")
    op.create_unique_constraint("uq_learning_topics_key_session", "learning_topics",
                                ["topic_key", "session_start"])
    op.drop_constraint("uq_learning_exams_night", "learning_exams", type_="unique")
    op.create_index("ix_learning_exams_started_at", "learning_exams", ["started_at"])

    op.create_table(
        "learning_outages",
        sa.Column("outage_id", UUID(as_uuid=True), primary_key=True),
        sa.Column("session_start", sa.DateTime(timezone=True), nullable=False),
        sa.Column("started_at", sa.DateTime(timezone=True), nullable=False),
        sa.Column("ended_at", sa.DateTime(timezone=True)),
        sa.Column("detail", sa.Text),
    )
    op.create_index("ix_learning_outages_session", "learning_outages", ["session_start"])
    op.create_table(
        "learning_makeup_offers",
        sa.Column("offer_id", UUID(as_uuid=True), primary_key=True),
        sa.Column("session_start", sa.DateTime(timezone=True), nullable=False, unique=True),
        sa.Column("lost_minutes", sa.Integer, nullable=False),
        sa.Column("offered_at", sa.DateTime(timezone=True)),
        sa.Column("expires_at", sa.DateTime(timezone=True), nullable=False),
        sa.Column("decision", sa.String(16)),
        sa.Column("decided_by", sa.String(64)),
        sa.Column("decided_at", sa.DateTime(timezone=True)),
        sa.CheckConstraint("decision IS NULL OR decision IN ('approved', 'declined', 'expired')",
                           name="ck_learning_makeup_offers_decision"),
    )
    op.create_table(
        "learning_makeup_windows",
        sa.Column("makeup_id", UUID(as_uuid=True), primary_key=True),
        sa.Column("for_session", sa.DateTime(timezone=True)),
        sa.Column("start_at", sa.DateTime(timezone=True), nullable=False),
        sa.Column("end_at", sa.DateTime(timezone=True), nullable=False),
        sa.Column("approved_by", sa.String(64), nullable=False),
        sa.Column("created_at", sa.DateTime(timezone=True), nullable=False, server_default=sa.func.now()),
    )
    # The Hermes memory-guard reads this table on the read-only cache as role hermes.
    op.execute("GRANT SELECT ON learning_makeup_windows TO PUBLIC")


def downgrade() -> None:
    op.drop_table("learning_makeup_windows")
    op.drop_table("learning_makeup_offers")
    op.drop_index("ix_learning_outages_session", "learning_outages")
    op.drop_table("learning_outages")
    op.drop_index("ix_learning_exams_started_at", "learning_exams")
    op.create_unique_constraint("uq_learning_exams_night", "learning_exams", ["night"])
    op.drop_constraint("uq_learning_topics_key_session", "learning_topics", type_="unique")
    op.create_unique_constraint("uq_learning_topics_key_night", "learning_topics", ["topic_key", "night"])
    op.drop_column("learning_topics", "session_start")
