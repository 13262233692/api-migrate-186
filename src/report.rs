use crate::breaking::{BreakingChange, BreakingChangeDetector, Severity};
use crate::client_locator::ClientCodeImpact;
use crate::diff::DiffResult;
use crate::migration_script::{MigrationScriptGenerator, MigrationScripts};
use anyhow::Result;
use colored::*;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum ReportFormat {
    Text,
    Markdown,
    Json,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MigrationGuide {
    pub old_version: String,
    pub new_version: String,
    pub summary: MigrationSummary,
    pub breaking_changes: Vec<BreakingChangeEntry>,
    pub client_code_impact: Vec<ClientImpactEntry>,
    pub migration_scripts: MigrationScripts,
    pub generated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MigrationSummary {
    pub total_breaking_changes: usize,
    pub high_severity: usize,
    pub medium_severity: usize,
    pub low_severity: usize,
    pub total_client_references: usize,
    pub affected_files: usize,
    pub breaking_types: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BreakingChangeEntry {
    pub breaking_type: String,
    pub severity: String,
    pub description: String,
    pub impact: String,
    pub migration_advice: String,
    pub location: String,
    pub old_value: Option<String>,
    pub new_value: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClientImpactEntry {
    pub breaking_change_description: String,
    pub breaking_type: String,
    pub references: Vec<ClientReferenceEntry>,
    pub total_references: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClientReferenceEntry {
    pub file_path: String,
    pub line_number: usize,
    pub code_snippet: String,
    pub context: String,
}

pub struct ReportGenerator;

impl ReportGenerator {
    pub fn generate(
        diff_result: &DiffResult,
        breaking_changes: &[BreakingChange],
        client_impacts: &[ClientCodeImpact],
        format: ReportFormat,
    ) -> Result<String> {
        let guide = Self::build_migration_guide(diff_result, breaking_changes, client_impacts);

        match format {
            ReportFormat::Text => Self::format_text(&guide),
            ReportFormat::Markdown => Self::format_markdown(&guide),
            ReportFormat::Json => Self::format_json(&guide),
        }
    }

    fn build_migration_guide(
        diff_result: &DiffResult,
        breaking_changes: &[BreakingChange],
        client_impacts: &[ClientCodeImpact],
    ) -> MigrationGuide {
        let (high, medium, low) = BreakingChangeDetector::get_breaking_count_by_severity(breaking_changes);
        let breaking_types = BreakingChangeDetector::get_unique_breaking_types(breaking_changes);
        let breaking_type_names: Vec<String> = breaking_types
            .iter()
            .map(|t| format!("{:?}", t))
            .collect();

        let mut all_files = std::collections::HashSet::new();
        let mut total_refs = 0;
        for impact in client_impacts {
            total_refs += impact.references.len();
            for r in &impact.references {
                all_files.insert(r.file_path.clone());
            }
        }

        let summary = MigrationSummary {
            total_breaking_changes: breaking_changes.len(),
            high_severity: high,
            medium_severity: medium,
            low_severity: low,
            total_client_references: total_refs,
            affected_files: all_files.len(),
            breaking_types: breaking_type_names,
        };

        let breaking_entries: Vec<BreakingChangeEntry> = breaking_changes
            .iter()
            .map(|bc| BreakingChangeEntry {
                breaking_type: format!("{:?}", bc.breaking_type),
                severity: format!("{:?}", bc.severity),
                description: bc.change.description.clone(),
                impact: bc.impact.clone(),
                migration_advice: bc.migration_advice.clone(),
                location: Self::format_location(&bc.change.location),
                old_value: bc.change.old_value.clone(),
                new_value: bc.change.new_value.clone(),
            })
            .collect();

        let client_entries: Vec<ClientImpactEntry> = client_impacts
            .iter()
            .filter(|impact| !impact.references.is_empty())
            .map(|impact| ClientImpactEntry {
                breaking_change_description: impact.breaking_change.change.description.clone(),
                breaking_type: format!("{:?}", impact.breaking_change.breaking_type),
                references: impact
                    .references
                    .iter()
                    .map(|r| ClientReferenceEntry {
                        file_path: r.file_path.to_string_lossy().to_string(),
                        line_number: r.line_number,
                        code_snippet: r.code_snippet.clone(),
                        context: r.context.clone(),
                    })
                    .collect(),
                total_references: impact.references.len(),
            })
            .collect();

        let migration_scripts = MigrationScriptGenerator::generate_all(breaking_changes, "/")
            .unwrap_or_else(|_| MigrationScripts {
                scripts: Vec::new(),
                summary: crate::migration_script::ScriptSummary {
                    total_scripts: 0,
                    auto_migrateable_changes: 0,
                    manual_changes_required: breaking_changes.len(),
                },
            });

        MigrationGuide {
            old_version: diff_result.old_version.clone(),
            new_version: diff_result.new_version.clone(),
            summary,
            breaking_changes: breaking_entries,
            client_code_impact: client_entries,
            migration_scripts,
            generated_at: chrono::Local::now().to_rfc3339(),
        }
    }

    fn format_location(location: &crate::diff::ChangeLocation) -> String {
        match location {
            crate::diff::ChangeLocation::Path { path, method } => {
                if let Some(m) = method {
                    format!("{} {}", m.to_uppercase(), path)
                } else {
                    path.clone()
                }
            }
            crate::diff::ChangeLocation::Parameter { path, method, param_name, in_param } => {
                format!("{} {} - Parameter '{}' (in {})", method.to_uppercase(), path, param_name, in_param)
            }
            crate::diff::ChangeLocation::RequestBody { path, method, media_type } => {
                if let Some(mt) = media_type {
                    format!("{} {} - Request Body ({})", method.to_uppercase(), path, mt)
                } else {
                    format!("{} {} - Request Body", method.to_uppercase(), path)
                }
            }
            crate::diff::ChangeLocation::Response { path, method, status } => {
                format!("{} {} - Response {}", method.to_uppercase(), path, status)
            }
            crate::diff::ChangeLocation::Schema { schema_name, field } => {
                if let Some(f) = field {
                    format!("Schema {}.{}", schema_name, f)
                } else {
                    format!("Schema {}", schema_name)
                }
            }
            crate::diff::ChangeLocation::Component { component_type, name } => {
                format!("Component {}: {}", component_type, name)
            }
        }
    }

    fn format_text(guide: &MigrationGuide) -> Result<String> {
        let mut output = String::new();

        output.push_str(&format!("=== OpenAPI Migration Guide ===\n"));
        output.push_str(&format!("Version: {} → {}\n", guide.old_version, guide.new_version));
        output.push_str(&format!("Generated at: {}\n\n", guide.generated_at));

        output.push_str(&format!("--- Summary ---\n"));
        output.push_str(&format!("Total Breaking Changes: {}\n", guide.summary.total_breaking_changes));
        output.push_str(&format!("  High:   {}\n", guide.summary.high_severity));
        output.push_str(&format!("  Medium: {}\n", guide.summary.medium_severity));
        output.push_str(&format!("  Low:    {}\n", guide.summary.low_severity));
        output.push_str(&format!("Affected Client Files: {}\n", guide.summary.affected_files));
        output.push_str(&format!("Total Code References: {}\n\n", guide.summary.total_client_references));

        output.push_str(&format!("--- Breaking Changes ---\n\n"));
        for (i, bc) in guide.breaking_changes.iter().enumerate() {
            output.push_str(&format!("[{}] {} ({})\n", i + 1, bc.breaking_type, bc.severity));
            output.push_str(&format!("  Location: {}\n", bc.location));
            output.push_str(&format!("  Change:   {}\n", bc.description));
            if let (Some(old), Some(new)) = (&bc.old_value, &bc.new_value) {
                output.push_str(&format!("  From:     {}\n", old));
                output.push_str(&format!("  To:       {}\n", new));
            }
            output.push_str(&format!("  Impact:   {}\n", bc.impact));
            output.push_str(&format!("  Advice:   {}\n\n", bc.migration_advice));
        }

        if !guide.client_code_impact.is_empty() {
            output.push_str(&format!("--- Client Code Impact ---\n\n"));
            for (i, impact) in guide.client_code_impact.iter().enumerate() {
                output.push_str(&format!("[{}] {} ({} references)\n", 
                    i + 1, impact.breaking_change_description, impact.total_references));
                for r in &impact.references {
                    output.push_str(&format!("  {}:{}\n", r.file_path, r.line_number));
                    output.push_str(&format!("    Code: {}\n", r.code_snippet));
                    output.push_str(&format!("    Context:\n{}\n", r.context));
                }
                output.push('\n');
            }
        }

        if !guide.migration_scripts.scripts.is_empty() {
            output.push_str(&format!("--- Automated Migration Scripts ---\n\n"));
            output.push_str(&format!("Auto-migrateable changes: {}\n", guide.migration_scripts.summary.auto_migrateable_changes));
            output.push_str(&format!("Manual changes required: {}\n\n", guide.migration_scripts.summary.manual_changes_required));
            
            for script in &guide.migration_scripts.scripts {
                output.push_str(&format!("=== {} ===\n", format!("{:?}", script.format)));
                output.push_str(&format!("{}\n\n", script.description));
                output.push_str(&script.script);
                output.push('\n');
            }
        }

        Ok(output)
    }

    fn format_markdown(guide: &MigrationGuide) -> Result<String> {
        let mut output = String::new();

        output.push_str(&format!("# OpenAPI Migration Guide\n\n"));
        output.push_str(&format!("**Version:** `{}` → `{}`  \n", guide.old_version, guide.new_version));
        output.push_str(&format!("**Generated at:** {}\n\n", guide.generated_at));

        output.push_str(&format!("## Summary\n\n"));
        output.push_str(&format!("| Metric | Value |\n"));
        output.push_str(&format!("|--------|-------|\n"));
        output.push_str(&format!("| Total Breaking Changes | {} |\n", guide.summary.total_breaking_changes));
        output.push_str(&format!("| High Severity | {} |\n", guide.summary.high_severity));
        output.push_str(&format!("| Medium Severity | {} |\n", guide.summary.medium_severity));
        output.push_str(&format!("| Low Severity | {} |\n", guide.summary.low_severity));
        output.push_str(&format!("| Affected Client Files | {} |\n", guide.summary.affected_files));
        output.push_str(&format!("| Total Code References | {} |\n\n", guide.summary.total_client_references));

        if !guide.summary.breaking_types.is_empty() {
            output.push_str(&format!("**Breaking Change Types:**\n"));
            for bt in &guide.summary.breaking_types {
                output.push_str(&format!("- `{}`\n", bt));
            }
            output.push('\n');
        }

        output.push_str(&format!("## Breaking Changes\n\n"));
        for (i, bc) in guide.breaking_changes.iter().enumerate() {
            let severity_emoji = match bc.severity.as_str() {
                "High" => "🔴",
                "Medium" => "🟡",
                "Low" => "🟢",
                _ => "⚪",
            };
            output.push_str(&format!("### {}. {} {} {}\n\n", 
                i + 1, severity_emoji, bc.breaking_type, bc.severity));
            output.push_str(&format!("**Location:** `{}`\n\n", bc.location));
            output.push_str(&format!("**Change:** {}\n\n", bc.description));
            
            if let (Some(old), Some(new)) = (&bc.old_value, &bc.new_value) {
                output.push_str(&format!("**From:** `{}`  \n**To:** `{}`\n\n", old, new));
            }
            
            output.push_str(&format!("**Impact:** {}\n\n", bc.impact));
            output.push_str(&format!("**Migration Advice:** {}\n\n", bc.migration_advice));
        }

        if !guide.client_code_impact.is_empty() {
            output.push_str(&format!("## Client Code Impact\n\n"));
            for (i, impact) in guide.client_code_impact.iter().enumerate() {
                output.push_str(&format!("### {}. {}\n\n", 
                    i + 1, impact.breaking_change_description));
                output.push_str(&format!("**Type:** `{}`  \n", impact.breaking_type));
                output.push_str(&format!("**Total References:** {}\n\n", impact.total_references));

                for r in &impact.references {
                    output.push_str(&format!("**File:** `{}:{}`\n\n", r.file_path, r.line_number));
                    output.push_str(&format!("```\n{}\n```\n\n", r.code_snippet));
                    if !r.context.is_empty() {
                        output.push_str(&format!("**Context:**\n\n```\n{}\n```\n\n", r.context.trim()));
                    }
                }
            }
        }

        if !guide.migration_scripts.scripts.is_empty() {
            output.push_str(&format!("## Automated Migration Scripts\n\n"));
            output.push_str(&format!("| Metric | Value |\n"));
            output.push_str(&format!("|--------|-------|\n"));
            output.push_str(&format!("| Auto-migrateable Changes | {} |\n", guide.migration_scripts.summary.auto_migrateable_changes));
            output.push_str(&format!("| Manual Changes Required | {} |\n\n", guide.migration_scripts.summary.manual_changes_required));
            
            output.push_str(&format!("### Available Scripts\n\n"));
            for script in &guide.migration_scripts.scripts {
                let lang = match script.format {
                    crate::migration_script::ScriptFormat::ApacheModRewrite => "apache",
                    crate::migration_script::ScriptFormat::Nginx => "nginx",
                    crate::migration_script::ScriptFormat::AwsApiGateway => "yaml",
                    crate::migration_script::ScriptFormat::Kong => "yaml",
                    crate::migration_script::ScriptFormat::ExpressMiddleware => "javascript",
                };
                output.push_str(&format!("#### {}\n\n", format!("{:?}", script.format)));
                output.push_str(&format!("**Description:** {}\n\n", script.description));
                output.push_str(&format!("```{}\n{}\n```\n\n", lang, script.script));
            }
        }

        Ok(output)
    }

    fn format_json(guide: &MigrationGuide) -> Result<String> {
        Ok(serde_json::to_string_pretty(guide)?)
    }

    pub fn save_report<P: AsRef<Path>>(content: &str, output_path: P) -> Result<()> {
        fs::write(output_path, content)?;
        Ok(())
    }

    pub fn print_colored_summary(breaking_changes: &[BreakingChange], client_impacts: &[ClientCodeImpact]) {
        let (high, medium, low) = BreakingChangeDetector::get_breaking_count_by_severity(breaking_changes);
        
        println!("\n{}", "=== Migration Summary ===".bold());
        println!("{}: {}", "Breaking Changes".cyan(), breaking_changes.len());
        println!("  {}: {}", "High".red().bold(), high);
        println!("  {}: {}", "Medium".yellow().bold(), medium);
        println!("  {}: {}", "Low".green().bold(), low);
        
        let total_refs: usize = client_impacts.iter().map(|i| i.references.len()).sum();
        let mut files = std::collections::HashSet::new();
        for impact in client_impacts {
            for r in &impact.references {
                files.insert(&r.file_path);
            }
        }
        
        println!("{}: {}", "Affected Files".cyan(), files.len());
        println!("{}: {}", "Code References".cyan(), total_refs);
        println!();

        for bc in breaking_changes {
            let severity_str = match bc.severity {
                Severity::High => "HIGH".red().bold().to_string(),
                Severity::Medium => "MEDIUM".yellow().bold().to_string(),
                Severity::Low => "LOW".green().bold().to_string(),
            };
            
            let type_str = format!("{:?}", bc.breaking_type).cyan();
            println!("[{}] {}: {}", severity_str, type_str, bc.change.description);
            println!("  {} {}", "→".dimmed(), bc.migration_advice);
        }
        
        if !client_impacts.is_empty() {
            println!("\n{}", "=== Client Code Impact ===".bold());
            for impact in client_impacts {
                if !impact.references.is_empty() {
                    println!("\n{}: {}", "Change".cyan(), impact.breaking_change.change.description);
                    for r in &impact.references {
                        println!("  {}:{} - {}", 
                            r.file_path.to_string_lossy().blue(), 
                            r.line_number.to_string().blue(),
                            r.code_snippet.trim().dimmed()
                        );
                    }
                }
            }
        }
        
        if breaking_changes.is_empty() {
            println!("\n{}", "✓ No breaking changes detected!".green().bold());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::breaking::{BreakingChange, BreakingType, Severity};
    use crate::diff::{Change, ChangeType, ChangeLocation, DiffResult};
    use crate::client_locator::{ClientCodeImpact, ClientReference};
    use std::path::PathBuf;

    fn create_test_data() -> (DiffResult, Vec<BreakingChange>, Vec<ClientCodeImpact>) {
        let change = Change {
            path: "/users.get".to_string(),
            change_type: ChangeType::Removed,
            old_value: Some("GET /users".to_string()),
            new_value: None,
            description: "Endpoint GET /users has been removed".to_string(),
            location: ChangeLocation::Path {
                path: "/users".to_string(),
                method: Some("get".to_string()),
            },
        };

        let diff = DiffResult {
            old_version: "1.0.0".to_string(),
            new_version: "2.0.0".to_string(),
            changes: vec![change.clone()],
        };

        let bc = BreakingChange {
            change: change.clone(),
            breaking_type: BreakingType::EndpointRemoved,
            severity: Severity::High,
            impact: "All clients calling this endpoint will break.".to_string(),
            migration_advice: "Migrate clients to use alternative endpoints.".to_string(),
        };

        let impact = ClientCodeImpact {
            breaking_change: bc.clone(),
            references: vec![
                ClientReference {
                    file_path: PathBuf::from("src/client.js"),
                    line_number: 42,
                    code_snippet: "fetch('/users')".to_string(),
                    matched_pattern: "/users".to_string(),
                    context: "  41: async function getUsers() {\n> 42:   const resp = await fetch('/users');\n  43:   return resp.json();\n".to_string(),
                },
            ],
        };

        (diff, vec![bc], vec![impact])
    }

    #[test]
    fn test_generate_text_report() {
        let (diff, bcs, impacts) = create_test_data();
        let report = ReportGenerator::generate(&diff, &bcs, &impacts, ReportFormat::Text).unwrap();
        
        assert!(report.contains("=== OpenAPI Migration Guide ==="));
        assert!(report.contains("1.0.0 → 2.0.0"));
        assert!(report.contains("EndpointRemoved"));
        assert!(report.contains("GET /users"));
        assert!(report.contains("src/client.js:42"));
        assert!(report.contains("fetch('/users')"));
    }

    #[test]
    fn test_generate_markdown_report() {
        let (diff, bcs, impacts) = create_test_data();
        let report = ReportGenerator::generate(&diff, &bcs, &impacts, ReportFormat::Markdown).unwrap();
        
        assert!(report.contains("# OpenAPI Migration Guide"));
        assert!(report.contains("| Metric | Value |"));
        assert!(report.contains("### 1. 🔴"));
        assert!(report.contains("```"));
        assert!(report.contains("src/client.js:42"));
    }

    #[test]
    fn test_generate_json_report() {
        let (diff, bcs, impacts) = create_test_data();
        let report = ReportGenerator::generate(&diff, &bcs, &impacts, ReportFormat::Json).unwrap();
        
        let parsed: serde_json::Value = serde_json::from_str(&report).unwrap();
        assert_eq!(parsed["old_version"], "1.0.0");
        assert_eq!(parsed["new_version"], "2.0.0");
        assert_eq!(parsed["summary"]["total_breaking_changes"], 1);
        assert_eq!(parsed["breaking_changes"][0]["breaking_type"], "EndpointRemoved");
    }

    #[test]
    fn test_build_migration_guide() {
        let (diff, bcs, impacts) = create_test_data();
        let guide = ReportGenerator::build_migration_guide(&diff, &bcs, &impacts);
        
        assert_eq!(guide.old_version, "1.0.0");
        assert_eq!(guide.new_version, "2.0.0");
        assert_eq!(guide.summary.total_breaking_changes, 1);
        assert_eq!(guide.summary.high_severity, 1);
        assert_eq!(guide.summary.affected_files, 1);
        assert_eq!(guide.summary.total_client_references, 1);
        assert_eq!(guide.breaking_changes.len(), 1);
        assert_eq!(guide.client_code_impact.len(), 1);
    }

    #[test]
    fn test_format_location() {
        let loc = ChangeLocation::Path {
            path: "/users/{id}".to_string(),
            method: Some("get".to_string()),
        };
        assert_eq!(ReportGenerator::format_location(&loc), "GET /users/{id}");

        let loc = ChangeLocation::Parameter {
            path: "/users".to_string(),
            method: "get".to_string(),
            param_name: "limit".to_string(),
            in_param: "query".to_string(),
        };
        assert!(ReportGenerator::format_location(&loc).contains("Parameter 'limit'"));

        let loc = ChangeLocation::Schema {
            schema_name: "User".to_string(),
            field: Some("email".to_string()),
        };
        assert_eq!(ReportGenerator::format_location(&loc), "Schema User.email");
    }

    #[test]
    fn test_save_report() {
        let tmp_dir = tempfile::TempDir::new().unwrap();
        let output_path = tmp_dir.path().join("report.txt");
        let content = "Test report content";
        
        ReportGenerator::save_report(content, &output_path).unwrap();
        let saved = std::fs::read_to_string(&output_path).unwrap();
        assert_eq!(saved, content);
    }

    #[test]
    fn test_empty_breaking_changes() {
        let diff = DiffResult {
            old_version: "1.0.0".to_string(),
            new_version: "2.0.0".to_string(),
            changes: vec![],
        };
        let bcs: Vec<BreakingChange> = vec![];
        let impacts: Vec<ClientCodeImpact> = vec![];

        let report = ReportGenerator::generate(&diff, &bcs, &impacts, ReportFormat::Text).unwrap();
        assert!(report.contains("Total Breaking Changes: 0"));
    }
}
