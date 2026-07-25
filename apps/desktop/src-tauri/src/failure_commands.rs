use crate::failures::{
    ActorKind, FailureServiceError, ListFailuresInput, MutationActor, OwnerLabelFilter,
};
use serde::{Deserialize, Deserializer};

pub(crate) fn desktop_failure_actor() -> MutationActor {
    MutationActor {
        kind: ActorKind::DesktopUser,
        label: "Desktop user".into(),
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
enum OwnerLabelCommandFilter {
    #[default]
    Omitted,
    Unassigned,
    Exact(String),
}

fn deserialize_owner_label<'de, D>(deserializer: D) -> Result<OwnerLabelCommandFilter, D::Error>
where
    D: Deserializer<'de>,
{
    Ok(match Option::<String>::deserialize(deserializer)? {
        Some(value) => OwnerLabelCommandFilter::Exact(value),
        None => OwnerLabelCommandFilter::Unassigned,
    })
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct ListFailuresCommandInput {
    #[serde(default)]
    statuses: Vec<String>,
    #[serde(default, deserialize_with = "deserialize_owner_label")]
    owner_label: OwnerLabelCommandFilter,
    limit: Option<i64>,
    after: Option<String>,
}

impl ListFailuresCommandInput {
    pub(crate) fn into_domain(self) -> Result<ListFailuresInput, FailureServiceError> {
        let owner_label = match self.owner_label {
            OwnerLabelCommandFilter::Omitted => OwnerLabelFilter::Any,
            OwnerLabelCommandFilter::Unassigned => OwnerLabelFilter::Unowned,
            OwnerLabelCommandFilter::Exact(value) => {
                let normalized = value.trim();
                if normalized.is_empty() {
                    return Err(FailureServiceError::validation(
                        "ownerLabel",
                        "must not be empty",
                    ));
                }
                OwnerLabelFilter::Exact(normalized.to_owned())
            }
        };
        Ok(ListFailuresInput {
            statuses: self.statuses,
            owner_label,
            limit: self.limit,
            after: self.after,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::failures::{ActorKind, FailureErrorCode, OwnerLabelFilter};

    #[test]
    fn desktop_mutations_use_a_trusted_actor() {
        let actor = desktop_failure_actor();
        assert_eq!(actor.kind, ActorKind::DesktopUser);
        assert_eq!(actor.label, "Desktop user");
    }

    #[test]
    fn list_input_preserves_omitted_null_and_exact_owner_semantics() {
        let omitted: ListFailuresCommandInput =
            serde_json::from_str(r#"{"statuses":["investigating"],"limit":50}"#).unwrap();
        assert_eq!(
            omitted.into_domain().unwrap().owner_label,
            OwnerLabelFilter::Any
        );

        let null: ListFailuresCommandInput =
            serde_json::from_str(r#"{"statuses":[],"ownerLabel":null}"#).unwrap();
        assert_eq!(
            null.into_domain().unwrap().owner_label,
            OwnerLabelFilter::Unowned
        );

        let exact: ListFailuresCommandInput =
            serde_json::from_str(r#"{"ownerLabel":"  Platform  ","after":"cursor"}"#).unwrap();
        let exact = exact.into_domain().unwrap();
        assert_eq!(
            exact.owner_label,
            OwnerLabelFilter::Exact("Platform".into())
        );
        assert_eq!(exact.after.as_deref(), Some("cursor"));
    }

    #[test]
    fn exact_owner_rejects_an_empty_normalized_label() {
        let input: ListFailuresCommandInput =
            serde_json::from_str(r#"{"ownerLabel":"   "}"#).unwrap();
        let error = input.into_domain().unwrap_err();
        assert_eq!(error.code, FailureErrorCode::ValidationError);
    }

    #[test]
    fn list_input_forwards_statuses_limit_and_cursor() {
        let input: ListFailuresCommandInput = serde_json::from_str(
            r#"{"statuses":["paused","dismissed"],"limit":100,"after":"opaque"}"#,
        )
        .unwrap();
        let domain = input.into_domain().unwrap();
        assert_eq!(domain.statuses, vec!["paused", "dismissed"]);
        assert_eq!(domain.limit, Some(100));
        assert_eq!(domain.after.as_deref(), Some("opaque"));
    }
}
