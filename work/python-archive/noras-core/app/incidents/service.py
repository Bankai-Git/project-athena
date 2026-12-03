from datetime import UTC, datetime
from uuid import UUID, uuid4

from fastapi import HTTPException
from sqlalchemy import select
from sqlalchemy.engine import Engine
from sqlalchemy.orm import Session

from app.database.models import (
    AuditRecordModel,
    EventModel,
    IncidentEventModel,
    IncidentEvidenceModel,
    IncidentModel,
)
from app.incidents.schemas import (
    EvidenceInput,
    ImpactAssessment,
    IncidentCreate,
    IncidentTransition,
)

TRANSITIONS = {
    "open": {"acknowledged", "investigating", "resolved"},
    "acknowledged": {"investigating", "resolved"},
    "investigating": {"resolved"},
    "resolved": {"investigating", "closed"},
    "closed": set(),
}


def classify_severity(
    assessment: ImpactAssessment, has_usable_evidence: bool
) -> tuple[str, dict[str, object]]:
    facts = assessment.model_dump()
    if not has_usable_evidence:
        return "unclassified", {
            "rule_id": "evidence_required",
            "rationale": "No available or archived evidence supports an impact classification.",
            "assessment": facts,
        }

    impact, scope = assessment.service_impact, assessment.scope
    if assessment.security_or_data_risk or (
        scope == "global" and impact == "unavailable"
    ):
        severity, rule = "critical", "critical_risk_or_global_outage"
    elif (
        scope in {"multiple_sites", "global"} and impact in {"unavailable", "degraded"}
    ) or (
        assessment.redundancy_lost and impact in {"unavailable", "degraded"}
    ):
        severity, rule = "high", "multi_site_or_redundancy_impact"
    elif scope == "localized" and impact in {"unavailable", "degraded"}:
        severity, rule = "medium", "localized_service_impact"
    elif impact == "none":
        severity, rule = "low", "evidence_without_current_service_impact"
    else:
        severity, rule = "unclassified", "insufficient_impact_facts"

    return severity, {
        "rule_id": rule,
        "rationale": f"Classified as {severity} from the recorded impact assessment and evidence references.",
        "assessment": facts,
    }


class IncidentService:
    def __init__(self, engine: Engine) -> None:
        self._engine = engine

    def create(self, request: IncidentCreate) -> IncidentModel:
        with Session(self._engine, expire_on_commit=False) as session, session.begin():
            events = list(session.scalars(select(EventModel).where(EventModel.event_id.in_(request.event_ids)))) if request.event_ids else []
            if len(events) != len(set(request.event_ids)):
                raise HTTPException(status_code=404, detail="One or more events were not found.")
            usable = bool(events) or any(e.availability in {"available", "archived"} for e in request.evidence)
            severity, classification = classify_severity(request.assessment, usable)
            incident = IncidentModel(
                incident_id=uuid4(),
                title=request.title,
                summary=request.summary,
                status="open",
                severity=severity,
                confidence=request.assessment.confidence,
                classification=classification,
                primary_event_id=events[0].event_id if events else None,
            )
            session.add(incident)
            session.flush()
            for event in events:
                session.add(IncidentEventModel(
                    incident_id=incident.incident_id,
                    event_id=event.event_id,
                    relationship_type="related",
                    reason="Attached as initial incident evidence.",
                    linked_by=request.actor,
                ))
            self._add_evidence(session, incident.incident_id, request.evidence, request.actor)
            session.add(self._audit(request.actor, "incident.created", incident.incident_id, {
                "severity": severity, "confidence": request.assessment.confidence,
                "evidence_count": len(events) + len(request.evidence),
            }))
            session.flush()
            return incident

    def get(self, incident_id: UUID) -> IncidentModel | None:
        with Session(self._engine) as session:
            incident = session.get(IncidentModel, incident_id)
            if incident is not None:
                session.expunge(incident)
            return incident

    def transition(self, incident_id: UUID, request: IncidentTransition) -> IncidentModel:
        with Session(self._engine, expire_on_commit=False) as session, session.begin():
            incident = session.scalar(select(IncidentModel).where(
                IncidentModel.incident_id == incident_id
            ).with_for_update())
            if incident is None:
                raise HTTPException(status_code=404, detail="Incident not found.")
            if request.status not in TRANSITIONS.get(incident.status, set()):
                raise HTTPException(status_code=409, detail=f"Invalid transition: {incident.status} -> {request.status}.")
            previous = incident.status
            incident.status = request.status
            incident.updated_at = datetime.now(UTC)
            if request.status == "resolved":
                incident.resolved_at = datetime.now(UTC)
            elif request.status == "investigating":
                # Reopening an incident clears the previous resolution time.
                incident.resolved_at = None
            session.add(self._audit(request.actor, "incident.status_changed", incident_id, {
                "from": previous, "to": request.status, "note": request.note,
            }))
            session.flush()
            return incident

    def correlate(self, incident_id: UUID, event_id: UUID, *, relationship_type: str, reason: str, actor: str) -> None:
        with Session(self._engine) as session, session.begin():
            if session.get(IncidentModel, incident_id) is None:
                raise HTTPException(status_code=404, detail="Incident not found.")
            if session.get(EventModel, event_id) is None:
                raise HTTPException(status_code=404, detail="Event not found.")
            existing = session.get(IncidentEventModel, (incident_id, event_id))
            if existing is not None:
                raise HTTPException(status_code=409, detail="Event is already correlated with this incident.")
            session.add(IncidentEventModel(
                incident_id=incident_id, event_id=event_id,
                relationship_type=relationship_type, reason=reason, linked_by=actor,
            ))
            incident = session.get(IncidentModel, incident_id)
            if incident and incident.primary_event_id is None:
                incident.primary_event_id = event_id
            session.add(self._audit(actor, "incident.event_correlated", incident_id, {
                "event_id": str(event_id), "relationship_type": relationship_type, "reason": reason,
            }))

    def add_evidence(self, incident_id: UUID, evidence: EvidenceInput, actor: str) -> UUID:
        with Session(self._engine) as session, session.begin():
            if session.get(IncidentModel, incident_id) is None:
                raise HTTPException(status_code=404, detail="Incident not found.")
            evidence_id = self._add_evidence(session, incident_id, [evidence], actor)[0]
            session.add(self._audit(actor, "incident.evidence_added", incident_id, {
                "evidence_id": str(evidence_id), "availability": evidence.availability,
                "evidence_type": evidence.evidence_type,
            }))
            return evidence_id

    def update_evidence_availability(
        self, incident_id: UUID, evidence_id: UUID, availability: str, actor: str, note: str | None
    ) -> None:
        with Session(self._engine) as session, session.begin():
            evidence = session.get(IncidentEvidenceModel, evidence_id)
            if evidence is None or evidence.incident_id != incident_id:
                raise HTTPException(status_code=404, detail="Evidence reference not found.")
            previous = evidence.availability
            evidence.availability = availability
            session.add(self._audit(actor, "incident.evidence_availability_changed", incident_id, {
                "evidence_id": str(evidence_id), "from": previous,
                "to": availability, "note": note,
            }))

    @staticmethod
    def _add_evidence(session: Session, incident_id: UUID, evidence: list[EvidenceInput], actor: str) -> list[UUID]:
        evidence_ids = []
        for item in evidence:
            evidence_id = uuid4()
            evidence_ids.append(evidence_id)
            session.add(IncidentEvidenceModel(
                evidence_id=evidence_id, incident_id=incident_id,
                evidence_type=item.evidence_type, reference=item.reference,
                availability=item.availability, description=item.description, added_by=actor,
            ))
        return evidence_ids

    @staticmethod
    def _audit(actor: str, action: str, incident_id: UUID, details: dict[str, object]) -> AuditRecordModel:
        return AuditRecordModel(
            audit_id=uuid4(), actor=actor, action=action, entity_type="incident",
            entity_id=incident_id, details=details,
        )
