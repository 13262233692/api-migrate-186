use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::fs;
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct OpenApiSpec {
    pub openapi: String,
    pub info: Info,
    pub paths: HashMap<String, PathItem>,
    pub components: Option<Components>,
    pub servers: Option<Vec<Server>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Info {
    pub title: String,
    pub version: String,
    pub description: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Server {
    pub url: String,
    pub description: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PathItem {
    #[serde(flatten)]
    pub operations: HashMap<String, Operation>,
    pub summary: Option<String>,
    pub description: Option<String>,
    pub parameters: Option<Vec<Parameter>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Operation {
    pub summary: Option<String>,
    pub description: Option<String>,
    pub operation_id: Option<String>,
    pub tags: Option<Vec<String>>,
    pub parameters: Option<Vec<Parameter>>,
    pub request_body: Option<RequestBody>,
    pub responses: HashMap<String, Response>,
    pub deprecated: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Parameter {
    pub name: String,
    pub in_param: String,
    pub description: Option<String>,
    pub required: Option<bool>,
    pub schema: Option<Schema>,
    pub style: Option<String>,
    pub explode: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct RequestBody {
    pub description: Option<String>,
    pub content: HashMap<String, MediaType>,
    pub required: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct MediaType {
    pub schema: Option<Schema>,
    pub example: Option<Value>,
    pub examples: Option<HashMap<String, Value>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Response {
    pub description: String,
    pub content: Option<HashMap<String, MediaType>>,
    pub headers: Option<HashMap<String, Parameter>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Schema {
    #[serde(rename = "type")]
    pub type_value: Option<String>,
    pub format: Option<String>,
    pub items: Option<Box<Schema>>,
    pub properties: Option<HashMap<String, Schema>>,
    pub required: Option<Vec<String>>,
    pub reference: Option<String>,
    pub description: Option<String>,
    pub enum_values: Option<Vec<Value>>,
    pub minimum: Option<f64>,
    pub maximum: Option<f64>,
    pub min_length: Option<u64>,
    pub max_length: Option<u64>,
    pub nullable: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Components {
    pub schemas: Option<HashMap<String, Schema>>,
    pub responses: Option<HashMap<String, Response>>,
    pub parameters: Option<HashMap<String, Parameter>>,
    pub request_bodies: Option<HashMap<String, RequestBody>>,
}

pub struct OpenApiParser;

impl OpenApiParser {
    pub fn parse_file<P: AsRef<Path>>(path: P) -> Result<OpenApiSpec> {
        let path_ref = path.as_ref();
        let content = fs::read_to_string(path_ref)
            .with_context(|| format!("Failed to read file: {}", path_ref.display()))?;

        let ext = path_ref
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_lowercase();

        match ext.as_str() {
            "json" => Self::parse_json(&content),
            "yaml" | "yml" => Self::parse_yaml(&content),
            _ => {
                if let Ok(spec) = Self::parse_json(&content) {
                    Ok(spec)
                } else {
                    Self::parse_yaml(&content)
                }
            }
        }
    }

    pub fn parse_json(content: &str) -> Result<OpenApiSpec> {
        let raw: Value = serde_json::from_str(content)
            .context("Failed to parse JSON content")?;
        Self::from_value(raw)
    }

    pub fn parse_yaml(content: &str) -> Result<OpenApiSpec> {
        let raw: Value = serde_yaml::from_str(content)
            .context("Failed to parse YAML content")?;
        Self::from_value(raw)
    }

    pub(crate) fn from_value(raw: Value) -> Result<OpenApiSpec> {
        let openapi = raw
            .get("openapi")
            .and_then(|v| v.as_str())
            .unwrap_or("3.0.0")
            .to_string();

        let info = raw
            .get("info")
            .ok_or_else(|| anyhow::anyhow!("Missing 'info' field in OpenAPI spec"))?;
        let info = Info {
            title: info
                .get("title")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string(),
            version: info
                .get("version")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string(),
            description: info.get("description").and_then(|v| v.as_str().map(|s| s.to_string())),
        };

        let paths = raw
            .get("paths")
            .ok_or_else(|| anyhow::anyhow!("Missing 'paths' field in OpenAPI spec"))?;
        let paths = Self::parse_paths(paths)?;

        let components = raw.get("components").map(Self::parse_components);

        let servers = raw.get("servers").and_then(|v| {
            v.as_array().map(|arr| {
                arr.iter()
                    .map(|s| Server {
                        url: s.get("url").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                        description: s.get("description").and_then(|v| v.as_str().map(|s| s.to_string())),
                    })
                    .collect()
            })
        });

        Ok(OpenApiSpec {
            openapi,
            info,
            paths,
            components,
            servers,
        })
    }

    fn parse_paths(paths: &Value) -> Result<HashMap<String, PathItem>> {
        let mut result = HashMap::new();
        let obj = paths
            .as_object()
            .ok_or_else(|| anyhow::anyhow!("'paths' must be an object"))?;

        for (path, path_item) in obj {
            let operations = Self::parse_operations(path_item);
            let summary = path_item.get("summary").and_then(|v| v.as_str().map(|s| s.to_string()));
            let description = path_item.get("description").and_then(|v| v.as_str().map(|s| s.to_string()));
            let parameters = path_item.get("parameters").and_then(Self::parse_parameters);

            result.insert(
                path.clone(),
                PathItem {
                    operations,
                    summary,
                    description,
                    parameters,
                },
            );
        }

        Ok(result)
    }

    fn parse_operations(path_item: &Value) -> HashMap<String, Operation> {
        let mut result = HashMap::new();
        let http_methods = ["get", "put", "post", "delete", "options", "head", "patch", "trace"];

        for method in http_methods.iter() {
            if let Some(op) = path_item.get(*method) {
                let operation = Self::parse_operation(op);
                result.insert(method.to_string(), operation);
            }
        }

        result
    }

    fn parse_operation(op: &Value) -> Operation {
        Operation {
            summary: op.get("summary").and_then(|v| v.as_str().map(|s| s.to_string())),
            description: op.get("description").and_then(|v| v.as_str().map(|s| s.to_string())),
            operation_id: op.get("operationId").and_then(|v| v.as_str().map(|s| s.to_string())),
            tags: op.get("tags").and_then(|v| {
                v.as_array().map(|arr| {
                    arr.iter()
                        .filter_map(|t| t.as_str().map(|s| s.to_string()))
                        .collect()
                })
            }),
            parameters: op.get("parameters").and_then(Self::parse_parameters),
            request_body: op.get("requestBody").map(Self::parse_request_body),
            responses: Self::parse_responses(op.get("responses").unwrap_or(&Value::Object(serde_json::Map::new()))),
            deprecated: op.get("deprecated").and_then(|v| v.as_bool()),
        }
    }

    fn parse_parameters(params: &Value) -> Option<Vec<Parameter>> {
        params.as_array().map(|arr| {
            arr.iter()
                .map(|p| Parameter {
                    name: p.get("name").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                    in_param: p.get("in").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                    description: p.get("description").and_then(|v| v.as_str().map(|s| s.to_string())),
                    required: p.get("required").and_then(|v| v.as_bool()),
                    schema: p.get("schema").map(Self::parse_schema),
                    style: p.get("style").and_then(|v| v.as_str().map(|s| s.to_string())),
                    explode: p.get("explode").and_then(|v| v.as_bool()),
                })
                .collect()
        })
    }

    fn parse_request_body(rb: &Value) -> RequestBody {
        let content = rb
            .get("content")
            .and_then(|c| c.as_object())
            .map(|obj| {
                obj.iter()
                    .map(|(k, v)| (k.clone(), Self::parse_media_type(v)))
                    .collect()
            })
            .unwrap_or_default();

        RequestBody {
            description: rb.get("description").and_then(|v| v.as_str().map(|s| s.to_string())),
            content,
            required: rb.get("required").and_then(|v| v.as_bool()),
        }
    }

    fn parse_media_type(mt: &Value) -> MediaType {
        MediaType {
            schema: mt.get("schema").map(Self::parse_schema),
            example: mt.get("example").cloned(),
            examples: mt.get("examples").and_then(|e| e.as_object().map(|obj| {
                obj.iter().map(|(k, v)| (k.clone(), v.clone())).collect()
            })),
        }
    }

    fn parse_responses(responses: &Value) -> HashMap<String, Response> {
        let mut result = HashMap::new();
        if let Some(obj) = responses.as_object() {
            for (status, resp) in obj {
                let content = resp.get("content").and_then(|c| c.as_object().map(|obj| {
                    obj.iter()
                        .map(|(k, v)| (k.clone(), Self::parse_media_type(v)))
                        .collect()
                }));

                let headers = resp.get("headers").and_then(|h| h.as_object().map(|obj| {
                    obj.iter()
                        .map(|(k, v)| {
                            (k.clone(), Parameter {
                                name: k.clone(),
                                in_param: "header".to_string(),
                                description: v.get("description").and_then(|v| v.as_str().map(|s| s.to_string())),
                                required: v.get("required").and_then(|v| v.as_bool()),
                                schema: v.get("schema").map(Self::parse_schema),
                                style: None,
                                explode: None,
                            })
                        })
                        .collect()
                }));

                result.insert(
                    status.clone(),
                    Response {
                        description: resp
                            .get("description")
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .to_string(),
                        content,
                        headers,
                    },
                );
            }
        }
        result
    }

    fn parse_schema(schema: &Value) -> Schema {
        Schema {
            type_value: schema.get("type").and_then(|v| v.as_str().map(|s| s.to_string())),
            format: schema.get("format").and_then(|v| v.as_str().map(|s| s.to_string())),
            items: schema.get("items").map(|s| Box::new(Self::parse_schema(s))),
            properties: schema.get("properties").and_then(|p| p.as_object().map(|obj| {
                obj.iter()
                    .map(|(k, v)| (k.clone(), Self::parse_schema(v)))
                    .collect()
            })),
            required: schema.get("required").and_then(|r| r.as_array().map(|arr| {
                arr.iter()
                    .filter_map(|v| v.as_str().map(|s| s.to_string()))
                    .collect()
            })),
            reference: schema.get("$ref").and_then(|v| v.as_str().map(|s| s.to_string())),
            description: schema.get("description").and_then(|v| v.as_str().map(|s| s.to_string())),
            enum_values: schema.get("enum").and_then(|e| e.as_array().map(|arr| arr.clone())),
            minimum: schema.get("minimum").and_then(|v| v.as_f64()),
            maximum: schema.get("maximum").and_then(|v| v.as_f64()),
            min_length: schema.get("minLength").and_then(|v| v.as_u64()),
            max_length: schema.get("maxLength").and_then(|v| v.as_u64()),
            nullable: schema.get("nullable").and_then(|v| v.as_bool()),
        }
    }

    fn parse_components(comp: &Value) -> Components {
        Components {
            schemas: comp.get("schemas").and_then(|s| s.as_object().map(|obj| {
                obj.iter()
                    .map(|(k, v)| (k.clone(), Self::parse_schema(v)))
                    .collect()
            })),
            responses: comp.get("responses").and_then(|r| r.as_object().map(|obj| {
                obj.iter()
                    .map(|(k, v)| {
                        let content = v.get("content").and_then(|c| c.as_object().map(|obj| {
                            obj.iter()
                                .map(|(k, v)| (k.clone(), Self::parse_media_type(v)))
                                .collect()
                        }));
                        (k.clone(), Response {
                            description: v.get("description").and_then(|d| d.as_str()).unwrap_or("").to_string(),
                            content,
                            headers: None,
                        })
                    })
                    .collect()
            })),
            parameters: comp.get("parameters").and_then(|p| p.as_object().map(|obj| {
                obj.iter()
                    .map(|(k, v)| {
                        (k.clone(), Parameter {
                            name: v.get("name").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                            in_param: v.get("in").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                            description: v.get("description").and_then(|v| v.as_str().map(|s| s.to_string())),
                            required: v.get("required").and_then(|v| v.as_bool()),
                            schema: v.get("schema").map(Self::parse_schema),
                            style: None,
                            explode: None,
                        })
                    })
                    .collect()
            })),
            request_bodies: comp.get("requestBodies").and_then(|rb| rb.as_object().map(|obj| {
                obj.iter()
                    .map(|(k, v)| (k.clone(), Self::parse_request_body(v)))
                    .collect()
            })),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn test_parse_minimal_spec() {
        let json = json!({
            "openapi": "3.0.0",
            "info": {
                "title": "Test API",
                "version": "1.0.0"
            },
            "paths": {}
        });

        let spec = OpenApiParser::from_value(json).unwrap();
        assert_eq!(spec.openapi, "3.0.0");
        assert_eq!(spec.info.title, "Test API");
        assert_eq!(spec.info.version, "1.0.0");
        assert!(spec.paths.is_empty());
    }

    #[test]
    fn test_parse_path_with_operation() {
        let json = json!({
            "openapi": "3.0.0",
            "info": {
                "title": "Test API",
                "version": "1.0.0"
            },
            "paths": {
                "/users": {
                    "get": {
                        "summary": "Get users",
                        "operationId": "getUsers",
                        "responses": {
                            "200": {
                                "description": "Successful response"
                            }
                        }
                    }
                }
            }
        });

        let spec = OpenApiParser::from_value(json).unwrap();
        assert_eq!(spec.paths.len(), 1);
        let path = spec.paths.get("/users").unwrap();
        assert_eq!(path.operations.len(), 1);
        let op = path.operations.get("get").unwrap();
        assert_eq!(op.operation_id.as_deref(), Some("getUsers"));
        assert_eq!(op.summary.as_deref(), Some("Get users"));
    }

    #[test]
    fn test_parse_parameters() {
        let json = json!({
            "openapi": "3.0.0",
            "info": {
                "title": "Test API",
                "version": "1.0.0"
            },
            "paths": {
                "/users/{id}": {
                    "get": {
                        "parameters": [
                            {
                                "name": "id",
                                "in": "path",
                                "required": true,
                                "schema": {
                                    "type": "integer"
                                }
                            }
                        ],
                        "responses": {
                            "200": {
                                "description": "OK"
                            }
                        }
                    }
                }
            }
        });

        let spec = OpenApiParser::from_value(json).unwrap();
        let path = spec.paths.get("/users/{id}").unwrap();
        let op = path.operations.get("get").unwrap();
        let params = op.parameters.as_ref().unwrap();
        assert_eq!(params.len(), 1);
        assert_eq!(params[0].name, "id");
        assert_eq!(params[0].in_param, "path");
        assert_eq!(params[0].required, Some(true));
        assert_eq!(params[0].schema.as_ref().unwrap().type_value.as_deref(), Some("integer"));
    }

    #[test]
    fn test_parse_schema_with_properties() {
        let json = json!({
            "openapi": "3.0.0",
            "info": {
                "title": "Test API",
                "version": "1.0.0"
            },
            "paths": {},
            "components": {
                "schemas": {
                    "User": {
                        "type": "object",
                        "required": ["id", "name"],
                        "properties": {
                            "id": {
                                "type": "integer",
                                "format": "int64"
                            },
                            "name": {
                                "type": "string"
                            },
                            "email": {
                                "type": "string",
                                "nullable": true
                            }
                        }
                    }
                }
            }
        });

        let spec = OpenApiParser::from_value(json).unwrap();
        let components = spec.components.unwrap();
        let schemas = components.schemas.unwrap();
        let user = schemas.get("User").unwrap();
        assert_eq!(user.type_value.as_deref(), Some("object"));
        let required = user.required.as_ref().unwrap();
        assert_eq!(required.len(), 2);
        assert!(required.contains(&"id".to_string()));
        assert!(required.contains(&"name".to_string()));
        let properties = user.properties.as_ref().unwrap();
        assert_eq!(properties.len(), 3);
    }
}
