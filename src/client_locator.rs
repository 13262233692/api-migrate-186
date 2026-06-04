use crate::breaking::{BreakingChange, BreakingType};
use crate::diff::ChangeLocation;
use anyhow::Result;
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use walkdir::WalkDir;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ClientReference {
    pub file_path: PathBuf,
    pub line_number: usize,
    pub code_snippet: String,
    pub matched_pattern: String,
    pub context: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ClientCodeImpact {
    pub breaking_change: BreakingChange,
    pub references: Vec<ClientReference>,
}

pub struct ClientLocator {
    code_dir: PathBuf,
    file_extensions: Vec<String>,
    patterns: Vec<SearchPattern>,
}

#[derive(Debug, Clone)]
struct SearchPattern {
    breaking_type: BreakingType,
    regex: Regex,
    #[allow(dead_code)]
    description: String,
}

impl ClientLocator {
    pub fn new<P: AsRef<Path>>(code_dir: P) -> Self {
        Self {
            code_dir: code_dir.as_ref().to_path_buf(),
            file_extensions: vec![
                ".js".to_string(),
                ".ts".to_string(),
                ".jsx".to_string(),
                ".tsx".to_string(),
                ".py".to_string(),
                ".java".to_string(),
                ".go".to_string(),
                ".rs".to_string(),
                ".cs".to_string(),
                ".rb".to_string(),
                ".php".to_string(),
            ],
            patterns: Self::build_patterns(),
        }
    }

    pub fn with_extensions(mut self, extensions: Vec<String>) -> Self {
        self.file_extensions = extensions;
        self
    }

    fn build_patterns() -> Vec<SearchPattern> {
        let mut patterns = Vec::new();

        patterns.push(SearchPattern {
            breaking_type: BreakingType::EndpointRemoved,
            regex: Regex::new(r#"(fetch|axios|get|post|put|delete|patch|request)\s*[\(]?\s*['"]([^'"]+)['"]"#).unwrap(),
            description: "HTTP client calls with URL".to_string(),
        });

        patterns.push(SearchPattern {
            breaking_type: BreakingType::EndpointRemoved,
            regex: Regex::new(r#"(GET|POST|PUT|DELETE|PATCH)\s+['"]([^'"]+)['"]"#).unwrap(),
            description: "HTTP method with URL".to_string(),
        });

        patterns.push(SearchPattern {
            breaking_type: BreakingType::ParameterRemoved,
            regex: Regex::new(r#"(params|parameters|query|body)\s*[:=]\s*\{[^}]*['"]([^'"]+)['"]"#).unwrap(),
            description: "Parameter definitions in request options".to_string(),
        });

        patterns.push(SearchPattern {
            breaking_type: BreakingType::PropertyRemoved,
            regex: Regex::new(r#"\.([a-zA-Z_][a-zA-Z0-9_]*)"#).unwrap(),
            description: "Property access patterns".to_string(),
        });

        patterns.push(SearchPattern {
            breaking_type: BreakingType::PropertyRemoved,
            regex: Regex::new(r#"['"]([a-zA-Z_][a-zA-Z0-9_]*)['"]\s*[=:]"#).unwrap(),
            description: "Property definitions".to_string(),
        });

        patterns.push(SearchPattern {
            breaking_type: BreakingType::PropertyTypeChanged,
            regex: Regex::new(r#"(\.data|\.response|\.json\(\))"#).unwrap(),
            description: "Response data access patterns".to_string(),
        });

        patterns.push(SearchPattern {
            breaking_type: BreakingType::ParameterRequiredAdded,
            regex: Regex::new(r#"(if|let|const|var)\s+([a-zA-Z_][a-zA-Z0-9_]*)\s*[=:]"#).unwrap(),
            description: "Variable assignments that may be parameters".to_string(),
        });

        patterns
    }

    pub fn find_affected_code(&self, breaking_changes: &[BreakingChange]) -> Result<Vec<ClientCodeImpact>> {
        let mut impacts = Vec::new();

        for breaking_change in breaking_changes {
            let references = self.search_for_breaking_change(breaking_change)?;
            impacts.push(ClientCodeImpact {
                breaking_change: breaking_change.clone(),
                references,
            });
        }

        Ok(impacts)
    }

    fn search_for_breaking_change(&self, breaking_change: &BreakingChange) -> Result<Vec<ClientReference>> {
        let mut references = Vec::new();
        let search_terms = self.extract_search_terms(breaking_change);

        for entry in WalkDir::new(&self.code_dir)
            .into_iter()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_type().is_file())
            .filter(|e| {
                let path = e.path();
                self.file_extensions.iter().any(|ext| {
                    path.to_string_lossy().ends_with(ext)
                })
            })
        {
            let file_path = entry.path();
            let content = std::fs::read_to_string(file_path)?;
            let lines: Vec<&str> = content.lines().collect();

            for (line_idx, line) in lines.iter().enumerate() {
                for term in &search_terms {
                    if line.contains(term) {
                        let context_lines = Self::get_context(&lines, line_idx, 2);
                        references.push(ClientReference {
                            file_path: file_path.to_path_buf(),
                            line_number: line_idx + 1,
                            code_snippet: line.trim().to_string(),
                            matched_pattern: term.clone(),
                            context: context_lines,
                        });
                    }
                }

                for pattern in &self.patterns {
                    if self.pattern_matches_breaking_type(&pattern.breaking_type, &breaking_change.breaking_type) {
                        for caps in pattern.regex.captures_iter(line) {
                            if let Some(matched) = caps.get(0) {
                                let matched_str = matched.as_str();
                                if search_terms.iter().any(|t| matched_str.contains(t) || t.contains(matched_str)) {
                                    let context_lines = Self::get_context(&lines, line_idx, 2);
                                    references.push(ClientReference {
                                        file_path: file_path.to_path_buf(),
                                        line_number: line_idx + 1,
                                        code_snippet: line.trim().to_string(),
                                        matched_pattern: matched_str.to_string(),
                                        context: context_lines,
                                    });
                                }
                            }
                        }
                    }
                }
            }
        }

        references.sort_by(|a, b| a.file_path.cmp(&b.file_path).then(a.line_number.cmp(&b.line_number)));
        references.dedup_by(|a, b| a.file_path == b.file_path && a.line_number == b.line_number && a.code_snippet == b.code_snippet);

        Ok(references)
    }

    fn extract_search_terms(&self, breaking_change: &BreakingChange) -> Vec<String> {
        let mut terms = Vec::new();

        match &breaking_change.change.location {
            ChangeLocation::Path { path, method } => {
                terms.push(path.clone());
                if let Some(m) = method {
                    terms.push(m.clone());
                    terms.push(format!("{} {}", m.to_uppercase(), path));
                }
                
                let path_segments: Vec<&str> = path.split('/').filter(|s| !s.is_empty() && !s.starts_with('{')).collect();
                for seg in path_segments {
                    terms.push(seg.to_string());
                }
            }
            ChangeLocation::Parameter { path, method, param_name, in_param: _ } => {
                terms.push(param_name.clone());
                terms.push(path.clone());
                terms.push(method.clone());
                terms.push(format!("{}.{}", method, param_name));
            }
            ChangeLocation::RequestBody { path, method, .. } => {
                terms.push(path.clone());
                terms.push(method.clone());
                terms.push("requestBody".to_string());
                terms.push("body".to_string());
                terms.push("data".to_string());
            }
            ChangeLocation::Response { path, method, status } => {
                terms.push(path.clone());
                terms.push(method.clone());
                terms.push(status.clone());
                terms.push(format!("response {}", status));
            }
            ChangeLocation::Schema { schema_name, field } => {
                terms.push(schema_name.clone());
                if let Some(f) = field {
                    terms.push(f.clone());
                    terms.push(format!("{}.{}", schema_name, f));
                }
                
                let props = self.extract_property_names(&breaking_change.change.description);
                for p in props {
                    terms.push(p);
                }
            }
            ChangeLocation::Component { name, .. } => {
                terms.push(name.clone());
            }
        }

        let old_val = breaking_change.change.old_value.clone().unwrap_or_default();
        let new_val = breaking_change.change.new_value.clone().unwrap_or_default();
        
        for token in old_val.split_whitespace() {
            let clean = token.trim_matches(|c: char| !c.is_alphanumeric() && c != '_' && c != '/');
            if clean.len() > 2 {
                terms.push(clean.to_string());
            }
        }
        
        for token in new_val.split_whitespace() {
            let clean = token.trim_matches(|c: char| !c.is_alphanumeric() && c != '_' && c != '/');
            if clean.len() > 2 {
                terms.push(clean.to_string());
            }
        }

        terms.retain(|t| !t.is_empty() && t.len() > 1);
        terms.sort();
        terms.dedup();

        terms
    }

    fn extract_property_names(&self, description: &str) -> Vec<String> {
        let mut names = Vec::new();
        let re = Regex::new(r#"['"]([^'"]+)['"]"#).unwrap();
        for caps in re.captures_iter(description) {
            if let Some(name) = caps.get(1) {
                names.push(name.as_str().to_string());
            }
        }
        names
    }

    fn pattern_matches_breaking_type(&self, pattern_type: &BreakingType, breaking_type: &BreakingType) -> bool {
        match breaking_type {
            BreakingType::EndpointRemoved => {
                matches!(pattern_type, BreakingType::EndpointRemoved)
            }
            BreakingType::ParameterRemoved | BreakingType::ParameterRequiredAdded | BreakingType::ParameterTypeChanged => {
                matches!(pattern_type, BreakingType::ParameterRemoved | BreakingType::ParameterRequiredAdded)
            }
            BreakingType::PropertyRemoved | BreakingType::PropertyTypeChanged | BreakingType::PropertyRequiredAdded => {
                matches!(pattern_type, BreakingType::PropertyRemoved | BreakingType::PropertyTypeChanged)
            }
            BreakingType::ResponseRemoved | BreakingType::ResponseTypeChanged => {
                matches!(pattern_type, BreakingType::PropertyTypeChanged)
            }
            _ => true,
        }
    }

    fn get_context(lines: &[&str], current_idx: usize, context_lines: usize) -> String {
        let start = if current_idx >= context_lines {
            current_idx - context_lines
        } else {
            0
        };
        let end = std::cmp::min(current_idx + context_lines + 1, lines.len());
        
        let mut context = String::new();
        for i in start..end {
            let prefix = if i == current_idx { "> " } else { "  " };
            context.push_str(&format!("{}{:4}: {}\n", prefix, i + 1, lines[i]));
        }
        context
    }

    pub fn generate_impact_summary(impacts: &[ClientCodeImpact]) -> HashMap<String, usize> {
        let mut summary = HashMap::new();
        
        for impact in impacts {
            let count = impact.references.len();
            let key = format!("{:?}", impact.breaking_change.breaking_type);
            *summary.entry(key).or_insert(0) += count;
        }
        
        summary
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::breaking::{BreakingChange, BreakingType, Severity};
    use crate::diff::{Change, ChangeType, ChangeLocation};
    use tempfile::TempDir;
    use std::fs;

    fn create_test_breaking_change(location: ChangeLocation, breaking_type: BreakingType, description: &str) -> BreakingChange {
        BreakingChange {
            change: Change {
                path: "test.path".to_string(),
                change_type: ChangeType::Modified,
                old_value: Some("old".to_string()),
                new_value: Some("new".to_string()),
                description: description.to_string(),
                location,
            },
            breaking_type,
            severity: Severity::High,
            impact: "Test impact".to_string(),
            migration_advice: "Test advice".to_string(),
        }
    }

    #[test]
    fn test_search_terms_for_endpoint() {
        let locator = ClientLocator::new(".");
        let bc = create_test_breaking_change(
            ChangeLocation::Path {
                path: "/api/v1/users".to_string(),
                method: Some("get".to_string()),
            },
            BreakingType::EndpointRemoved,
            "Endpoint GET /api/v1/users has been removed",
        );

        let terms = locator.extract_search_terms(&bc);
        assert!(terms.contains(&"/api/v1/users".to_string()));
        assert!(terms.contains(&"get".to_string()));
        assert!(terms.contains(&"users".to_string()));
        assert!(terms.contains(&"GET /api/v1/users".to_string()));
    }

    #[test]
    fn test_search_terms_for_property() {
        let locator = ClientLocator::new(".");
        let bc = create_test_breaking_change(
            ChangeLocation::Schema {
                schema_name: "User".to_string(),
                field: Some("email".to_string()),
            },
            BreakingType::PropertyRemoved,
            "Property 'email' has been removed from User",
        );

        let terms = locator.extract_search_terms(&bc);
        assert!(terms.contains(&"User".to_string()));
        assert!(terms.contains(&"email".to_string()));
        assert!(terms.contains(&"User.email".to_string()));
    }

    #[test]
    fn test_search_terms_for_parameter() {
        let locator = ClientLocator::new(".");
        let bc = create_test_breaking_change(
            ChangeLocation::Parameter {
                path: "/users".to_string(),
                method: "get".to_string(),
                param_name: "limit".to_string(),
                in_param: "query".to_string(),
            },
            BreakingType::ParameterRequiredAdded,
            "Parameter 'limit' is now required",
        );

        let terms = locator.extract_search_terms(&bc);
        assert!(terms.contains(&"limit".to_string()));
        assert!(terms.contains(&"/users".to_string()));
        assert!(terms.contains(&"get".to_string()));
    }

    #[test]
    fn test_find_affected_code() {
        let tmp_dir = TempDir::new().unwrap();
        let code_file = tmp_dir.path().join("client.js");
        fs::write(&code_file, r#"
async function getUsers() {
    const response = await fetch('/api/v1/users');
    return response.json();
}

async function createUser(data) {
    const response = await fetch('/api/v1/users', {
        method: 'POST',
        body: JSON.stringify(data)
    });
    return response.json();
}

function getEmail(user) {
    return user.email;
}
"#).unwrap();

        let locator = ClientLocator::new(tmp_dir.path());
        
        let bc = create_test_breaking_change(
            ChangeLocation::Path {
                path: "/api/v1/users".to_string(),
                method: Some("get".to_string()),
            },
            BreakingType::EndpointRemoved,
            "Endpoint GET /api/v1/users has been removed",
        );

        let references = locator.search_for_breaking_change(&bc).unwrap();
        assert!(references.len() > 0);
        assert!(references.iter().any(|r| r.code_snippet.contains("fetch('/api/v1/users')")));
    }

    #[test]
    fn test_find_property_usage() {
        let tmp_dir = TempDir::new().unwrap();
        let code_file = tmp_dir.path().join("app.ts");
        fs::write(&code_file, r#"
interface User {
    id: number;
    name: string;
    email: string;
}

function printUser(user: User) {
    console.log(user.id);
    console.log(user.name);
    console.log(user.email);
}

const user: User = {
    id: 1,
    name: "Test",
    email: "test@example.com"
};
"#).unwrap();

        let locator = ClientLocator::new(tmp_dir.path());
        
        let bc = create_test_breaking_change(
            ChangeLocation::Schema {
                schema_name: "User".to_string(),
                field: Some("email".to_string()),
            },
            BreakingType::PropertyRemoved,
            "Property 'email' has been removed",
        );

        let references = locator.search_for_breaking_change(&bc).unwrap();
        assert!(references.len() > 0);
        assert!(references.iter().any(|r| r.code_snippet.contains("email")));
    }

    #[test]
    fn test_file_extension_filtering() {
        let tmp_dir = TempDir::new().unwrap();
        fs::write(tmp_dir.path().join("test.js"), "fetch('/users');").unwrap();
        fs::write(tmp_dir.path().join("test.txt"), "fetch('/users');").unwrap();
        fs::write(tmp_dir.path().join("test.py"), "requests.get('/users')").unwrap();

        let locator = ClientLocator::new(tmp_dir.path())
            .with_extensions(vec![".js".to_string()]);
        
        let bc = create_test_breaking_change(
            ChangeLocation::Path {
                path: "/users".to_string(),
                method: Some("get".to_string()),
            },
            BreakingType::EndpointRemoved,
            "Removed",
        );

        let references = locator.search_for_breaking_change(&bc).unwrap();
        for r in &references {
            assert_eq!(r.file_path.extension().unwrap(), "js");
        }
    }
}
