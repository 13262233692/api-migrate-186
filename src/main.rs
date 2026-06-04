use anyhow::{Context, Result};
use clap::Parser;
use colored::Colorize;
use openapi_migrate_checker::{
    BreakingChangeDetector, ClientLocator, DiffDetector, OpenApiParser, ReportGenerator,
    ReportFormat,
};
use std::path::PathBuf;
use std::process;

#[derive(Parser, Debug)]
#[command(
    name = "openapi-migrate",
    version,
    about = "Compare two OpenAPI spec versions and detect breaking changes",
    long_about = "A CLI tool to compare two versions of OpenAPI specification files, detect breaking changes, generate migration guides, and locate affected client code."
)]
struct Cli {
    /// Path to the old version OpenAPI spec file (JSON or YAML)
    #[arg(short = 'o', long = "old", value_name = "FILE")]
    old_spec: PathBuf,

    /// Path to the new version OpenAPI spec file (JSON or YAML)
    #[arg(short = 'n', long = "new", value_name = "FILE")]
    new_spec: PathBuf,

    /// Output format for the report
    #[arg(short = 'f', long = "format", value_enum, default_value_t = FormatArg::Text)]
    format: FormatArg,

    /// Output file path (stdout if not specified)
    #[arg(short = 'O', long = "output", value_name = "FILE")]
    output: Option<PathBuf>,

    /// Directory containing client code to scan for affected references
    #[arg(short = 'c', long = "client-code", value_name = "DIR")]
    client_code_dir: Option<PathBuf>,

    /// File extensions to scan for client code (comma-separated)
    #[arg(long = "extensions", default_value = ".js,.ts,.jsx,.tsx,.py,.java,.go,.rs,.cs,.rb,.php")]
    extensions: String,

    /// Exit with non-zero code if breaking changes are detected
    #[arg(short = 'e', long = "fail-on-breaking")]
    fail_on_breaking: bool,

    /// Only show summary, not full details
    #[arg(short = 's', long = "summary")]
    summary_only: bool,

    /// Disable colored output
    #[arg(long = "no-color")]
    no_color: bool,
}

#[derive(clap::ValueEnum, Clone, Debug, PartialEq)]
enum FormatArg {
    /// Plain text format
    Text,
    /// Markdown format
    Markdown,
    /// JSON format
    Json,
}

impl From<FormatArg> for ReportFormat {
    fn from(format: FormatArg) -> Self {
        match format {
            FormatArg::Text => ReportFormat::Text,
            FormatArg::Markdown => ReportFormat::Markdown,
            FormatArg::Json => ReportFormat::Json,
        }
    }
}

fn main() -> Result<()> {
    let cli = Cli::parse();

    if cli.no_color {
        colored::control::set_override(false);
    }

    println!("{}", "=== OpenAPI Migration Checker ===".bold().cyan());
    println!("{}: {:?}", "Old spec".cyan(), cli.old_spec);
    println!("{}: {:?}", "New spec".cyan(), cli.new_spec);
    println!();

    let old_spec = OpenApiParser::parse_file(&cli.old_spec)
        .with_context(|| format!("Failed to parse old spec: {}", cli.old_spec.display()))?;
    let new_spec = OpenApiParser::parse_file(&cli.new_spec)
        .with_context(|| format!("Failed to parse new spec: {}", cli.new_spec.display()))?;

    println!("{}: {} -> {}", 
        "Comparing versions".cyan(), 
        old_spec.info.version.bold(), 
        new_spec.info.version.bold());
    println!();

    let diff_result = DiffDetector::compare(&old_spec, &new_spec);

    println!("{}: {}", 
        "Total changes detected".cyan(), 
        diff_result.changes.len().to_string().bold());

    let breaking_changes = BreakingChangeDetector::detect(&diff_result);

    let client_impacts = if let Some(code_dir) = &cli.client_code_dir {
        println!("{}: {:?}", "Scanning client code".cyan(), code_dir);
        
        let extensions: Vec<String> = cli
            .extensions
            .split(',')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();

        let locator = ClientLocator::new(code_dir).with_extensions(extensions);
        locator.find_affected_code(&breaking_changes)?
    } else {
        Vec::new()
    };

    if !cli.summary_only {
        let format: ReportFormat = cli.format.clone().into();
        let report = ReportGenerator::generate(&diff_result, &breaking_changes, &client_impacts, format)?;

        if let Some(output_path) = &cli.output {
            ReportGenerator::save_report(&report, output_path)
                .with_context(|| format!("Failed to save report to: {}", output_path.display()))?;
            println!("\n{}: {:?}", "Report saved to".green().bold(), output_path);
        } else {
            if cli.format != FormatArg::Json {
                println!("\n{}", report);
            } else {
                println!("{}", report);
            }
        }
    }

    ReportGenerator::print_colored_summary(&breaking_changes, &client_impacts);

    if cli.fail_on_breaking && !breaking_changes.is_empty() {
        let (high, medium, low) = BreakingChangeDetector::get_breaking_count_by_severity(&breaking_changes);
        eprintln!("\n{}: {} breaking changes detected ({} high, {} medium, {} low)", 
            "ERROR".red().bold(),
            breaking_changes.len(),
            high,
            medium,
            low
        );
        process::exit(1);
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use assert_cmd::Command;
    use predicates::prelude::*;
    use std::fs;
    use tempfile::TempDir;

    fn create_test_specs() -> (TempDir, PathBuf, PathBuf) {
        let tmp_dir = TempDir::new().unwrap();
        
        let old_spec = r#"
openapi: "3.0.0"
info:
  title: Test API
  version: "1.0.0"
paths:
  /users:
    get:
      summary: Get users
      operationId: getUsers
      responses:
        "200":
          description: Successful response
  /old-endpoint:
    get:
      summary: Old endpoint
      responses:
        "200":
          description: OK
components:
  schemas:
    User:
      type: object
      properties:
        id:
          type: integer
        name:
          type: string
        email:
          type: string
      required:
        - id
"#;

        let new_spec = r#"
openapi: "3.0.0"
info:
  title: Test API
  version: "2.0.0"
paths:
  /users:
    get:
      summary: Get users
      operationId: getUsers
      parameters:
        - name: limit
          in: query
          required: true
          schema:
            type: integer
      responses:
        "200":
          description: Successful response
components:
  schemas:
    User:
      type: object
      properties:
        id:
          type: string
        name:
          type: string
      required:
        - id
        - name
"#;

        let old_path = tmp_dir.path().join("old.yaml");
        let new_path = tmp_dir.path().join("new.yaml");
        fs::write(&old_path, old_spec).unwrap();
        fs::write(&new_path, new_spec).unwrap();

        (tmp_dir, old_path, new_path)
    }

    #[test]
    fn test_cli_basic_comparison() {
        let (_tmp, old_path, new_path) = create_test_specs();

        let mut cmd = Command::cargo_bin("openapi-migrate").unwrap();
        cmd.arg("-o")
            .arg(&old_path)
            .arg("-n")
            .arg(&new_path)
            .arg("-f")
            .arg("text")
            .arg("-s");

        cmd.assert()
            .success()
            .stdout(predicate::str::contains("1.0.0 -> 2.0.0"))
            .stdout(predicate::str::contains("Breaking Changes"));
    }

    #[test]
    fn test_cli_json_output() {
        let (_tmp, old_path, new_path) = create_test_specs();

        let mut cmd = Command::cargo_bin("openapi-migrate").unwrap();
        cmd.arg("-o")
            .arg(&old_path)
            .arg("-n")
            .arg(&new_path)
            .arg("-f")
            .arg("json");

        cmd.assert()
            .success()
            .stdout(predicate::str::contains("\"old_version\": \"1.0.0\""))
            .stdout(predicate::str::contains("\"new_version\": \"2.0.0\""))
            .stdout(predicate::str::contains("\"breaking_changes\""));
    }

    #[test]
    fn test_cli_fail_on_breaking() {
        let (_tmp, old_path, new_path) = create_test_specs();

        let mut cmd = Command::cargo_bin("openapi-migrate").unwrap();
        cmd.arg("-o")
            .arg(&old_path)
            .arg("-n")
            .arg(&new_path)
            .arg("-e")
            .arg("-s");

        cmd.assert()
            .failure()
            .stderr(predicate::str::contains("ERROR"))
            .stderr(predicate::str::contains("breaking changes detected"));
    }

    #[test]
    fn test_cli_output_to_file() {
        let (tmp, old_path, new_path) = create_test_specs();
        let output_path = tmp.path().join("report.md");

        let mut cmd = Command::cargo_bin("openapi-migrate").unwrap();
        cmd.arg("-o")
            .arg(&old_path)
            .arg("-n")
            .arg(&new_path)
            .arg("-f")
            .arg("markdown")
            .arg("-O")
            .arg(&output_path);

        cmd.assert().success();

        let content = fs::read_to_string(&output_path).unwrap();
        assert!(content.contains("# OpenAPI Migration Guide"));
        assert!(content.contains("1.0.0"));
        assert!(content.contains("2.0.0"));
    }

    #[test]
    fn test_cli_with_client_code() {
        let (tmp, old_path, new_path) = create_test_specs();
        
        let client_code = r#"
async function getUsers() {
    const response = await fetch('/users');
    return response.json();
}

function getUserId(user) {
    return user.id;
}
"#;
        let client_file = tmp.path().join("client.js");
        fs::write(&client_file, client_code).unwrap();

        let mut cmd = Command::cargo_bin("openapi-migrate").unwrap();
        cmd.arg("-o")
            .arg(&old_path)
            .arg("-n")
            .arg(&new_path)
            .arg("-c")
            .arg(tmp.path())
            .arg("-f")
            .arg("text");

        cmd.assert()
            .success()
            .stdout(predicate::str::contains("Client Code Impact"))
            .stdout(predicate::str::contains("client.js"));
    }

    #[test]
    fn test_cli_invalid_spec_file() {
        let tmp = TempDir::new().unwrap();
        let invalid_path = tmp.path().join("nonexistent.yaml");
        let old_path = tmp.path().join("old.yaml");
        fs::write(&old_path, "invalid: yaml: content:").unwrap();

        let mut cmd = Command::cargo_bin("openapi-migrate").unwrap();
        cmd.arg("-o")
            .arg(&invalid_path)
            .arg("-n")
            .arg(&old_path);

        cmd.assert().failure();
    }

    #[test]
    fn test_cli_no_breaking_changes() {
        let tmp = TempDir::new().unwrap();
        let spec = r#"
openapi: "3.0.0"
info:
  title: Test API
  version: "1.0.0"
paths: {}
"#;
        let old_path = tmp.path().join("old.yaml");
        let new_path = tmp.path().join("new.yaml");
        fs::write(&old_path, spec).unwrap();
        fs::write(&new_path, spec).unwrap();

        let mut cmd = Command::cargo_bin("openapi-migrate").unwrap();
        cmd.arg("-o")
            .arg(&old_path)
            .arg("-n")
            .arg(&new_path)
            .arg("-e");

        cmd.assert()
            .success()
            .stdout(predicate::str::contains("No breaking changes detected"));
    }
}
