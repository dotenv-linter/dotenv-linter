use std::{collections::HashMap, fmt, fs::File, io::BufReader, path::Path};

use regex::Regex;
use serde::{
    Deserialize,
    de::{Error as _, MapAccess, Visitor},
};

#[cfg(feature = "clap")]
pub mod clap;

#[derive(Deserialize, Default, Debug, Clone)]
pub struct DotEnvSchema {
    pub version: String,
    #[serde(default)]
    pub allow_other_keys: bool,
    #[serde(deserialize_with = "deserialize_entries")]
    pub entries: HashMap<String, SchemaEntry>,
}

#[derive(Deserialize, Default, Debug, Clone)]
#[serde(default)]
pub struct SchemaEntry {
    pub key: String,
    pub required: bool,
    #[serde(rename = "type")]
    pub value_type: SchemaValueType,
    #[serde(with = "serde_regex")]
    pub regex: Option<Regex>,
}

#[derive(Deserialize, Default, Debug, Clone)]
pub enum SchemaValueType {
    #[default]
    String,
    Integer,
    Float,
    Boolean,
    Url,
    Email,
}

impl DotEnvSchema {
    pub fn load<P: AsRef<Path>>(path: P) -> Result<Self, std::io::Error> {
        let file = File::open(path)?;
        let reader = BufReader::new(file);
        let read_schema: DotEnvSchema = serde_json::from_reader(reader)?;
        Ok(read_schema)
    }
}

/// Deserializes the schema entries and rejects duplicate keys.
///
/// A `HashMap` silently keeps only the last value when the input map contains
/// the same key twice, so a typo in a schema would go unnoticed. Instead of
/// accepting that, the visitor reports the duplicated key.
///
/// This replaces `serde_with::rust::maps_duplicate_key_is_error`. It was the
/// only use of `serde_with`, which pulls optional dependencies such as `chrono`
/// into `Cargo.lock`. Those are never compiled, but `cargo audit` still reports
/// them, so dropping the dependency keeps the audit output clean.
fn deserialize_entries<'de, D>(deserializer: D) -> Result<HashMap<String, SchemaEntry>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    struct EntriesVisitor;

    impl<'de> Visitor<'de> for EntriesVisitor {
        type Value = HashMap<String, SchemaEntry>;

        fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
            formatter.write_str("a map of schema entries")
        }

        fn visit_map<A>(self, mut map: A) -> Result<Self::Value, A::Error>
        where
            A: MapAccess<'de>,
        {
            let mut entries = HashMap::new();

            while let Some((key, entry)) = map.next_entry::<String, SchemaEntry>()? {
                if entries.contains_key(&key) {
                    return Err(A::Error::custom(format!(
                        "found duplicate key `{key}` in the schema entries"
                    )));
                }

                entries.insert(key, entry);
            }

            Ok(entries)
        }
    }

    deserializer.deserialize_map(EntriesVisitor)
}

pub enum ValidateResult {
    Valid,
    Invalid(SchemaValueType),
}

impl SchemaEntry {
    pub fn is_valid(&self, value: &str) -> ValidateResult {
        match self.value_type {
            SchemaValueType::String => {
                let Some(regex) = &self.regex else {
                    return ValidateResult::Valid;
                };

                if !regex.is_match(value) {
                    return ValidateResult::Invalid(SchemaValueType::String);
                };
            }
            SchemaValueType::Boolean => {
                if !matches!(
                    value,
                    "true"
                        | "false"
                        | "True"
                        | "False"
                        | "TRUE"
                        | "FALSE"
                        | "yes"
                        | "no"
                        | "YES"
                        | "NO"
                        | "1"
                        | "0"
                ) {
                    return ValidateResult::Invalid(SchemaValueType::Boolean);
                }
            }
            SchemaValueType::Integer => {
                if value.parse::<i32>().is_err() {
                    return ValidateResult::Invalid(SchemaValueType::Integer);
                }
            }
            SchemaValueType::Float => {
                if value.parse::<f32>().is_err() {
                    return ValidateResult::Invalid(SchemaValueType::Float);
                }
            }
            SchemaValueType::Email => {
                if !email_address::EmailAddress::is_valid(value) {
                    return ValidateResult::Invalid(SchemaValueType::Email);
                }
            }
            SchemaValueType::Url => {
                if url::Url::parse(value).is_err() {
                    return ValidateResult::Invalid(SchemaValueType::Url);
                }
            }
        }

        ValidateResult::Valid
    }
}

#[cfg(test)]
mod tests {
    use std::{
        fs::{self, File},
        io::Write,
    };

    use tempfile::tempdir;

    use super::{DotEnvSchema, SchemaEntry, SchemaValueType, ValidateResult};

    #[test]
    fn boolean_values() {
        let entry = SchemaEntry {
            value_type: SchemaValueType::Boolean,
            ..Default::default()
        };

        for value in [
            "true", "false", "True", "False", "TRUE", "FALSE", "yes", "no", "YES", "NO", "1", "0",
        ] {
            assert!(
                matches!(entry.is_valid(value), ValidateResult::Valid),
                "value: {value}"
            );
        }

        for value in ["tRuE", "y", "2", ""] {
            assert!(
                matches!(
                    entry.is_valid(value),
                    ValidateResult::Invalid(SchemaValueType::Boolean)
                ),
                "value: {value}"
            );
        }
    }

    #[test]
    fn create_file_schema() {
        let json = r#"{
            "version": "1.0.0",
            "entries": {
                "NAME": {
                    "type": "String"
                },
                "PORT": {
                    "type": "Integer"
                },
                "PRICE": {
                    "type": "Float"
                },
                "URL": {
                    "type": "Url"
                },
                "EMAIL":{
                    "type": "Email"
                },
                "FLAG":{
                    "type": "Boolean"
                }
            }
        }"#;
        // write the above json to a temp file
        let temp_dir = tempdir().expect("create temp dir");
        let file_path = temp_dir.path().join("schema.json");
        let schema = {
            let mut file = File::create(&file_path).expect("create file");
            file.write_all(json.as_bytes()).expect("write file");
            // load the schema from the file
            DotEnvSchema::load(&file_path)
        };
        fs::remove_file(&file_path).expect("remove file");
        assert!(schema.is_ok());
    }

    #[test]
    fn load_missing_file() {
        assert!(DotEnvSchema::load(std::path::Path::new("bad_file.json")).is_err());
    }

    #[test]
    fn create_bad_regex_file_schema() {
        let json = r#"{
            "version": "1.0.0",
            "entries": {
                "NAME": {
                    "type": "String",
                    "regex": "~[.."
                },
                "PORT": {
                    "type": "Integer"
                },
                "PRICE": {
                    "type": "Float"
                },
                "URL": {
                    "type": "Url"
                },
                "EMAIL":{
                    "type": "Email"
                },
                "FLAG":{
                    "type": "Boolean"
                }
            }
        }"#;
        // write the above json to a temp file
        let temp_dir = tempdir().expect("create temp dir");
        let file_path = temp_dir.path().join("schema.json");
        let schema = {
            let mut file = File::create(&file_path).expect("create file");
            file.write_all(json.as_bytes()).expect("write file");
            // load the schema from the file
            DotEnvSchema::load(&file_path)
        };
        fs::remove_file(&file_path).expect("remove file");
        assert!(schema.is_err());
    }

    #[test]
    fn create_bad_file_schema() {
        let json = r#"{
            "version": "1.0.0",
            bad:json
        }"#;
        // write the above json to a temp file
        let temp_dir = tempdir().expect("create temp dir");
        let file_path = temp_dir.path().join("schema.json");
        let schema = {
            let mut file = File::create(&file_path).expect("create file");
            file.write_all(json.as_bytes()).expect("write file");
            // load the schema from the file
            DotEnvSchema::load(&file_path)
        };
        fs::remove_file(&file_path).expect("remove file");
        assert!(schema.is_err());
    }
    #[test]
    fn test_dup_schema() {
        let json = r#"{
            "version": "1.0.0",
            "entries": {
                "NAME": {
                    "type": "String"
                },
                "NAME": {
                    "type": "String"
                },
                "PORT": {
                    "type": "Integer"
                },
                "PRICE": {
                    "type": "Float"
                },
                "URL": {
                    "type": "Url"
                },
                "EMAIL":{
                    "type": "Email"
                },
                "FLAG":{
                    "type": "Boolean"
                }
            }
        }"#;
        let error = serde_json::from_str::<DotEnvSchema>(json)
            .expect_err("duplicate keys must be rejected")
            .to_string();
        assert!(
            error.contains("found duplicate key `NAME` in the schema entries"),
            "unexpected error: {error}"
        );
    }
}
