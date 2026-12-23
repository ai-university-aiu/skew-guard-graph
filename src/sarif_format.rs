// Import the level type - Purpose: Choose SARIF levels
use crate::data_model::Level;
// Import the report type - Purpose: Read findings
use crate::report_model::GuardReport;
// Import the JSON macro and value - Purpose: Build the SARIF document
use serde_json::{json, Value};

// Define a function called sarif_format_render with a report - Purpose: Write one SARIF result per finding at warn level or above
pub fn sarif_format_render(report: &GuardReport) -> Value {
    // Create an empty list called results - Purpose: Collect the SARIF results
    let mut results: Vec<Value> = Vec::new();
    // Loop block: For each finding in report order - Purpose: Keep the output deterministic
    for finding in &report.findings {
        // Conditional block: Map the level to a SARIF level - Purpose: Use the words code review tools know
        let sarif_level = match finding.level {
            // If fail or hash_mismatch then use error - Purpose: Show blocking problems loudly
            Level::Fail | Level::HashMismatch => "error",
            // If warn or insufficient_data then use warning - Purpose: Show soft problems
            Level::Warn | Level::InsufficientData => "warning",
            // Otherwise skip the finding - Purpose: Report only warn and above
            _ => continue,
        };
        // Add the result with rule, level, message and the feature as location - Purpose: Let review tools show the annotation
        results.push(json!({"ruleId": finding.metric, "level": sarif_level, "message": {"text": finding.explanation}, "locations": [{"physicalLocation": {"artifactLocation": {"uri": finding.feature_identifier}}}]}));
    }
    // Return the SARIF document with one run - Purpose: Follow the SARIF 2.1.0 layout
    json!({"$schema": "https://json.schemastore.org/sarif-2.1.0.json", "version": "2.1.0", "runs": [{"tool": {"driver": {"name": "skew_guard_graph", "version": report.tool_version, "informationUri": "https://github.com/ai-university-aiu/skew-guard-graph"}}, "results": results}]})
}
