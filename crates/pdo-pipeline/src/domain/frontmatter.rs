//! The frontmatter of a node's output: the YAML block at the head of its
//! artifact, which edges, switches and the completion gate read.

use std::collections::HashMap;

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct FrontmatterSchema {
    pub fields: HashMap<String, FieldSchema>,
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct FieldSchema {
    pub field_type: FieldType,
    pub allowed_values: Option<Vec<String>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(dead_code)]
pub enum FieldType {
    String,
    Int,
    Float,
    Bool,
    Enum,
}

#[derive(Debug, Clone, thiserror::Error)]
pub enum FrontmatterError {
    #[error("malformed YAML frontmatter: {0}")]
    MalformedYaml(String),
    #[error("field '{field}' has value '{value}' not in allowed values: {allowed:?}")]
    #[allow(dead_code)]
    EnumViolation {
        field: String,
        value: String,
        allowed: Vec<String>,
    },
}

pub fn parse_frontmatter(
    content: &str,
) -> Result<HashMap<String, serde_yaml::Value>, FrontmatterError> {
    let trimmed = content.trim_start();
    if !trimmed.starts_with("---") {
        return Ok(HashMap::new());
    }

    let after_first = &trimmed[3..];
    let end_pos = after_first
        .find("\n---")
        .or_else(|| after_first.find("\r\n---"));

    let yaml_block = match end_pos {
        Some(pos) => &after_first[..pos],
        None => return Ok(HashMap::new()),
    };

    let yaml_block = yaml_block.trim();
    if yaml_block.is_empty() {
        return Ok(HashMap::new());
    }

    let value: serde_yaml::Value = serde_yaml::from_str(yaml_block)
        .map_err(|e| FrontmatterError::MalformedYaml(e.to_string()))?;

    let Some(mapping) = value.as_mapping() else {
        return Ok(HashMap::new());
    };

    let mut fields = HashMap::new();
    for (key, val) in mapping {
        if let Some(k) = key.as_str() {
            fields.insert(k.to_string(), val.clone());
        }
    }

    Ok(fields)
}

#[allow(dead_code)]
pub fn validate_against_schema(
    fields: &HashMap<String, serde_yaml::Value>,
    schema: &FrontmatterSchema,
) -> Result<(), FrontmatterError> {
    for (field_name, field_schema) in &schema.fields {
        if let Some(value) = fields.get(field_name) {
            if let Some(ref allowed) = field_schema.allowed_values {
                let val_str = match value {
                    serde_yaml::Value::String(s) => s.clone(),
                    other => serde_yaml::to_string(other)
                        .unwrap_or_default()
                        .trim()
                        .to_string(),
                };
                if !allowed.contains(&val_str) {
                    return Err(FrontmatterError::EnumViolation {
                        field: field_name.clone(),
                        value: val_str,
                        allowed: allowed.clone(),
                    });
                }
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;

    #[test]
    fn parses_simple_frontmatter() {
        let content = "---\nverdict: PASS\nscore: 8\n---\n\n## Body\nSome content here.";
        let fields = parse_frontmatter(content).unwrap();
        assert_eq!(fields["verdict"], serde_yaml::Value::String("PASS".into()));
        assert_eq!(
            fields["score"],
            serde_yaml::Value::Number(serde_yaml::Number::from(8))
        );
    }

    #[test]
    fn a_text_without_a_closed_block_has_no_field() {
        for content in [
            "",
            "# Just a heading\n\nSome body text.",
            "---\nverdict: PASS\n\nBody without closing delimiter",
            "---\n---\n\nBody",
        ] {
            assert!(
                parse_frontmatter(content).unwrap().is_empty(),
                "{content:?}"
            );
        }
    }

    #[test]
    fn malformed_yaml_returns_error() {
        let content = "---\n{{invalid: yaml:::\n---\n\nBody";
        let err = parse_frontmatter(content).unwrap_err();
        assert!(matches!(err, FrontmatterError::MalformedYaml(_)));
    }

    #[test]
    fn only_a_declared_value_out_of_its_enum_is_refused() {
        let field = |field_type, allowed_values| FieldSchema {
            field_type,
            allowed_values,
        };
        let allowed = Some(vec!["PASS".into(), "FAIL".into()]);
        let schema = FrontmatterSchema {
            fields: HashMap::from([
                ("verdict".into(), field(FieldType::Enum, allowed)),
                ("comment".into(), field(FieldType::String, None)),
            ]),
        };
        let fields = |verdict: &str| -> HashMap<String, serde_yaml::Value> {
            HashMap::from([
                ("verdict".into(), verdict.into()),
                ("comment".into(), "anything goes".into()),
            ])
        };
        assert!(validate_against_schema(&HashMap::new(), &schema).is_ok());
        assert!(validate_against_schema(&fields("PASS"), &schema).is_ok());

        let err = validate_against_schema(&fields("MAYBE"), &schema).unwrap_err();
        assert!(
            matches!(err, FrontmatterError::EnumViolation { field, value, .. } if field == "verdict" && value == "MAYBE")
        );
    }

    #[test]
    fn frontmatter_with_leading_whitespace() {
        let content = "  ---\nverdict: FAIL\n---\n\nBody";
        let fields = parse_frontmatter(content).unwrap();
        assert_eq!(fields["verdict"], serde_yaml::Value::String("FAIL".into()));
    }
}
