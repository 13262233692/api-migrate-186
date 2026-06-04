use crate::parser::{OpenApiSpec, Operation, Parameter, Schema, Response, RequestBody};
use std::collections::HashMap;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum ChangeType {
    Added,
    Removed,
    Modified,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Change {
    pub path: String,
    pub change_type: ChangeType,
    pub old_value: Option<String>,
    pub new_value: Option<String>,
    pub description: String,
    pub location: ChangeLocation,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum ChangeLocation {
    Path { path: String, method: Option<String> },
    Parameter { path: String, method: String, param_name: String, in_param: String },
    RequestBody { path: String, method: String, media_type: Option<String> },
    Response { path: String, method: String, status: String },
    Schema { schema_name: String, field: Option<String> },
    Component { component_type: String, name: String },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct DiffResult {
    pub old_version: String,
    pub new_version: String,
    pub changes: Vec<Change>,
}

pub struct DiffDetector;

impl DiffDetector {
    pub fn compare(old_spec: &OpenApiSpec, new_spec: &OpenApiSpec) -> DiffResult {
        let mut changes = Vec::new();

        Self::compare_paths(old_spec, new_spec, &mut changes);
        Self::compare_components(old_spec, new_spec, &mut changes);

        DiffResult {
            old_version: old_spec.info.version.clone(),
            new_version: new_spec.info.version.clone(),
            changes,
        }
    }

    fn compare_paths(old_spec: &OpenApiSpec, new_spec: &OpenApiSpec, changes: &mut Vec<Change>) {
        let old_paths: Vec<&String> = old_spec.paths.keys().collect();
        let new_paths: Vec<&String> = new_spec.paths.keys().collect();

        for path in old_paths.iter() {
            if !new_spec.paths.contains_key(*path) {
                let old_path_item = old_spec.paths.get(*path).unwrap();
                for (method, _) in &old_path_item.operations {
                    changes.push(Change {
                        path: format!("{}.{}", path, method),
                        change_type: ChangeType::Removed,
                        old_value: Some(format!("{} {}", method.to_uppercase(), path)),
                        new_value: None,
                        description: format!("Endpoint {} {} has been removed", method.to_uppercase(), path),
                        location: ChangeLocation::Path {
                            path: (**path).clone(),
                            method: Some(method.clone()),
                        },
                    });
                }
            }
        }

        for path in new_paths.iter() {
            if !old_spec.paths.contains_key(*path) {
                let new_path_item = new_spec.paths.get(*path).unwrap();
                for (method, _) in &new_path_item.operations {
                    changes.push(Change {
                        path: format!("{}.{}", path, method),
                        change_type: ChangeType::Added,
                        old_value: None,
                        new_value: Some(format!("{} {}", method.to_uppercase(), path)),
                        description: format!("Endpoint {} {} has been added", method.to_uppercase(), path),
                        location: ChangeLocation::Path {
                            path: (**path).clone(),
                            method: Some(method.clone()),
                        },
                    });
                }
            }
        }

        for path in old_paths.iter() {
            if let Some(new_path_item) = new_spec.paths.get(*path) {
                let old_path_item = old_spec.paths.get(*path).unwrap();
                Self::compare_path_operations(
                    *path,
                    old_path_item,
                    new_path_item,
                    changes,
                );
            }
        }
    }

    fn compare_path_operations(
        path: &str,
        old_item: &crate::parser::PathItem,
        new_item: &crate::parser::PathItem,
        changes: &mut Vec<Change>,
    ) {
        let old_methods: Vec<&String> = old_item.operations.keys().collect();
        let new_methods: Vec<&String> = new_item.operations.keys().collect();

        for method in old_methods.iter() {
            if !new_item.operations.contains_key(*method) {
                changes.push(Change {
                    path: format!("{}.{}", path, method),
                    change_type: ChangeType::Removed,
                    old_value: Some(format!("{} {}", method.to_uppercase(), path)),
                    new_value: None,
                    description: format!("Operation {} {} has been removed", method.to_uppercase(), path),
                    location: ChangeLocation::Path {
                        path: path.to_string(),
                        method: Some((**method).clone()),
                    },
                });
            }
        }

        for method in new_methods.iter() {
            if !old_item.operations.contains_key(*method) {
                changes.push(Change {
                    path: format!("{}.{}", path, method),
                    change_type: ChangeType::Added,
                    old_value: None,
                    new_value: Some(format!("{} {}", method.to_uppercase(), path)),
                    description: format!("Operation {} {} has been added", method.to_uppercase(), path),
                    location: ChangeLocation::Path {
                        path: path.to_string(),
                        method: Some((**method).clone()),
                    },
                });
            }
        }

        for method in old_methods.iter() {
            if let Some(new_op) = new_item.operations.get(*method) {
                let old_op = old_item.operations.get(*method).unwrap();
                Self::compare_operations(path, *method, old_op, new_op, changes);
            }
        }
    }

    fn compare_operations(
        path: &str,
        method: &str,
        old_op: &Operation,
        new_op: &Operation,
        changes: &mut Vec<Change>,
    ) {
        if old_op.deprecated != new_op.deprecated {
            changes.push(Change {
                path: format!("{}.{}.deprecated", path, method),
                change_type: ChangeType::Modified,
                old_value: Some(format!("{:?}", old_op.deprecated)),
                new_value: Some(format!("{:?}", new_op.deprecated)),
                description: format!("Deprecated status changed for {} {}", method.to_uppercase(), path),
                location: ChangeLocation::Path {
                    path: path.to_string(),
                    method: Some(method.to_string()),
                },
            });
        }

        Self::compare_parameters(path, method, &old_op.parameters, &new_op.parameters, changes);
        Self::compare_request_body(path, method, &old_op.request_body, &new_op.request_body, changes);
        Self::compare_responses(path, method, &old_op.responses, &new_op.responses, changes);
    }

    fn compare_parameters(
        path: &str,
        method: &str,
        old_params: &Option<Vec<Parameter>>,
        new_params: &Option<Vec<Parameter>>,
        changes: &mut Vec<Change>,
    ) {
        let old_params = old_params.as_deref().unwrap_or(&[]);
        let new_params = new_params.as_deref().unwrap_or(&[]);

        let old_map: HashMap<(&str, &str), &Parameter> = old_params
            .iter()
            .map(|p| ((p.name.as_str(), p.in_param.as_str()), p))
            .collect();
        let new_map: HashMap<(&str, &str), &Parameter> = new_params
            .iter()
            .map(|p| ((p.name.as_str(), p.in_param.as_str()), p))
            .collect();

        for ((name, in_param), _param) in &old_map {
            if !new_map.contains_key(&(*name, *in_param)) {
                changes.push(Change {
                    path: format!("{}.{}.param.{}", path, method, name),
                    change_type: ChangeType::Removed,
                    old_value: Some(format!("{} ({})", name, in_param)),
                    new_value: None,
                    description: format!(
                        "Parameter '{}' (in {}) has been removed from {} {}",
                        name, in_param, method.to_uppercase(), path
                    ),
                    location: ChangeLocation::Parameter {
                        path: path.to_string(),
                        method: method.to_string(),
                        param_name: (*name).to_string(),
                        in_param: (*in_param).to_string(),
                    },
                });
            }
        }

        for ((name, in_param), _param) in &new_map {
            if !old_map.contains_key(&(*name, *in_param)) {
                changes.push(Change {
                    path: format!("{}.{}.param.{}", path, method, name),
                    change_type: ChangeType::Added,
                    old_value: None,
                    new_value: Some(format!("{} ({})", name, in_param)),
                    description: format!(
                        "Parameter '{}' (in {}) has been added to {} {}",
                        name, in_param, method.to_uppercase(), path
                    ),
                    location: ChangeLocation::Parameter {
                        path: path.to_string(),
                        method: method.to_string(),
                        param_name: (*name).to_string(),
                        in_param: (*in_param).to_string(),
                    },
                });
            }
        }

        for ((name, in_param), old_param) in &old_map {
            if let Some(new_param) = new_map.get(&(*name, *in_param)) {
                if old_param.required != new_param.required {
                    changes.push(Change {
                        path: format!("{}.{}.param.{}.required", path, method, name),
                        change_type: ChangeType::Modified,
                        old_value: Some(format!("{:?}", old_param.required)),
                        new_value: Some(format!("{:?}", new_param.required)),
                        description: format!(
                            "Required status changed for parameter '{}' in {} {}",
                            name, method.to_uppercase(), path
                        ),
                        location: ChangeLocation::Parameter {
                            path: path.to_string(),
                            method: method.to_string(),
                            param_name: (*name).to_string(),
                            in_param: (*in_param).to_string(),
                        },
                    });
                }

                Self::compare_schemas(
                    format!("{}.{}.param.{}", path, method, name).as_str(),
                    &old_param.schema,
                    &new_param.schema,
                    changes,
                    ChangeLocation::Parameter {
                        path: path.to_string(),
                        method: method.to_string(),
                        param_name: (*name).to_string(),
                        in_param: (*in_param).to_string(),
                    },
                );
            }
        }
    }

    fn compare_request_body(
        path: &str,
        method: &str,
        old_rb: &Option<RequestBody>,
        new_rb: &Option<RequestBody>,
        changes: &mut Vec<Change>,
    ) {
        match (old_rb, new_rb) {
            (None, Some(_)) => {
                changes.push(Change {
                    path: format!("{}.{}.requestBody", path, method),
                    change_type: ChangeType::Added,
                    old_value: None,
                    new_value: Some("Request body added".to_string()),
                    description: format!(
                        "Request body has been added to {} {}",
                        method.to_uppercase(), path
                    ),
                    location: ChangeLocation::RequestBody {
                        path: path.to_string(),
                        method: method.to_string(),
                        media_type: None,
                    },
                });
            }
            (Some(_), None) => {
                changes.push(Change {
                    path: format!("{}.{}.requestBody", path, method),
                    change_type: ChangeType::Removed,
                    old_value: Some("Request body removed".to_string()),
                    new_value: None,
                    description: format!(
                        "Request body has been removed from {} {}",
                        method.to_uppercase(), path
                    ),
                    location: ChangeLocation::RequestBody {
                        path: path.to_string(),
                        method: method.to_string(),
                        media_type: None,
                    },
                });
            }
            (Some(old), Some(new)) => {
                if old.required != new.required {
                    changes.push(Change {
                        path: format!("{}.{}.requestBody.required", path, method),
                        change_type: ChangeType::Modified,
                        old_value: Some(format!("{:?}", old.required)),
                        new_value: Some(format!("{:?}", new.required)),
                        description: format!(
                            "Request body required status changed for {} {}",
                            method.to_uppercase(), path
                        ),
                        location: ChangeLocation::RequestBody {
                            path: path.to_string(),
                            method: method.to_string(),
                            media_type: None,
                        },
                    });
                }

                for (media_type, old_mt) in &old.content {
                    if let Some(new_mt) = new.content.get(media_type) {
                        Self::compare_schemas(
                            format!("{}.{}.requestBody.{}", path, method, media_type).as_str(),
                            &old_mt.schema,
                            &new_mt.schema,
                            changes,
                            ChangeLocation::RequestBody {
                                path: path.to_string(),
                                method: method.to_string(),
                                media_type: Some(media_type.clone()),
                            },
                        );
                    }
                }
            }
            _ => {}
        }
    }

    fn compare_responses(
        path: &str,
        method: &str,
        old_resp: &HashMap<String, Response>,
        new_resp: &HashMap<String, Response>,
        changes: &mut Vec<Change>,
    ) {
        for status in old_resp.keys() {
            if !new_resp.contains_key(status) {
                changes.push(Change {
                    path: format!("{}.{}.responses.{}", path, method, status),
                    change_type: ChangeType::Removed,
                    old_value: Some(status.clone()),
                    new_value: None,
                    description: format!(
                        "Response status {} has been removed from {} {}",
                        status, method.to_uppercase(), path
                    ),
                    location: ChangeLocation::Response {
                        path: path.to_string(),
                        method: method.to_string(),
                        status: status.clone(),
                    },
                });
            }
        }

        for status in new_resp.keys() {
            if !old_resp.contains_key(status) {
                changes.push(Change {
                    path: format!("{}.{}.responses.{}", path, method, status),
                    change_type: ChangeType::Added,
                    old_value: None,
                    new_value: Some(status.clone()),
                    description: format!(
                        "Response status {} has been added to {} {}",
                        status, method.to_uppercase(), path
                    ),
                    location: ChangeLocation::Response {
                        path: path.to_string(),
                        method: method.to_string(),
                        status: status.clone(),
                    },
                });
            }
        }

        for status in old_resp.keys() {
            if let Some(new_r) = new_resp.get(status) {
                let old_r = old_resp.get(status).unwrap();
                if let (Some(old_content), Some(new_content)) = (&old_r.content, &new_r.content) {
                    for (media_type, old_mt) in old_content {
                        if let Some(new_mt) = new_content.get(media_type) {
                            Self::compare_schemas(
                                format!("{}.{}.responses.{}.{}", path, method, status, media_type).as_str(),
                                &old_mt.schema,
                                &new_mt.schema,
                                changes,
                                ChangeLocation::Response {
                                    path: path.to_string(),
                                    method: method.to_string(),
                                    status: status.clone(),
                                },
                            );
                        }
                    }
                }
            }
        }
    }

    fn compare_schemas(
        path_prefix: &str,
        old_schema: &Option<Schema>,
        new_schema: &Option<Schema>,
        changes: &mut Vec<Change>,
        location: ChangeLocation,
    ) {
        match (old_schema, new_schema) {
            (Some(old), Some(new)) => {
                if old.type_value != new.type_value {
                    changes.push(Change {
                        path: format!("{}.type", path_prefix),
                        change_type: ChangeType::Modified,
                        old_value: old.type_value.clone(),
                        new_value: new.type_value.clone(),
                        description: format!(
                            "Type changed from {:?} to {:?}",
                            old.type_value, new.type_value
                        ),
                        location: location.clone(),
                    });
                }

                if old.format != new.format {
                    changes.push(Change {
                        path: format!("{}.format", path_prefix),
                        change_type: ChangeType::Modified,
                        old_value: old.format.clone(),
                        new_value: new.format.clone(),
                        description: format!(
                            "Format changed from {:?} to {:?}",
                            old.format, new.format
                        ),
                        location: location.clone(),
                    });
                }

                if old.nullable != new.nullable {
                    changes.push(Change {
                        path: format!("{}.nullable", path_prefix),
                        change_type: ChangeType::Modified,
                        old_value: Some(format!("{:?}", old.nullable)),
                        new_value: Some(format!("{:?}", new.nullable)),
                        description: format!(
                            "Nullable changed from {:?} to {:?}",
                            old.nullable, new.nullable
                        ),
                        location: location.clone(),
                    });
                }

                let empty_props = HashMap::new();
                let old_props = old.properties.as_ref().unwrap_or(&empty_props);
                let new_props = new.properties.as_ref().unwrap_or(&empty_props);

                for prop_name in old_props.keys() {
                    if !new_props.contains_key(prop_name) {
                        changes.push(Change {
                            path: format!("{}.properties.{}", path_prefix, prop_name),
                            change_type: ChangeType::Removed,
                            old_value: Some(prop_name.clone()),
                            new_value: None,
                            description: format!("Property '{}' has been removed", prop_name),
                            location: location.clone(),
                        });
                    }
                }

                for prop_name in new_props.keys() {
                    if !old_props.contains_key(prop_name) {
                        changes.push(Change {
                            path: format!("{}.properties.{}", path_prefix, prop_name),
                            change_type: ChangeType::Added,
                            old_value: None,
                            new_value: Some(prop_name.clone()),
                            description: format!("Property '{}' has been added", prop_name),
                            location: location.clone(),
                        });
                    }
                }

                for prop_name in old_props.keys() {
                    if let Some(new_prop) = new_props.get(prop_name) {
                        let old_prop = old_props.get(prop_name).unwrap();
                        Self::compare_schemas(
                            format!("{}.properties.{}", path_prefix, prop_name).as_str(),
                            &Some(old_prop.clone()),
                            &Some(new_prop.clone()),
                            changes,
                            location.clone(),
                        );
                    }
                }

                let old_required = old.required.as_deref().unwrap_or(&[]);
                let new_required = new.required.as_deref().unwrap_or(&[]);

                for req in old_required {
                    if !new_required.contains(req) {
                        changes.push(Change {
                            path: format!("{}.required.{}", path_prefix, req),
                            change_type: ChangeType::Modified,
                            old_value: Some("required".to_string()),
                            new_value: Some("not required".to_string()),
                            description: format!("Property '{}' is no longer required", req),
                            location: location.clone(),
                        });
                    }
                }

                for req in new_required {
                    if !old_required.contains(req) {
                        changes.push(Change {
                            path: format!("{}.required.{}", path_prefix, req),
                            change_type: ChangeType::Modified,
                            old_value: Some("not required".to_string()),
                            new_value: Some("required".to_string()),
                            description: format!("Property '{}' is now required", req),
                            location: location.clone(),
                        });
                    }
                }

                if let (Some(old_items), Some(new_items)) = (&old.items, &new.items) {
                    Self::compare_schemas(
                        format!("{}.items", path_prefix).as_str(),
                        &Some(*old_items.clone()),
                        &Some(*new_items.clone()),
                        changes,
                        location.clone(),
                    );
                }

                if old.enum_values != new.enum_values {
                    changes.push(Change {
                        path: format!("{}.enum", path_prefix),
                        change_type: ChangeType::Modified,
                        old_value: Some(format!("{:?}", old.enum_values)),
                        new_value: Some(format!("{:?}", new.enum_values)),
                        description: "Enum values have changed".to_string(),
                        location: location.clone(),
                    });
                }

                if old.minimum != new.minimum {
                    changes.push(Change {
                        path: format!("{}.minimum", path_prefix),
                        change_type: ChangeType::Modified,
                        old_value: Some(format!("{:?}", old.minimum)),
                        new_value: Some(format!("{:?}", new.minimum)),
                        description: "Minimum value has changed".to_string(),
                        location: location.clone(),
                    });
                }

                if old.maximum != new.maximum {
                    changes.push(Change {
                        path: format!("{}.maximum", path_prefix),
                        change_type: ChangeType::Modified,
                        old_value: Some(format!("{:?}", old.maximum)),
                        new_value: Some(format!("{:?}", new.maximum)),
                        description: "Maximum value has changed".to_string(),
                        location: location.clone(),
                    });
                }
            }
            _ => {}
        }
    }

    fn compare_components(old_spec: &OpenApiSpec, new_spec: &OpenApiSpec, changes: &mut Vec<Change>) {
        if let (Some(old_comp), Some(new_comp)) = (&old_spec.components, &new_spec.components) {
            let empty_schemas = HashMap::new();
            Self::compare_component_schemas(
                old_comp.schemas.as_ref().unwrap_or(&empty_schemas),
                new_comp.schemas.as_ref().unwrap_or(&empty_schemas),
                changes,
            );
        }
    }

    fn compare_component_schemas(
        old_schemas: &HashMap<String, Schema>,
        new_schemas: &HashMap<String, Schema>,
        changes: &mut Vec<Change>,
    ) {
        for name in old_schemas.keys() {
            if !new_schemas.contains_key(name) {
                changes.push(Change {
                    path: format!("components.schemas.{}", name),
                    change_type: ChangeType::Removed,
                    old_value: Some(name.clone()),
                    new_value: None,
                    description: format!("Schema '{}' has been removed", name),
                    location: ChangeLocation::Component {
                        component_type: "schemas".to_string(),
                        name: name.clone(),
                    },
                });
            }
        }

        for name in new_schemas.keys() {
            if !old_schemas.contains_key(name) {
                changes.push(Change {
                    path: format!("components.schemas.{}", name),
                    change_type: ChangeType::Added,
                    old_value: None,
                    new_value: Some(name.clone()),
                    description: format!("Schema '{}' has been added", name),
                    location: ChangeLocation::Component {
                        component_type: "schemas".to_string(),
                        name: name.clone(),
                    },
                });
            }
        }

        for name in old_schemas.keys() {
            if let Some(new_schema) = new_schemas.get(name) {
                let old_schema = old_schemas.get(name).unwrap();
                Self::compare_schemas(
                    format!("components.schemas.{}", name).as_str(),
                    &Some(old_schema.clone()),
                    &Some(new_schema.clone()),
                    changes,
                    ChangeLocation::Schema {
                        schema_name: name.clone(),
                        field: None,
                    },
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::OpenApiParser;
    use serde_json::json;

    #[test]
    fn test_detect_removed_path() {
        let old_json = json!({
            "openapi": "3.0.0",
            "info": { "title": "Test", "version": "1.0.0" },
            "paths": {
                "/users": {
                    "get": {
                        "responses": { "200": { "description": "OK" } }
                    }
                },
                "/old": {
                    "get": {
                        "responses": { "200": { "description": "OK" } }
                    }
                }
            }
        });

        let new_json = json!({
            "openapi": "3.0.0",
            "info": { "title": "Test", "version": "2.0.0" },
            "paths": {
                "/users": {
                    "get": {
                        "responses": { "200": { "description": "OK" } }
                    }
                }
            }
        });

        let old_spec = OpenApiParser::from_value(old_json).unwrap();
        let new_spec = OpenApiParser::from_value(new_json).unwrap();

        let diff = DiffDetector::compare(&old_spec, &new_spec);
        assert_eq!(diff.old_version, "1.0.0");
        assert_eq!(diff.new_version, "2.0.0");

        let removed: Vec<&Change> = diff
            .changes
            .iter()
            .filter(|c| c.change_type == ChangeType::Removed)
            .collect();
        assert_eq!(removed.len(), 1);
        assert!(removed[0].description.contains("/old"));
    }

    #[test]
    fn test_detect_added_parameter() {
        let old_json = json!({
            "openapi": "3.0.0",
            "info": { "title": "Test", "version": "1.0.0" },
            "paths": {
                "/users": {
                    "get": {
                        "responses": { "200": { "description": "OK" } }
                    }
                }
            }
        });

        let new_json = json!({
            "openapi": "3.0.0",
            "info": { "title": "Test", "version": "2.0.0" },
            "paths": {
                "/users": {
                    "get": {
                        "parameters": [
                            {
                                "name": "limit",
                                "in": "query",
                                "schema": { "type": "integer" }
                            }
                        ],
                        "responses": { "200": { "description": "OK" } }
                    }
                }
            }
        });

        let old_spec = OpenApiParser::from_value(old_json).unwrap();
        let new_spec = OpenApiParser::from_value(new_json).unwrap();

        let diff = DiffDetector::compare(&old_spec, &new_spec);
        let added: Vec<&Change> = diff
            .changes
            .iter()
            .filter(|c| c.change_type == ChangeType::Added)
            .collect();
        assert_eq!(added.len(), 1);
        assert!(added[0].description.contains("limit"));
    }

    #[test]
    fn test_detect_type_change() {
        let old_json = json!({
            "openapi": "3.0.0",
            "info": { "title": "Test", "version": "1.0.0" },
            "paths": {},
            "components": {
                "schemas": {
                    "User": {
                        "type": "object",
                        "properties": {
                            "id": { "type": "string" }
                        }
                    }
                }
            }
        });

        let new_json = json!({
            "openapi": "3.0.0",
            "info": { "title": "Test", "version": "2.0.0" },
            "paths": {},
            "components": {
                "schemas": {
                    "User": {
                        "type": "object",
                        "properties": {
                            "id": { "type": "integer" }
                        }
                    }
                }
            }
        });

        let old_spec = OpenApiParser::from_value(old_json).unwrap();
        let new_spec = OpenApiParser::from_value(new_json).unwrap();

        let diff = DiffDetector::compare(&old_spec, &new_spec);
        let modified: Vec<&Change> = diff
            .changes
            .iter()
            .filter(|c| c.change_type == ChangeType::Modified)
            .collect();
        assert!(modified.len() > 0);
        assert!(modified.iter().any(|c| c.description.contains("string") && c.description.contains("integer")));
    }

    #[test]
    fn test_detect_new_required_field() {
        let old_json = json!({
            "openapi": "3.0.0",
            "info": { "title": "Test", "version": "1.0.0" },
            "paths": {},
            "components": {
                "schemas": {
                    "User": {
                        "type": "object",
                        "required": ["id"],
                        "properties": {
                            "id": { "type": "integer" },
                            "name": { "type": "string" }
                        }
                    }
                }
            }
        });

        let new_json = json!({
            "openapi": "3.0.0",
            "info": { "title": "Test", "version": "2.0.0" },
            "paths": {},
            "components": {
                "schemas": {
                    "User": {
                        "type": "object",
                        "required": ["id", "name"],
                        "properties": {
                            "id": { "type": "integer" },
                            "name": { "type": "string" }
                        }
                    }
                }
            }
        });

        let old_spec = OpenApiParser::from_value(old_json).unwrap();
        let new_spec = OpenApiParser::from_value(new_json).unwrap();

        let diff = DiffDetector::compare(&old_spec, &new_spec);
        let required_changes: Vec<&Change> = diff
            .changes
            .iter()
            .filter(|c| c.description.contains("now required"))
            .collect();
        assert_eq!(required_changes.len(), 1);
        assert!(required_changes[0].description.contains("name"));
    }
}
