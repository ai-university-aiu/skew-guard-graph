// Import the enums - Purpose: Branch on levels and verdicts
use crate::data_model::{Level, Verdict};
// Import the report type - Purpose: Render and digest reports
use crate::report_model::GuardReport;
// Import the serialization trait - Purpose: Turn any schema type into sorted JSON
use serde::Serialize;
// Import the SHA-256 hasher - Purpose: Compute digests with an open standard
use sha2::{Digest, Sha256};

// Define a function called output_format_sha256_hex with bytes - Purpose: Hash bytes with SHA-256 and write the digest in hexadecimal
pub fn output_format_sha256_hex(bytes: &[u8]) -> String {
    // Create a hasher - Purpose: Start the digest
    let mut hasher = Sha256::new();
    // Feed the bytes to the hasher - Purpose: Include them in the digest
    hasher.update(bytes);
    // Return the digest as lowercase hexadecimal text - Purpose: Give a readable, comparable value
    hasher.finalize().iter().map(|byte| format!("{:02x}", byte)).collect()
}

// Define a function called output_format_canonical_value with an item - Purpose: Convert a schema type into a JSON value whose keys are sorted
pub fn output_format_canonical_value<T: Serialize>(item: &T) -> serde_json::Value {
    // Return the item as a JSON value - Purpose: Let the value map sort the keys
    serde_json::to_value(item).unwrap_or(serde_json::Value::Null)
}

// Define a function called output_format_canonical_compact with a value - Purpose: Write canonical JSON with sorted keys and no extra spaces
pub fn output_format_canonical_compact(value: &serde_json::Value) -> String {
    // Return the compact text - Purpose: Give a stable text to hash
    serde_json::to_string(value).unwrap_or_default()
}

// Define a function called output_format_pretty with an item - Purpose: Write readable sorted-key JSON with a final newline
pub fn output_format_pretty<T: Serialize>(item: &T) -> String {
    // Create a text variable called text holding the indented JSON - Purpose: Make output readable
    let mut text = serde_json::to_string_pretty(&output_format_canonical_value(item)).unwrap_or_default();
    // Add a final newline - Purpose: End the file like a text file
    text.push('\n');
    // Return the text - Purpose: Hand it to the caller
    text
}

// Define a function called output_format_compute_report_digest with a report - Purpose: Digest the report content without identifiers, timestamps and platform labels
pub fn output_format_compute_report_digest(report: &GuardReport) -> String {
    // Create a variable called value holding the report as JSON - Purpose: Edit a copy
    let mut value = output_format_canonical_value(report);
    // Conditional block: If the report is an object then perform the following actions - Purpose: Remove the informational keys
    if let Some(map) = value.as_object_mut() {
        // Remove the keys that must never affect the digest - Purpose: Keep the digest the same on every platform
        for key in ["report_identifier", "report_digest", "tool_version", "created_at", "platform_label", "delivery_results"] { map.remove(key); }
        // Remove alert identifiers from every alert - Purpose: Keep identifiers out of the digest
        if let Some(serde_json::Value::Array(alerts)) = map.get_mut("alerts") { for alert in alerts { if let Some(inner) = alert.as_object_mut() { inner.remove("alert_identifier"); } } }
    }
    // Return the SHA-256 digest of the compact text - Purpose: Give the report digest
    output_format_sha256_hex(output_format_canonical_compact(&value).as_bytes())
}

// Define a function called output_format_render_text with a report - Purpose: Write a short plain-English summary for a person
pub fn output_format_render_text(report: &GuardReport) -> String {
    // Create a text variable called text with the verdict, kind and digest - Purpose: Start the summary
    let mut text = format!("Verdict: {:?}\nReport kind: {}\nReport digest: {}\n", report.verdict, report.report_kind, report.report_digest);
    // Loop block: For each finding that is not ok - Purpose: List what needs attention
    for finding in report.findings.iter().filter(|finding| finding.level != Level::Ok) {
        // Add the level and explanation - Purpose: Say it plainly
        text.push_str(&format!("{:?}: {}\n", finding.level, finding.explanation));
    }
    // Add a calm closing line on a pass - Purpose: Confirm that quiet means fine
    if report.verdict == Verdict::Pass { text.push_str("Nothing needs attention.\n"); }
    // Return the text - Purpose: Hand it to the caller
    text
}

// Define a function called output_format_render_prometheus with a report - Purpose: Write the skew gauges in the Prometheus text format
pub fn output_format_render_prometheus(report: &GuardReport) -> String {
    // Create a text variable called text with the two TYPE lines - Purpose: Declare the gauges
    let mut text = String::from("# TYPE skew_guard_graph_node_health_score gauge\n# TYPE skew_guard_graph_metric_value gauge\n");
    // Loop block: For each finding - Purpose: Write its gauges
    for finding in &report.findings {
        // Create a text variable called stage - Purpose: Label the sample
        let stage = finding.candidate_stage.map(|stage| format!("{:?}", stage).to_lowercase()).unwrap_or_else(|| "none".to_string());
        // Write the health gauge when the score is known - Purpose: Chart node health
        if let Some(score) = finding.node_health_score { text.push_str(&format!("skew_guard_graph_node_health_score{{feature=\"{}\",stage=\"{}\",metric=\"{}\"}} {}\n", finding.feature_identifier, stage, finding.metric, score)); }
        // Write the metric gauge - Purpose: Chart the skew value
        text.push_str(&format!("skew_guard_graph_metric_value{{feature=\"{}\",stage=\"{}\",metric=\"{}\"}} {}\n", finding.feature_identifier, stage, finding.metric, finding.observed_value));
    }
    // Return the text - Purpose: Hand it to the caller
    text
}
