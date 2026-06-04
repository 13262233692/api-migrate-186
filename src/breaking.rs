use crate::diff::{Change, ChangeType, DiffResult, ChangeLocation};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum BreakingType {
    EndpointRemoved,
    ParameterRemoved,
    ParameterRequiredAdded,
    ParameterTypeChanged,
    PropertyRemoved,
    PropertyTypeChanged,
    PropertyRequiredAdded,
    RequestBodyAdded,
    RequestBodyRequired,
    ResponseRemoved,
    ResponseTypeChanged,
    SchemaRemoved,
    EnumValuesReduced,
    EnumConstraintAdded,
    ConstraintTightened,
    NullableChangedToFalse,
    FormatChanged,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct BreakingChange {
    pub change: Change,
    pub breaking_type: BreakingType,
    pub severity: Severity,
    pub impact: String,
    pub migration_advice: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Severity {
    High,
    Medium,
    Low,
}

pub struct BreakingChangeDetector;

impl BreakingChangeDetector {
    pub fn detect(diff_result: &DiffResult) -> Vec<BreakingChange> {
        let mut breaking_changes = Vec::new();

        for change in &diff_result.changes {
            if let Some(breaking) = Self::classify_breaking(change) {
                breaking_changes.push(breaking);
            }
        }

        breaking_changes.sort_by(|a, b| b.severity.cmp(&a.severity));
        breaking_changes
    }

    fn classify_breaking(change: &Change) -> Option<BreakingChange> {
        match &change.location {
            ChangeLocation::Path { .. } => {
                Self::classify_path_change(change)
            }
            ChangeLocation::Parameter { .. } => {
                Self::classify_parameter_change(change)
            }
            ChangeLocation::RequestBody { .. } => {
                Self::classify_request_body_change(change)
            }
            ChangeLocation::Response { .. } => {
                Self::classify_response_change(change)
            }
            ChangeLocation::Schema { .. } | ChangeLocation::Component { .. } => {
                Self::classify_schema_change(change)
            }
        }
    }

    fn classify_path_change(change: &Change) -> Option<BreakingChange> {
        match change.change_type {
            ChangeType::Removed => {
                Some(BreakingChange {
                    change: change.clone(),
                    breaking_type: BreakingType::EndpointRemoved,
                    severity: Severity::High,
                    impact: "All clients calling this endpoint will break.".to_string(),
                    migration_advice: "Migrate clients to use alternative endpoints before removing. Consider deprecating first.".to_string(),
                })
            }
            _ => None,
        }
    }

    fn classify_parameter_change(change: &Change) -> Option<BreakingChange> {
        match change.change_type {
            ChangeType::Removed => {
                Some(BreakingChange {
                    change: change.clone(),
                    breaking_type: BreakingType::ParameterRemoved,
                    severity: Severity::High,
                    impact: "Clients sending this parameter will receive errors or unexpected behavior.".to_string(),
                    migration_advice: "Update clients to stop sending this parameter. Consider keeping it optional and ignoring it first.".to_string(),
                })
            }
            ChangeType::Added => {
                if change.description.contains("now required") ||
                   (change.old_value.as_deref() == Some("not required") && 
                    change.new_value.as_deref() == Some("required")) {
                    Some(BreakingChange {
                        change: change.clone(),
                        breaking_type: BreakingType::ParameterRequiredAdded,
                        severity: Severity::High,
                        impact: "Clients not sending this parameter will receive validation errors.".to_string(),
                        migration_advice: "Make the parameter optional with a default value, or update all clients to send it.".to_string(),
                    })
                } else if change.path.contains(".enum") {
                    Some(BreakingChange {
                        change: change.clone(),
                        breaking_type: BreakingType::EnumConstraintAdded,
                        severity: Severity::High,
                        impact: "Clients sending values not in the enum will receive validation errors (400 Bad Request).".to_string(),
                        migration_advice: "Keep the field as a free-form string, or update all clients to only send allowed enum values.".to_string(),
                    })
                } else {
                    None
                }
            }
            ChangeType::Modified => {
                if change.path.ends_with(".type") {
                    if change.old_value != change.new_value {
                        Some(BreakingChange {
                            change: change.clone(),
                            breaking_type: BreakingType::ParameterTypeChanged,
                            severity: Severity::High,
                            impact: "Clients sending values of the old type will receive validation errors.".to_string(),
                            migration_advice: "Consider adding a new parameter with the correct type and deprecating the old one. Update clients accordingly.".to_string(),
                        })
                    } else {
                        None
                    }
                } else if change.path.ends_with(".required") {
                    if (change.old_value.as_deref() == Some("Some(false)") && 
                       change.new_value.as_deref() == Some("Some(true)")) ||
                       (change.old_value.as_deref() == Some("not required") && 
                       change.new_value.as_deref() == Some("required")) ||
                       change.description.contains("now required") {
                        Some(BreakingChange {
                            change: change.clone(),
                            breaking_type: BreakingType::ParameterRequiredAdded,
                            severity: Severity::High,
                            impact: "Clients not sending this parameter will receive validation errors.".to_string(),
                            migration_advice: "Make the parameter optional with a default value, or update all clients to send it.".to_string(),
                        })
                    } else {
                        None
                    }
                } else if change.path.ends_with(".nullable") {
                    if change.description.contains("true") && change.description.contains("false") {
                        Some(BreakingChange {
                            change: change.clone(),
                            breaking_type: BreakingType::NullableChangedToFalse,
                            severity: Severity::High,
                            impact: "Clients sending null values will receive validation errors.".to_string(),
                            migration_advice: "Keep nullable as true, or update all clients to always send a value.".to_string(),
                        })
                    } else {
                        None
                    }
                } else if change.path.ends_with(".format") {
                    Some(BreakingChange {
                        change: change.clone(),
                        breaking_type: BreakingType::FormatChanged,
                        severity: Severity::Medium,
                        impact: "Clients may fail to parse values in the new format.".to_string(),
                        migration_advice: "Ensure backward compatibility by accepting both formats, or update all clients.".to_string(),
                    })
                } else if change.path.contains(".enum") {
                    if change.old_value.is_none() || change.old_value.as_deref() == Some("None") {
                        Some(BreakingChange {
                            change: change.clone(),
                            breaking_type: BreakingType::EnumConstraintAdded,
                            severity: Severity::High,
                            impact: "Clients sending values not in the enum will receive validation errors (400 Bad Request).".to_string(),
                            migration_advice: "Keep the field as a free-form string, or update all clients to only send allowed enum values.".to_string(),
                        })
                    } else {
                        Some(BreakingChange {
                            change: change.clone(),
                            breaking_type: BreakingType::EnumValuesReduced,
                            severity: Severity::High,
                            impact: "Clients sending values that are no longer in the enum will fail validation.".to_string(),
                            migration_advice: "Add new values instead of removing existing ones. If removal is necessary, update all clients first.".to_string(),
                        })
                    }
                } else {
                    None
                }
            }
        }
    }

    fn classify_request_body_change(change: &Change) -> Option<BreakingChange> {
        match change.change_type {
            ChangeType::Added => {
                let required = change.description.to_lowercase().contains("required");
                let severity = if required { Severity::High } else { Severity::Medium };
                let impact = if required {
                    "Clients not sending the request body will receive validation errors.".to_string()
                } else {
                    "Clients may need to send the request body for full functionality.".to_string()
                };
                Some(BreakingChange {
                    change: change.clone(),
                    breaking_type: BreakingType::RequestBodyAdded,
                    severity,
                    impact,
                    migration_advice: "Make the request body optional, or update all clients to send it.".to_string(),
                })
            }
            ChangeType::Removed => {
                Some(BreakingChange {
                    change: change.clone(),
                    breaking_type: BreakingType::PropertyRemoved,
                    severity: Severity::Medium,
                    impact: "Clients sending the request body will have it ignored.".to_string(),
                    migration_advice: "Update clients to stop sending the request body.".to_string(),
                })
            }
            ChangeType::Modified => {
                if change.path.ends_with(".required") {
                    if change.old_value.as_deref() == Some("Some(false)") && 
                       change.new_value.as_deref() == Some("Some(true)") {
                        Some(BreakingChange {
                            change: change.clone(),
                            breaking_type: BreakingType::RequestBodyRequired,
                            severity: Severity::High,
                            impact: "Clients not sending the request body will receive validation errors.".to_string(),
                            migration_advice: "Keep the request body optional, or update all clients to send it.".to_string(),
                        })
                    } else {
                        None
                    }
                } else if change.path.ends_with(".type") {
                    Some(BreakingChange {
                        change: change.clone(),
                        breaking_type: BreakingType::PropertyTypeChanged,
                        severity: Severity::High,
                        impact: "Clients sending values of the old type will receive validation errors.".to_string(),
                        migration_advice: "Consider supporting both types during a transition period.".to_string(),
                    })
                } else if change.path.contains(".nullable") {
                    if change.description.contains("true") && change.description.contains("false") {
                        Some(BreakingChange {
                            change: change.clone(),
                            breaking_type: BreakingType::NullableChangedToFalse,
                            severity: Severity::High,
                            impact: "Clients sending null values will receive validation errors.".to_string(),
                            migration_advice: "Keep nullable as true, or update all clients to always send a value.".to_string(),
                        })
                    } else {
                        None
                    }
                } else {
                    None
                }
            }
        }
    }

    fn classify_response_change(change: &Change) -> Option<BreakingChange> {
        match change.change_type {
            ChangeType::Removed => {
                Some(BreakingChange {
                    change: change.clone(),
                    breaking_type: BreakingType::ResponseRemoved,
                    severity: Severity::Medium,
                    impact: "Clients expecting this response status may fail.".to_string(),
                    migration_advice: "Update clients to handle the new response status codes.".to_string(),
                })
            }
            ChangeType::Modified => {
                if change.path.ends_with(".type") {
                    Some(BreakingChange {
                        change: change.clone(),
                        breaking_type: BreakingType::ResponseTypeChanged,
                        severity: Severity::High,
                        impact: "Clients parsing the old type will fail to parse the new type.".to_string(),
                        migration_advice: "Consider versioning the response, or update all clients to handle the new type.".to_string(),
                    })
                } else if change.path.contains(".properties") && change.description.contains("removed") {
                    Some(BreakingChange {
                        change: change.clone(),
                        breaking_type: BreakingType::PropertyRemoved,
                        severity: Severity::High,
                        impact: "Clients expecting this property will receive null or fail to parse.".to_string(),
                        migration_advice: "Keep the property (even if always null) during a transition period. Update clients.".to_string(),
                    })
                } else if change.path.ends_with(".nullable") {
                    if change.description.contains("true") && change.description.contains("false") {
                        Some(BreakingChange {
                            change: change.clone(),
                            breaking_type: BreakingType::NullableChangedToFalse,
                            severity: Severity::Medium,
                            impact: "Clients handling null values may fail.".to_string(),
                            migration_advice: "Keep nullable as true, or update all clients.".to_string(),
                        })
                    } else {
                        None
                    }
                } else if change.path.ends_with(".format") {
                    Some(BreakingChange {
                        change: change.clone(),
                        breaking_type: BreakingType::FormatChanged,
                        severity: Severity::Medium,
                        impact: "Clients may fail to parse values in the new format.".to_string(),
                        migration_advice: "Ensure backward compatibility by accepting both formats, or update all clients.".to_string(),
                    })
                } else {
                    None
                }
            }
            _ => None,
        }
    }

    fn classify_schema_change(change: &Change) -> Option<BreakingChange> {
        match change.change_type {
            ChangeType::Removed => {
                if change.description.contains("Property") || change.path.contains(".properties.") {
                    Some(BreakingChange {
                        change: change.clone(),
                        breaking_type: BreakingType::PropertyRemoved,
                        severity: Severity::High,
                        impact: "Clients expecting this property will receive null or fail to parse.".to_string(),
                        migration_advice: "Keep the property (even if always null) during a transition period. Update clients.".to_string(),
                    })
                } else {
                    Some(BreakingChange {
                        change: change.clone(),
                        breaking_type: BreakingType::SchemaRemoved,
                        severity: Severity::High,
                        impact: "All clients referencing this schema will break.".to_string(),
                        migration_advice: "Migrate all clients to use alternative schemas before removing.".to_string(),
                    })
                }
            }
            ChangeType::Added => {
                if change.path.contains(".enum") {
                    Some(BreakingChange {
                        change: change.clone(),
                        breaking_type: BreakingType::EnumConstraintAdded,
                        severity: Severity::High,
                        impact: "Clients sending values not in the enum will receive validation errors (400 Bad Request).".to_string(),
                        migration_advice: "Keep the field as a free-form string, or update all clients to only send allowed enum values.".to_string(),
                    })
                } else {
                    None
                }
            }
            ChangeType::Modified => {
                if change.path.ends_with(".type") {
                    if change.old_value != change.new_value {
                        Some(BreakingChange {
                            change: change.clone(),
                            breaking_type: BreakingType::PropertyTypeChanged,
                            severity: Severity::High,
                            impact: "Clients parsing the old type will fail to parse the new type.".to_string(),
                            migration_advice: "Consider creating a new schema with the correct type and deprecating the old one.".to_string(),
                        })
                    } else {
                        None
                    }
                } else if change.path.contains(".properties") && change.description.contains("removed") {
                    Some(BreakingChange {
                        change: change.clone(),
                        breaking_type: BreakingType::PropertyRemoved,
                        severity: Severity::High,
                        impact: "Clients expecting this property will receive null or fail to parse.".to_string(),
                        migration_advice: "Keep the property (even if always null) during a transition period. Update clients.".to_string(),
                    })
                } else if change.path.contains(".required") && change.description.contains("now required") {
                    Some(BreakingChange {
                        change: change.clone(),
                        breaking_type: BreakingType::PropertyRequiredAdded,
                        severity: Severity::High,
                        impact: "Clients not sending this property will receive validation errors.".to_string(),
                        migration_advice: "Make the property optional with a default value, or update all clients to send it.".to_string(),
                    })
                } else if change.path.ends_with(".nullable") {
                    if change.description.contains("true") && change.description.contains("false") {
                        Some(BreakingChange {
                            change: change.clone(),
                            breaking_type: BreakingType::NullableChangedToFalse,
                            severity: Severity::High,
                            impact: "Clients sending null values will receive validation errors.".to_string(),
                            migration_advice: "Keep nullable as true, or update all clients to always send a value.".to_string(),
                        })
                    } else {
                        None
                    }
                } else if change.path.ends_with(".format") {
                    Some(BreakingChange {
                        change: change.clone(),
                        breaking_type: BreakingType::FormatChanged,
                        severity: Severity::Medium,
                        impact: "Clients may fail to parse values in the new format.".to_string(),
                        migration_advice: "Ensure backward compatibility by accepting both formats, or update all clients.".to_string(),
                    })
                } else if change.path.contains(".enum") {
                    if change.old_value.is_none() || change.old_value.as_deref() == Some("None") {
                        Some(BreakingChange {
                            change: change.clone(),
                            breaking_type: BreakingType::EnumConstraintAdded,
                            severity: Severity::High,
                            impact: "Clients sending values not in the enum will receive validation errors (400 Bad Request).".to_string(),
                            migration_advice: "Keep the field as a free-form string, or update all clients to only send allowed enum values.".to_string(),
                        })
                    } else {
                        Some(BreakingChange {
                            change: change.clone(),
                            breaking_type: BreakingType::EnumValuesReduced,
                            severity: Severity::High,
                            impact: "Clients sending values that are no longer in the enum will fail validation.".to_string(),
                            migration_advice: "Add new values instead of removing existing ones. If removal is necessary, update all clients first.".to_string(),
                        })
                    }
                } else if change.path.ends_with(".minimum") {
                    if let (Some(old), Some(new)) = (&change.old_value, &change.new_value) {
                        if let (Ok(old_val), Ok(new_val)) = (
                            old.trim_matches(|c: char| !c.is_ascii_digit() && c != '.' && c != '-').parse::<f64>(),
                            new.trim_matches(|c: char| !c.is_ascii_digit() && c != '.' && c != '-').parse::<f64>()
                        ) {
                            if new_val > old_val {
                                return Some(BreakingChange {
                                    change: change.clone(),
                                    breaking_type: BreakingType::ConstraintTightened,
                                    severity: Severity::High,
                                    impact: "Clients sending values below the new minimum will fail validation.".to_string(),
                                    migration_advice: "Keep the original minimum or increase it gradually. Update clients.".to_string(),
                                });
                            }
                        }
                    }
                    None
                } else if change.path.ends_with(".maximum") {
                    if let (Some(old), Some(new)) = (&change.old_value, &change.new_value) {
                        if let (Ok(old_val), Ok(new_val)) = (
                            old.trim_matches(|c: char| !c.is_ascii_digit() && c != '.' && c != '-').parse::<f64>(),
                            new.trim_matches(|c: char| !c.is_ascii_digit() && c != '.' && c != '-').parse::<f64>()
                        ) {
                            if new_val < old_val {
                                return Some(BreakingChange {
                                    change: change.clone(),
                                    breaking_type: BreakingType::ConstraintTightened,
                                    severity: Severity::High,
                                    impact: "Clients sending values above the new maximum will fail validation.".to_string(),
                                    migration_advice: "Keep the original maximum or decrease it gradually. Update clients.".to_string(),
                                });
                            }
                        }
                    }
                    None
                } else {
                    None
                }
            }
        }
    }

    pub fn get_unique_breaking_types(changes: &[BreakingChange]) -> Vec<BreakingType> {
        let mut unique: HashSet<BreakingType> = HashSet::new();
        for change in changes {
            unique.insert(change.breaking_type.clone());
        }
        let mut result: Vec<BreakingType> = unique.into_iter().collect();
        result.sort();
        result
    }

    pub fn get_breaking_count_by_severity(changes: &[BreakingChange]) -> (usize, usize, usize) {
        let mut high = 0;
        let mut medium = 0;
        let mut low = 0;
        for change in changes {
            match change.severity {
                Severity::High => high += 1,
                Severity::Medium => medium += 1,
                Severity::Low => low += 1,
            }
        }
        (high, medium, low)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diff::{Change, ChangeType, ChangeLocation, DiffResult};

    fn create_test_change(
        location: ChangeLocation,
        change_type: ChangeType,
        description: &str,
        path: &str,
        old_value: Option<&str>,
        new_value: Option<&str>,
    ) -> Change {
        Change {
            path: path.to_string(),
            change_type,
            old_value: old_value.map(|s| s.to_string()),
            new_value: new_value.map(|s| s.to_string()),
            description: description.to_string(),
            location,
        }
    }

    #[test]
    fn test_detect_removed_endpoint() {
        let change = create_test_change(
            ChangeLocation::Path {
                path: "/users".to_string(),
                method: Some("get".to_string()),
            },
            ChangeType::Removed,
            "Endpoint GET /users has been removed",
            "/users.get",
            Some("GET /users"),
            None,
        );

        let diff = DiffResult {
            old_version: "1.0.0".to_string(),
            new_version: "2.0.0".to_string(),
            changes: vec![change],
        };

        let breaking = BreakingChangeDetector::detect(&diff);
        assert_eq!(breaking.len(), 1);
        assert_eq!(breaking[0].breaking_type, BreakingType::EndpointRemoved);
        assert_eq!(breaking[0].severity, Severity::High);
    }

    #[test]
    fn test_detect_new_required_parameter() {
        let change = create_test_change(
            ChangeLocation::Parameter {
                path: "/users".to_string(),
                method: "get".to_string(),
                param_name: "limit".to_string(),
                in_param: "query".to_string(),
            },
            ChangeType::Modified,
            "Property 'limit' is now required",
            "/users.get.param.limit.required",
            Some("not required"),
            Some("required"),
        );

        let diff = DiffResult {
            old_version: "1.0.0".to_string(),
            new_version: "2.0.0".to_string(),
            changes: vec![change],
        };

        let breaking = BreakingChangeDetector::detect(&diff);
        assert_eq!(breaking.len(), 1);
        assert_eq!(breaking[0].breaking_type, BreakingType::ParameterRequiredAdded);
    }

    #[test]
    fn test_detect_type_change() {
        let change = create_test_change(
            ChangeLocation::Schema {
                schema_name: "User".to_string(),
                field: Some("id".to_string()),
            },
            ChangeType::Modified,
            "Type changed from Some(\"string\") to Some(\"integer\")",
            "components.schemas.User.properties.id.type",
            Some("string"),
            Some("integer"),
        );

        let diff = DiffResult {
            old_version: "1.0.0".to_string(),
            new_version: "2.0.0".to_string(),
            changes: vec![change],
        };

        let breaking = BreakingChangeDetector::detect(&diff);
        assert_eq!(breaking.len(), 1);
        assert_eq!(breaking[0].breaking_type, BreakingType::PropertyTypeChanged);
    }

    #[test]
    fn test_detect_removed_property() {
        let change = create_test_change(
            ChangeLocation::Schema {
                schema_name: "User".to_string(),
                field: Some("email".to_string()),
            },
            ChangeType::Removed,
            "Property 'email' has been removed",
            "components.schemas.User.properties.email",
            Some("email"),
            None,
        );

        let diff = DiffResult {
            old_version: "1.0.0".to_string(),
            new_version: "2.0.0".to_string(),
            changes: vec![change],
        };

        let breaking = BreakingChangeDetector::detect(&diff);
        assert_eq!(breaking.len(), 1);
        assert_eq!(breaking[0].breaking_type, BreakingType::PropertyRemoved);
    }

    #[test]
    fn test_non_breaking_added_endpoint() {
        let change = create_test_change(
            ChangeLocation::Path {
                path: "/new-endpoint".to_string(),
                method: Some("get".to_string()),
            },
            ChangeType::Added,
            "Endpoint GET /new-endpoint has been added",
            "/new-endpoint.get",
            None,
            Some("GET /new-endpoint"),
        );

        let diff = DiffResult {
            old_version: "1.0.0".to_string(),
            new_version: "2.0.0".to_string(),
            changes: vec![change],
        };

        let breaking = BreakingChangeDetector::detect(&diff);
        assert_eq!(breaking.len(), 0);
    }

    #[test]
    fn test_non_breaking_optional_parameter() {
        let change = create_test_change(
            ChangeLocation::Parameter {
                path: "/users".to_string(),
                method: "get".to_string(),
                param_name: "filter".to_string(),
                in_param: "query".to_string(),
            },
            ChangeType::Added,
            "Parameter 'filter' (in query) has been added to GET /users",
            "/users.get.param.filter",
            None,
            Some("filter (query)"),
        );

        let diff = DiffResult {
            old_version: "1.0.0".to_string(),
            new_version: "2.0.0".to_string(),
            changes: vec![change],
        };

        let breaking = BreakingChangeDetector::detect(&diff);
        assert_eq!(breaking.len(), 0);
    }

    #[test]
    fn test_severity_count() {
        let changes = vec![
            BreakingChange {
                change: create_test_change(
                    ChangeLocation::Path { path: "/a".to_string(), method: Some("get".to_string()) },
                    ChangeType::Removed, "removed", "/a.get", None, None,
                ),
                breaking_type: BreakingType::EndpointRemoved,
                severity: Severity::High,
                impact: "".to_string(),
                migration_advice: "".to_string(),
            },
            BreakingChange {
                change: create_test_change(
                    ChangeLocation::Response { path: "/b".to_string(), method: "get".to_string(), status: "200".to_string() },
                    ChangeType::Removed, "removed", "/b.get.responses.200", None, None,
                ),
                breaking_type: BreakingType::ResponseRemoved,
                severity: Severity::Medium,
                impact: "".to_string(),
                migration_advice: "".to_string(),
            },
        ];

        let (high, medium, low) = BreakingChangeDetector::get_breaking_count_by_severity(&changes);
        assert_eq!(high, 1);
        assert_eq!(medium, 1);
        assert_eq!(low, 0);
    }

    #[test]
    fn test_detect_minimum_increase() {
        let change = create_test_change(
            ChangeLocation::Schema {
                schema_name: "User".to_string(),
                field: Some("age".to_string()),
            },
            ChangeType::Modified,
            "Minimum value has changed",
            "components.schemas.User.properties.age.minimum",
            Some("Some(0.0)"),
            Some("Some(18.0)"),
        );

        let diff = DiffResult {
            old_version: "1.0.0".to_string(),
            new_version: "2.0.0".to_string(),
            changes: vec![change],
        };

        let breaking = BreakingChangeDetector::detect(&diff);
        assert_eq!(breaking.len(), 1);
        assert_eq!(breaking[0].breaking_type, BreakingType::ConstraintTightened);
    }

    #[test]
    fn test_detect_nullable_to_false() {
        let change = create_test_change(
            ChangeLocation::Schema {
                schema_name: "User".to_string(),
                field: Some("email".to_string()),
            },
            ChangeType::Modified,
            "Nullable changed from Some(true) to Some(false)",
            "components.schemas.User.properties.email.nullable",
            Some("Some(true)"),
            Some("Some(false)"),
        );

        let diff = DiffResult {
            old_version: "1.0.0".to_string(),
            new_version: "2.0.0".to_string(),
            changes: vec![change],
        };

        let breaking = BreakingChangeDetector::detect(&diff);
        assert_eq!(breaking.len(), 1);
        assert_eq!(breaking[0].breaking_type, BreakingType::NullableChangedToFalse);
    }

    #[test]
    fn test_detect_parameter_enum_constraint_added() {
        let change = create_test_change(
            ChangeLocation::Parameter {
                path: "/users".to_string(),
                method: "get".to_string(),
                param_name: "status".to_string(),
                in_param: "query".to_string(),
            },
            ChangeType::Added,
            "Enum values have been added",
            "/users.get.param.status.enum",
            None,
            Some(r#"["active", "inactive"]"#),
        );

        let diff = DiffResult {
            old_version: "1.0.0".to_string(),
            new_version: "2.0.0".to_string(),
            changes: vec![change],
        };

        let breaking = BreakingChangeDetector::detect(&diff);
        assert_eq!(breaking.len(), 1);
        assert_eq!(breaking[0].breaking_type, BreakingType::EnumConstraintAdded);
        assert_eq!(breaking[0].severity, Severity::High);
        assert!(breaking[0].impact.contains("400 Bad Request"));
    }

    #[test]
    fn test_detect_property_enum_constraint_added() {
        let change = create_test_change(
            ChangeLocation::Schema {
                schema_name: "User".to_string(),
                field: Some("role".to_string()),
            },
            ChangeType::Added,
            "Enum values have been added",
            "components.schemas.User.properties.role.enum",
            None,
            Some(r#"["user", "admin"]"#),
        );

        let diff = DiffResult {
            old_version: "1.0.0".to_string(),
            new_version: "2.0.0".to_string(),
            changes: vec![change],
        };

        let breaking = BreakingChangeDetector::detect(&diff);
        assert_eq!(breaking.len(), 1);
        assert_eq!(breaking[0].breaking_type, BreakingType::EnumConstraintAdded);
        assert_eq!(breaking[0].severity, Severity::High);
        assert!(breaking[0].migration_advice.contains("free-form string"));
    }

    #[test]
    fn test_detect_string_to_enum_with_type_unchanged() {
        let type_change = create_test_change(
            ChangeLocation::Schema {
                schema_name: "User".to_string(),
                field: Some("status".to_string()),
            },
            ChangeType::Modified,
            "Type remains string",
            "components.schemas.User.properties.status.type",
            Some("string"),
            Some("string"),
        );

        let enum_added = create_test_change(
            ChangeLocation::Schema {
                schema_name: "User".to_string(),
                field: Some("status".to_string()),
            },
            ChangeType::Added,
            "Enum constraint added",
            "components.schemas.User.properties.status.enum",
            None,
            Some(r#"["pending", "approved", "rejected"]"#),
        );

        let diff = DiffResult {
            old_version: "1.0.0".to_string(),
            new_version: "2.0.0".to_string(),
            changes: vec![type_change, enum_added],
        };

        let breaking = BreakingChangeDetector::detect(&diff);
        assert_eq!(breaking.len(), 1);
        assert_eq!(breaking[0].breaking_type, BreakingType::EnumConstraintAdded);
    }
}
