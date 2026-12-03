from datetime import datetime
from typing import Any, Literal
from uuid import UUID

from pydantic import BaseModel, ConfigDict, Field

Severity = Literal["critical", "high", "medium", "low", "unclassified"]
Confidence = Literal["high", "medium", "low"]


class EvidenceInput(BaseModel):
    model_config = ConfigDict(extra="forbid", str_strip_whitespace=True)

    evidence_type: Literal["event", "log", "metric", "topology", "configuration", "external"]
    reference: str = Field(min_length=1, max_length=2048)
    availability: Literal["available", "archived", "expired_deleted"]
    description: str | None = Field(default=None, max_length=2000)


class EvidenceCreate(EvidenceInput):
    actor: str = Field(min_length=1, max_length=128)


class ImpactAssessment(BaseModel):
    model_config = ConfigDict(extra="forbid")

    service_impact: Literal["unavailable", "degraded", "none", "unknown"] = "unknown"
    scope: Literal["localized", "multiple_sites", "global", "unknown"] = "unknown"
    redundancy_lost: bool = False
    security_or_data_risk: bool = False
    workaround_available: bool = False
    confidence: Confidence = "low"


class IncidentCreate(BaseModel):
    model_config = ConfigDict(extra="forbid", str_strip_whitespace=True)

    title: str = Field(min_length=1, max_length=250)
    summary: str | None = Field(default=None, max_length=10000)
    actor: str = Field(min_length=1, max_length=128)
    event_ids: list[UUID] = Field(default_factory=list, max_length=100)
    evidence: list[EvidenceInput] = Field(default_factory=list, max_length=100)
    assessment: ImpactAssessment = Field(default_factory=ImpactAssessment)


class IncidentTransition(BaseModel):
    model_config = ConfigDict(extra="forbid", str_strip_whitespace=True)

    status: Literal["acknowledged", "investigating", "resolved", "closed"]
    actor: str = Field(min_length=1, max_length=128)
    note: str | None = Field(default=None, max_length=2000)


class EventCorrelation(BaseModel):
    model_config = ConfigDict(extra="forbid", str_strip_whitespace=True)

    event_id: UUID
    relationship_type: Literal["trigger", "related", "impact", "recovery"]
    reason: str = Field(min_length=1, max_length=2000)
    actor: str = Field(min_length=1, max_length=128)


class EvidenceAvailabilityUpdate(BaseModel):
    model_config = ConfigDict(extra="forbid", str_strip_whitespace=True)

    availability: Literal["available", "archived", "expired_deleted"]
    actor: str = Field(min_length=1, max_length=128)
    note: str | None = Field(default=None, max_length=2000)


class IncidentView(BaseModel):
    incident_id: UUID
    title: str
    summary: str | None
    status: str
    severity: Severity
    confidence: Confidence
    classification: dict[str, Any]
    created_at: datetime
    updated_at: datetime
    resolved_at: datetime | None
