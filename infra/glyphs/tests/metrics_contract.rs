//! Holds the served metrics to the documented allowlist.

use std::collections::BTreeSet;
use std::time::Duration;

use glyphs::metrics::{BUCKETS, Gauges, Metrics};
use serde_json::Value;

const CONTRACT: &str = include_str!("../../../docs/services/glyphs-metrics.md");

fn rows(heading: &str) -> Vec<Vec<Vec<String>>> {
    let section = CONTRACT
        .split("\n## ")
        .find(|section| section.starts_with(heading))
        .expect("documented section");
    section
        .lines()
        .filter(|line| line.starts_with("| `"))
        .map(|line| {
            line.trim_matches('|')
                .split(" | ")
                .map(|cell| {
                    cell.split('`')
                        .skip(1)
                        .step_by(2)
                        .map(str::to_owned)
                        .collect()
                })
                .collect()
        })
        .collect()
}

fn keys(value: &Value) -> BTreeSet<String> {
    value.as_object().expect("object").keys().cloned().collect()
}

fn leaves(value: &Value, prefix: &str, out: &mut BTreeSet<String>) {
    match value {
        Value::Object(fields) if prefix != "totals" => {
            for (name, child) in fields {
                let path = if prefix.is_empty() {
                    name.clone()
                } else {
                    format!("{prefix}.{name}")
                };
                leaves(child, &path, out);
            }
        }
        _ => {
            out.insert(prefix.to_owned());
        }
    }
}

fn snapshot() -> Value {
    serde_json::to_value(Metrics::new().snapshot(Duration::ZERO, Gauges::default(), BUCKETS))
        .expect("snapshot serializes")
}

#[test]
fn every_top_level_field_and_gauge_is_documented() {
    let documented: BTreeSet<String> = rows("Fields").iter().map(|row| row[0][0].clone()).collect();
    let mut served = BTreeSet::new();
    leaves(&snapshot(), "", &mut served);
    assert_eq!(served, documented);
}

#[test]
fn every_counter_attribute_and_value_is_documented() {
    let counters = rows("Counters");
    let view = snapshot();
    assert_eq!(
        keys(&view["totals"]),
        counters.iter().map(|row| row[0][0].clone()).collect()
    );
    let mut columns = Vec::new();
    for row in &counters {
        let (total, attribute, values) = (&row[0][0], &row[1][0], &row[3]);
        columns.extend(values.iter().map(|value| format!("{attribute}:{value}")));
        let served: BTreeSet<String> = match &view["totals"][total] {
            Value::Array(pairs) => pairs
                .iter()
                .map(|pair| pair[0].as_str().expect("label").to_owned())
                .collect(),
            object => keys(object),
        };
        assert_eq!(served, values.iter().cloned().collect(), "{total}");
    }
    let served: BTreeSet<&str> = view["series"]["fields"]
        .as_array()
        .expect("fields")
        .iter()
        .map(|field| field.as_str().expect("column"))
        .collect();
    assert_eq!(served, columns.iter().map(String::as_str).collect());
}
