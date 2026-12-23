// Import the error helpers - Purpose: Report unknown schema names
use crate::error_model::{error_model_new, ErrorKind, GuardResult};

// Define the table of published schemas embedded in the program - Purpose: Serve the schemas without any file access
const SCHEMA_REGISTRY_TABLE: [(&str, &str); 15] = [
    // Add the schema alert_route to the table - Purpose: Publish it from the program itself
    ("alert_route", include_str!("../schemas/alert_route.schema.json")),
    // Add the schema distribution_sketch to the table - Purpose: Publish it from the program itself
    ("distribution_sketch", include_str!("../schemas/distribution_sketch.schema.json")),
    // Add the schema error_report to the table - Purpose: Publish it from the program itself
    ("error_report", include_str!("../schemas/error_report.schema.json")),
    // Add the schema feature_finding to the table - Purpose: Publish it from the program itself
    ("feature_finding", include_str!("../schemas/feature_finding.schema.json")),
    // Add the schema guard_alert to the table - Purpose: Publish it from the program itself
    ("guard_alert", include_str!("../schemas/guard_alert.schema.json")),
    // Add the schema guard_edge to the table - Purpose: Publish it from the program itself
    ("guard_edge", include_str!("../schemas/guard_edge.schema.json")),
    // Add the schema guard_graph to the table - Purpose: Publish it from the program itself
    ("guard_graph", include_str!("../schemas/guard_graph.schema.json")),
    // Add the schema guard_node to the table - Purpose: Publish it from the program itself
    ("guard_node", include_str!("../schemas/guard_node.schema.json")),
    // Add the schema guard_node_set to the table - Purpose: Publish it from the program itself
    ("guard_node_set", include_str!("../schemas/guard_node_set.schema.json")),
    // Add the schema guard_report to the table - Purpose: Publish it from the program itself
    ("guard_report", include_str!("../schemas/guard_report.schema.json")),
    // Add the schema model_reference to the table - Purpose: Publish it from the program itself
    ("model_reference", include_str!("../schemas/model_reference.schema.json")),
    // Add the schema policy_file to the table - Purpose: Publish it from the program itself
    ("policy_file", include_str!("../schemas/policy_file.schema.json")),
    // Add the schema shadow_observation_batch to the table - Purpose: Publish it from the program itself
    ("shadow_observation_batch", include_str!("../schemas/shadow_observation_batch.schema.json")),
    // Add the schema threshold_policy to the table - Purpose: Publish it from the program itself
    ("threshold_policy", include_str!("../schemas/threshold_policy.schema.json")),
    // Add the schema waiver to the table - Purpose: Publish it from the program itself
    ("waiver", include_str!("../schemas/waiver.schema.json")),
];

// Define a function called schema_registry_names - Purpose: List every published schema name in sorted order
pub fn schema_registry_names() -> Vec<&'static str> {
    // Return the names - Purpose: Let users discover the schemas
    SCHEMA_REGISTRY_TABLE.iter().map(|(name, _)| *name).collect()
}

// Define a function called schema_registry_get with a name - Purpose: Return one published JSON Schema document
pub fn schema_registry_get(name: &str) -> GuardResult<&'static str> {
    // Conditional block: Look the name up - Purpose: Refuse unknown names
    match SCHEMA_REGISTRY_TABLE.iter().find(|(known, _)| *known == name) {
        // If found then return the schema text - Purpose: Serve it
        Some((_, text)) => Ok(text),
        // If unknown then return a configuration_invalid error - Purpose: Exit with code two as the Specification says
        None => Err(error_model_new(ErrorKind::ConfigurationInvalid, &format!("There is no schema called {}", name), "schema", "Run the schema command with no name to list the schemas")),
    }
}

// Define a function called schema_registry_check_header with a document and the expected schema name - Purpose: Reject a document that names another schema or version
pub fn schema_registry_check_header(value: &serde_json::Value, expected_name: &str) -> GuardResult<()> {
    // Create an optional text variable called name - Purpose: Read the declared schema name
    let name = value.get("schema_name").and_then(|item| item.as_str());
    // Create an optional text variable called version - Purpose: Read the declared schema version
    let version = value.get("schema_version").and_then(|item| item.as_str());
    // Conditional block: If the name or version differs then perform the following actions - Purpose: Refuse files this tool does not understand
    if name != Some(expected_name) || version != Some("1") {
        // Return a schema_invalid error - Purpose: Say what was expected
        return Err(error_model_new(ErrorKind::SchemaInvalid, &format!("The document must declare schema_name {} and schema_version 1", expected_name), "schema_name", "Use a file written for this schema"));
    }
    // Return success - Purpose: Accept the document
    Ok(())
}
