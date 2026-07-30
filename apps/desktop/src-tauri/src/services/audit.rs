use crate::audit::{FailureAuditExport, FailureAuditReport};
use crate::db::Db;
use crate::failures::{FailureId, FailureServiceError, MutationActor};

pub fn get_failure_audit_report(
    db: &Db,
    failure_id: &FailureId,
) -> Result<FailureAuditReport, FailureServiceError> {
    db.get_failure_audit_report(failure_id)
}

pub fn export_failure_audit_report(
    db: &Db,
    failure_id: &FailureId,
    actor: MutationActor,
) -> Result<FailureAuditExport, FailureServiceError> {
    db.export_failure_audit_report(failure_id, actor)
}
