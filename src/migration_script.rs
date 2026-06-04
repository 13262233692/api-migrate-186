use crate::breaking::{BreakingChange, BreakingType};
use crate::diff::ChangeLocation;
use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum ScriptFormat {
    ApacheModRewrite,
    Nginx,
    AwsApiGateway,
    Kong,
    ExpressMiddleware,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GeneratedScript {
    pub format: ScriptFormat,
    pub script: String,
    pub description: String,
    pub applicable_changes: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MigrationScripts {
    pub scripts: Vec<GeneratedScript>,
    pub summary: ScriptSummary,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScriptSummary {
    pub total_scripts: usize,
    pub auto_migrateable_changes: usize,
    pub manual_changes_required: usize,
}

pub struct MigrationScriptGenerator;

impl MigrationScriptGenerator {
    pub fn generate_all(
        breaking_changes: &[BreakingChange],
        base_path: &str,
    ) -> Result<MigrationScripts> {
        let mut scripts = Vec::new();
        let auto_migrateable = Self::find_auto_migrateable_changes(breaking_changes);

        for format in &[
            ScriptFormat::ApacheModRewrite,
            ScriptFormat::Nginx,
            ScriptFormat::AwsApiGateway,
            ScriptFormat::Kong,
            ScriptFormat::ExpressMiddleware,
        ] {
            if let Some(script) = Self::generate_for_format(&auto_migrateable, format, base_path) {
                scripts.push(script);
            }
        }

        let summary = ScriptSummary {
            total_scripts: scripts.len(),
            auto_migrateable_changes: auto_migrateable.len(),
            manual_changes_required: breaking_changes.len() - auto_migrateable.len(),
        };

        Ok(MigrationScripts { scripts, summary })
    }

    fn find_auto_migrateable_changes(breaking_changes: &[BreakingChange]) -> Vec<&BreakingChange> {
        breaking_changes
            .iter()
            .filter(|bc| {
                matches!(
                    bc.breaking_type,
                    BreakingType::EndpointRemoved
                        | BreakingType::ParameterRemoved
                        | BreakingType::PropertyRemoved
                        | BreakingType::PropertyTypeChanged
                        | BreakingType::ParameterTypeChanged
                )
            })
            .collect()
    }

    fn generate_for_format(
        changes: &[&BreakingChange],
        format: &ScriptFormat,
        base_path: &str,
    ) -> Option<GeneratedScript> {
        if changes.is_empty() {
            return None;
        }

        let script = match format {
            ScriptFormat::ApacheModRewrite => Self::generate_apache_mod_rewrite(changes, base_path),
            ScriptFormat::Nginx => Self::generate_nginx(changes, base_path),
            ScriptFormat::AwsApiGateway => Self::generate_aws_api_gateway(changes),
            ScriptFormat::Kong => Self::generate_kong(changes),
            ScriptFormat::ExpressMiddleware => Self::generate_express_middleware(changes),
        };

        Some(GeneratedScript {
            format: format.clone(),
            script,
            description: Self::get_format_description(format),
            applicable_changes: changes.iter().map(|c| c.change.description.clone()).collect(),
        })
    }

    fn get_format_description(format: &ScriptFormat) -> String {
        match format {
            ScriptFormat::ApacheModRewrite => "Apache mod_rewrite rules for URL path rewriting".to_string(),
            ScriptFormat::Nginx => "Nginx rewrite rules for URL path transformation".to_string(),
            ScriptFormat::AwsApiGateway => "AWS API Gateway request/response mapping templates".to_string(),
            ScriptFormat::Kong => "Kong API Gateway request transformer plugin configuration".to_string(),
            ScriptFormat::ExpressMiddleware => "Express.js middleware for request transformation".to_string(),
        }
    }

    fn generate_apache_mod_rewrite(changes: &[&BreakingChange], base_path: &str) -> String {
        let mut output = String::from("# Apache mod_rewrite Migration Rules\n");
        output.push_str("# Generated for migration from API\n");
        output.push_str(&format!("# Base Path: {}\n\n", base_path));
        output.push_str("RewriteEngine On\n\n");

        for change in changes {
            match &change.change.location {
                ChangeLocation::Path { path, method } => {
                    if change.breaking_type == BreakingType::EndpointRemoved {
                        output.push_str(&format!("# Deprecated endpoint: {} {}\n", 
                            method.as_deref().unwrap_or("ANY"), path));
                        output.push_str(&format!("RewriteRule ^{}{}(/?)$ - [R=410,L]\n\n",
                            base_path.trim_end_matches('/'),
                            path.trim_start_matches('/')));
                    }
                }
                ChangeLocation::Parameter { path, method, param_name, .. } => {
                    if change.breaking_type == BreakingType::ParameterRemoved {
                        output.push_str(&format!("# Deprecated parameter '{}' on {} {}\n",
                            param_name, method.to_uppercase(), path));
                        output.push_str(&format!("# Note: Parameter removal requires custom logic\n\n"));
                    }
                }
                _ => {}
            }
        }

        output.push_str("# End of migration rules\n");
        output
    }

    fn generate_nginx(changes: &[&BreakingChange], base_path: &str) -> String {
        let mut output = String::from("# Nginx Migration Configuration\n");
        output.push_str(&format!("# Base Path: {}\n\n", base_path));
        output.push_str("server {\n");
        output.push_str("    listen 80;\n\n");

        for change in changes {
            match &change.change.location {
                ChangeLocation::Path { path, method } => {
                    if change.breaking_type == BreakingType::EndpointRemoved {
                        output.push_str(&format!("    # Deprecated endpoint: {} {}\n",
                            method.as_deref().unwrap_or("ANY"), path));
                        output.push_str(&format!("    location ~* ^{}{} {{\n",
                            base_path.trim_end_matches('/'),
                            path.trim_start_matches('/')));
                        output.push_str("        return 410;\n");
                        output.push_str("    }\n\n");
                    }
                }
                _ => {}
            }
        }

        output.push_str("    # Proxy pass to upstream\n");
        output.push_str("    location / {\n");
        output.push_str("        proxy_pass http://backend;\n");
        output.push_str("    }\n");
        output.push_str("}\n");
        output
    }

    fn generate_aws_api_gateway(changes: &[&BreakingChange]) -> String {
        let mut output = String::from("# AWS API Gateway Migration Configuration\n");
        output.push_str("# This is a CloudFormation/Serverless Framework snippet\n\n");
        output.push_str("Resources:\n");
        output.push_str("  ApiGatewayRestApi:\n");
        output.push_str("    Type: AWS::ApiGateway::RestApi\n");
        output.push_str("    Properties:\n");
        output.push_str("      Name: MigratedAPI\n\n");

        let mut request_templates: Vec<String> = Vec::new();
        let mut field_mappings: HashMap<String, Vec<(String, String)>> = HashMap::new();

        for change in changes {
            if let ChangeLocation::Schema { schema_name, field } = &change.change.location {
                if let Some(f) = field {
                    field_mappings
                        .entry(schema_name.clone())
                        .or_insert_with(Vec::new)
                        .push((f.clone(), format!("{:?}", change.breaking_type)));
                }
            }
        }

        if !field_mappings.is_empty() {
            output.push_str("  # Request Body Mapping Templates\n");
            output.push_str("  ApiGatewayModel:\n");
            output.push_str("    Type: AWS::ApiGateway::Model\n");
            output.push_str("    Properties:\n");
            output.push_str("      RestApiId: !Ref ApiGatewayRestApi\n");
            output.push_str("      ContentType: application/json\n");
            output.push_str("      Schema:\n");
            output.push_str("        $schema: 'http://json-schema.org/draft-04/schema#'\n");
            output.push_str("        type: object\n\n");
        }

        for change in changes {
            if change.breaking_type == BreakingType::PropertyTypeChanged {
                if let ChangeLocation::Schema { schema_name, field } = &change.change.location {
                    if let Some(f) = field {
                        request_templates.push(format!(
                            "# Mapping for {}.{} type change: {} -> {}",
                            schema_name, f,
                            change.change.old_value.as_deref().unwrap_or("unknown"),
                            change.change.new_value.as_deref().unwrap_or("unknown")
                        ));
                    }
                }
            }
        }

        if !request_templates.is_empty() {
            output.push_str("\n  # Request Template Transformations\n");
            output.push_str("  ApiGatewayRequestTemplate:\n");
            output.push_str("    Type: AWS::ApiGateway::GatewayResponse\n");
            output.push_str("    # ...\n\n");
        }

        output
    }

    fn generate_kong(changes: &[&BreakingChange]) -> String {
        let mut output = String::from("# Kong API Gateway Migration Configuration\n");
        output.push_str("# Using request-transformer plugin\n\n");
        output.push_str("services:\n");
        output.push_str("- name: migrated-service\n");
        output.push_str("  url: http://backend-service\n");
        output.push_str("  plugins:\n");
        output.push_str("  - name: request-transformer\n");
        output.push_str("    config:\n");
        output.push_str("      remove:\n");
        output.push_str("        querystring: []\n");
        output.push_str("        headers: []\n");
        output.push_str("        body: []\n");
        output.push_str("      replace:\n");
        output.push_str("        querystring: []\n");
        output.push_str("        headers: []\n");
        output.push_str("        body: []\n");
        output.push_str("      add:\n");
        output.push_str("        querystring: []\n");
        output.push_str("        headers: []\n");
        output.push_str("        body: []\n");
        output.push_str("      append:\n");
        output.push_str("        querystring: []\n");
        output.push_str("        headers: []\n");
        output.push_str("        body: []\n\n");

        let mut remove_fields: Vec<String> = Vec::new();
        for change in changes {
            if change.breaking_type == BreakingType::PropertyRemoved {
                if let ChangeLocation::Schema { field, .. } = &change.change.location {
                    if let Some(f) = field {
                        remove_fields.push(f.clone());
                    }
                }
            }
            if change.breaking_type == BreakingType::ParameterRemoved {
                if let ChangeLocation::Parameter { param_name, .. } = &change.change.location {
                    remove_fields.push(param_name.clone());
                }
            }
        }

        if !remove_fields.is_empty() {
            output.push_str("  # Fields to remove (for deprecated properties)\n");
            for field in &remove_fields {
                output.push_str(&format!("  # - {}\n", field));
            }
        }

        output.push_str("\n  routes:\n");
        output.push_str("  - name: migrated-route\n");
        output.push_str("    paths:\n");
        output.push_str("    - /\n");
        output
    }

    fn generate_express_middleware(changes: &[&BreakingChange]) -> String {
        let mut output = String::from("// Express.js Migration Middleware\n");
        output.push_str("// Auto-generated request/response transformer\n\n");

        output.push_str("const migrationMiddleware = (req, res, next) => {\n");
        output.push_str("  // Request Transformation\n");
        output.push_str("  transformRequest(req);\n");
        output.push_str("\n");
        output.push_str("  // Capture response for transformation\n");
        output.push_str("  const originalSend = res.send;\n");
        output.push_str("  res.send = function(body) {\n");
        output.push_str("    const transformedBody = transformResponse(body);\n");
        output.push_str("    return originalSend.call(this, transformedBody);\n");
        output.push_str("  };\n");
        output.push_str("\n");
        output.push_str("  next();\n");
        output.push_str("};\n\n");

        output.push_str("function transformRequest(req) {\n");
        output.push_str("  // Query parameter transformations\n");
        output.push_str("  if (req.query) {\n");
        
        for change in changes {
            if change.breaking_type == BreakingType::ParameterRemoved {
                if let ChangeLocation::Parameter { param_name, .. } = &change.change.location {
                    output.push_str(&format!("    // TODO: Handle deprecated parameter '{}'\n", param_name));
                }
            }
        }
        
        output.push_str("  }\n");
        output.push_str("\n");
        output.push_str("  // Body transformations\n");
        output.push_str("  if (req.body) {\n");
        
        for change in changes {
            if change.breaking_type == BreakingType::PropertyRemoved {
                if let ChangeLocation::Schema { field, .. } = &change.change.location {
                    if let Some(f) = field {
                        output.push_str(&format!("    // TODO: Handle deprecated body field '{}'\n", f));
                    }
                }
            }
            if change.breaking_type == BreakingType::PropertyTypeChanged {
                if let ChangeLocation::Schema { schema_name, field } = &change.change.location {
                    if let Some(f) = field {
                        output.push_str(&format!(
                            "    // Type conversion needed: {}.{} {} -> {}\n",
                            schema_name, f,
                            change.change.old_value.as_deref().unwrap_or("unknown"),
                            change.change.new_value.as_deref().unwrap_or("unknown")
                        ));
                    }
                }
            }
        }
        
        output.push_str("  }\n");
        output.push_str("}\n\n");

        output.push_str("function transformResponse(body) {\n");
        output.push_str("  try {\n");
        output.push_str("    const data = typeof body === 'string' ? JSON.parse(body) : body;\n");
        output.push_str("    \n");
        output.push_str("    // Response transformations\n");
        
        for change in changes {
            if change.breaking_type == BreakingType::PropertyRemoved {
                if let ChangeLocation::Schema { field, .. } = &change.change.location {
                    if let Some(f) = field {
                        output.push_str(&format!("    // TODO: Add backwards compatibility for removed field '{}'\n", f));
                        output.push_str(&format!("    // data.{} = defaultValue;\n", f));
                    }
                }
            }
        }
        
        output.push_str("    \n");
        output.push_str("    return JSON.stringify(data);\n");
        output.push_str("  } catch (e) {\n");
        output.push_str("    return body;\n");
        output.push_str("  }\n");
        output.push_str("}\n\n");

        output.push_str("module.exports = migrationMiddleware;\n");
        output
    }

    pub fn format_script_for_report(script: &GeneratedScript, format: &crate::report::ReportFormat) -> String {
        match format {
            crate::report::ReportFormat::Markdown => {
                let lang = match script.format {
                    ScriptFormat::ApacheModRewrite => "apache",
                    ScriptFormat::Nginx => "nginx",
                    ScriptFormat::AwsApiGateway => "yaml",
                    ScriptFormat::Kong => "yaml",
                    ScriptFormat::ExpressMiddleware => "javascript",
                };
                format!("### {}\n\n**Description:** {}\n\n```{}\n{}\n```\n",
                    format!("{:?}", script.format),
                    script.description,
                    lang,
                    script.script
                )
            }
            crate::report::ReportFormat::Text => {
                format!("=== {} ===\n{}\n\n{}\n",
                    format!("{:?}", script.format),
                    script.description,
                    script.script
                )
            }
            crate::report::ReportFormat::Json => {
                serde_json::to_string_pretty(script).unwrap_or_default()
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::breaking::{BreakingChange, BreakingType, Severity};
    use crate::diff::{Change, ChangeType, ChangeLocation};

    fn create_test_change(
        location: ChangeLocation,
        change_type: ChangeType,
        description: &str,
        path: &str,
        old_value: Option<&str>,
        new_value: Option<&str>,
    ) -> Change {
        Change {
            location,
            change_type,
            description: description.to_string(),
            path: path.to_string(),
            old_value: old_value.map(|s| s.to_string()),
            new_value: new_value.map(|s| s.to_string()),
        }
    }

    fn create_test_breaking_change(
        change: Change,
        breaking_type: BreakingType,
    ) -> BreakingChange {
        BreakingChange {
            change,
            breaking_type,
            severity: Severity::High,
            impact: "Test impact".to_string(),
            migration_advice: "Test advice".to_string(),
        }
    }

    #[test]
    fn test_generate_all_scripts_with_changes() {
        let endpoint_change = create_test_breaking_change(
            create_test_change(
                ChangeLocation::Path { path: "/old".to_string(), method: Some("get".to_string()) },
                ChangeType::Removed,
                "Endpoint removed",
                "/old.get",
                None,
                None,
            ),
            BreakingType::EndpointRemoved,
        );

        let property_change = create_test_breaking_change(
            create_test_change(
                ChangeLocation::Schema { schema_name: "User".to_string(), field: Some("email".to_string()) },
                ChangeType::Removed,
                "Property removed",
                "User.properties.email",
                None,
                None,
            ),
            BreakingType::PropertyRemoved,
        );

        let scripts = MigrationScriptGenerator::generate_all(&[endpoint_change, property_change], "/api").unwrap();
        
        assert!(scripts.scripts.len() > 0);
        assert_eq!(scripts.summary.auto_migrateable_changes, 2);
        assert_eq!(scripts.summary.manual_changes_required, 0);
    }

    #[test]
    fn test_generate_all_scripts_no_changes() {
        let scripts = MigrationScriptGenerator::generate_all(&[], "/api").unwrap();
        assert_eq!(scripts.scripts.len(), 0);
        assert_eq!(scripts.summary.auto_migrateable_changes, 0);
    }

    #[test]
    fn test_generate_apache_mod_rewrite() {
        let change = create_test_breaking_change(
            create_test_change(
                ChangeLocation::Path { path: "/deprecated".to_string(), method: Some("get".to_string()) },
                ChangeType::Removed,
                "Endpoint removed",
                "/deprecated.get",
                None,
                None,
            ),
            BreakingType::EndpointRemoved,
        );

        let scripts = MigrationScriptGenerator::generate_all(&[change], "/api").unwrap();
        let apache_script = scripts.scripts.iter().find(|s| matches!(s.format, ScriptFormat::ApacheModRewrite));
        
        assert!(apache_script.is_some());
        let script_content = &apache_script.unwrap().script;
        assert!(script_content.contains("RewriteEngine"));
        assert!(script_content.contains("/deprecated"));
        assert!(script_content.contains("R=410"));
    }

    #[test]
    fn test_generate_nginx() {
        let change = create_test_breaking_change(
            create_test_change(
                ChangeLocation::Path { path: "/old".to_string(), method: Some("get".to_string()) },
                ChangeType::Removed,
                "Endpoint removed",
                "/old.get",
                None,
                None,
            ),
            BreakingType::EndpointRemoved,
        );

        let scripts = MigrationScriptGenerator::generate_all(&[change], "/api").unwrap();
        let nginx_script = scripts.scripts.iter().find(|s| matches!(s.format, ScriptFormat::Nginx));
        
        assert!(nginx_script.is_some());
        assert!(nginx_script.unwrap().script.contains("server {"));
        assert!(nginx_script.unwrap().script.contains("return 410"));
    }

    #[test]
    fn test_generate_express_middleware() {
        let change = create_test_breaking_change(
            create_test_change(
                ChangeLocation::Schema { schema_name: "User".to_string(), field: Some("email".to_string()) },
                ChangeType::Removed,
                "Property removed",
                "User.properties.email",
                None,
                None,
            ),
            BreakingType::PropertyRemoved,
        );

        let scripts = MigrationScriptGenerator::generate_all(&[change], "/api").unwrap();
        let express_script = scripts.scripts.iter().find(|s| matches!(s.format, ScriptFormat::ExpressMiddleware));
        
        assert!(express_script.is_some());
        assert!(express_script.unwrap().script.contains("migrationMiddleware"));
        assert!(express_script.unwrap().script.contains("transformRequest"));
        assert!(express_script.unwrap().script.contains("transformResponse"));
        assert!(express_script.unwrap().script.contains("module.exports"));
    }

    #[test]
    fn test_format_script_for_report_markdown() {
        let script = GeneratedScript {
            format: ScriptFormat::ExpressMiddleware,
            script: "console.log('test');".to_string(),
            description: "Test script".to_string(),
            applicable_changes: vec!["Test change".to_string()],
        };

        let formatted = MigrationScriptGenerator::format_script_for_report(
            &script,
            &crate::report::ReportFormat::Markdown,
        );

        assert!(formatted.contains("ExpressMiddleware"));
        assert!(formatted.contains("Test script"));
        assert!(formatted.contains("```javascript"));
        assert!(formatted.contains("console.log('test');"));
    }

    #[test]
    fn test_find_auto_migrateable_changes() {
        let endpoint_removed = create_test_breaking_change(
            create_test_change(
                ChangeLocation::Path { path: "/old".to_string(), method: Some("get".to_string()) },
                ChangeType::Removed,
                "Endpoint removed",
                "/old.get",
                None,
                None,
            ),
            BreakingType::EndpointRemoved,
        );

        let enum_added = create_test_breaking_change(
            create_test_change(
                ChangeLocation::Schema { schema_name: "User".to_string(), field: Some("status".to_string()) },
                ChangeType::Added,
                "Enum added",
                "User.properties.status.enum",
                None,
                Some("a,b"),
            ),
            BreakingType::EnumConstraintAdded,
        );

        let changes = vec![endpoint_removed, enum_added];
        let migrateable = MigrationScriptGenerator::find_auto_migrateable_changes(&changes);
        assert_eq!(migrateable.len(), 1);
        assert_eq!(migrateable[0].breaking_type, BreakingType::EndpointRemoved);
    }
}

