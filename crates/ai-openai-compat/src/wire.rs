use hotkey_ai::{BackendFailure, GenerateRequest, RawOutput};
use serde_json::{Value, json};

use crate::config::{Config, Constraint};

pub(crate) fn request_body(config: &Config, request: &GenerateRequest) -> String {
    let mut system = request.instructions.clone();
    if config.constraint == Constraint::Prompt {
        system.push_str("\n\nAnswer with only a JSON object matching this JSON Schema:\n");
        system.push_str(&request.schema.to_string());
    }
    let mut body = json!({
        "model": config.model,
        "messages": [
            {"role": "system", "content": system},
            {"role": "user", "content": request.input},
        ],
        "temperature": 0,
        "stream": false,
    });
    if config.constraint == Constraint::JsonSchema {
        body["response_format"] = json!({
            "type": "json_schema",
            "json_schema": {"name": "output", "strict": true, "schema": request.schema},
        });
    }
    body.to_string()
}

pub(crate) fn parse_response(text: &str) -> Result<RawOutput, BackendFailure> {
    let value: Value = serde_json::from_str(text).map_err(|_| BackendFailure::Protocol)?;
    value
        .pointer("/choices/0/message/content")
        .and_then(Value::as_str)
        .map(|content| RawOutput(content.to_owned()))
        .ok_or(BackendFailure::Protocol)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use std::time::Duration;

    use crate::endpoint::Endpoint;

    use super::*;

    fn config(constraint: Constraint) -> Config {
        let endpoint = Endpoint::parse("http://localhost:1/v1").unwrap();
        Config::new(endpoint, "deepseek-r1", Duration::from_secs(1)).with_constraint(constraint)
    }

    fn request() -> GenerateRequest {
        GenerateRequest {
            instructions: "Name the intent.".to_owned(),
            input: "hello".to_owned(),
            schema: json!({"type": "object"}),
        }
    }

    #[test]
    fn schema_constraint_uses_response_format() {
        let body: Value =
            serde_json::from_str(&request_body(&config(Constraint::JsonSchema), &request()))
                .unwrap();

        assert_eq!(body["model"], "deepseek-r1");
        assert_eq!(body["messages"][0]["content"], "Name the intent.");
        assert_eq!(body["messages"][1]["content"], "hello");
        assert_eq!(
            body["response_format"]["json_schema"]["schema"]["type"],
            "object"
        );
        assert_eq!(body["stream"], false);
    }

    #[test]
    fn prompt_constraint_inlines_the_schema() {
        let body: Value =
            serde_json::from_str(&request_body(&config(Constraint::Prompt), &request())).unwrap();

        assert!(body.get("response_format").is_none());
        let system = body["messages"][0]["content"].as_str().unwrap();
        assert!(system.starts_with("Name the intent."));
        assert!(system.contains(r#"{"type":"object"}"#));
    }

    #[test]
    fn reads_the_first_choice_content() {
        let text = r#"{"choices":[{"message":{"role":"assistant","content":"{\"a\":1}"}}]}"#;

        assert_eq!(parse_response(text), Ok(RawOutput("{\"a\":1}".to_owned())));
    }

    #[test]
    fn rejects_unexpected_shapes() {
        for text in [
            "not json",
            "{}",
            r#"{"choices":[]}"#,
            r#"{"choices":[{"message":{"content":null}}]}"#,
        ] {
            assert_eq!(
                parse_response(text),
                Err(BackendFailure::Protocol),
                "{text}"
            );
        }
    }
}
