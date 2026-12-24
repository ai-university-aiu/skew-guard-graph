// Import the node types - Purpose: Produce guard nodes
use crate::data_model::{data_model_normalize_node, GuardGraph, GuardNode, GuardNodeSet, Stage};
// Import the error helpers - Purpose: Report unreadable inputs
use crate::error_model::{error_model_from_json, error_model_new, ErrorKind, GuardResult};
// Import the repeated key checker - Purpose: Refuse a repeated key before parsing
use crate::repeated_json_key_checking::repeated_json_key_checking_check;
// Import the table reader - Purpose: Read generic summary tables
use crate::importer_csv::importer_csv_parse;
// Import the Prometheus reader - Purpose: Read histogram text
use crate::importer_prometheus::importer_prometheus_parse;
// Import the TensorFlow Data Validation reader - Purpose: Read statistics files
use crate::importer_tensorflow::importer_tensorflow_parse;
// Import the sketch check - Purpose: Refuse bad sketches at the door
use crate::sketch::sketch_validate;

// Define a function called importer_detect_format with bytes - Purpose: Guess the format of an input file
pub fn importer_detect_format(bytes: &[u8]) -> &'static str {
    // Create a text variable called text - Purpose: Look at the content
    let text = String::from_utf8_lossy(bytes);
    // Create a text variable called head without leading space - Purpose: Find the first character
    let head = text.trim_start();
    // Conditional block: If the file is a JSON object then perform the following actions - Purpose: Tell native files from TensorFlow files
    if head.starts_with('{') {
        // Return the matching format name - Purpose: Pick the reader
        if head.contains("\"datasets\"") { "tensorflow_data_validation" } else { "native" }
    // Conditional block: Otherwise if the text has Prometheus buckets then perform the following actions - Purpose: Detect histogram text
    } else if head.contains("_bucket{") {
        // Return prometheus - Purpose: Pick the reader
        "prometheus"
    // Otherwise perform the following actions - Purpose: Fall back to the table reader
    } else {
        // Return csv - Purpose: Pick the reader
        "csv"
    }
}

// Define a function called importer_native with bytes and a location - Purpose: Read the tool's own node set or graph file
fn importer_native(bytes: &[u8], location: &str) -> GuardResult<Vec<GuardNode>> {
    // Refuse a repeated key first - Purpose: Never let the last value silently win
    repeated_json_key_checking_check(bytes, location)?;
    // Parse the bytes as JSON - Purpose: Look at the schema name
    let value: serde_json::Value = serde_json::from_slice(bytes).map_err(|error| error_model_from_json(&error, location))?;
    // Conditional block: Choose by schema name - Purpose: Accept the two native schemas
    match value.get("schema_name").and_then(|name| name.as_str()) {
        // If guard_node_set then return its nodes - Purpose: Read a plain node list
        Some("guard_node_set") => Ok(serde_json::from_value::<GuardNodeSet>(value).map_err(|error| error_model_from_json(&error, location))?.nodes),
        // If guard_graph then return its nodes - Purpose: Read the nodes of a graph
        Some("guard_graph") => Ok(serde_json::from_value::<GuardGraph>(value).map_err(|error| error_model_from_json(&error, location))?.nodes),
        // Otherwise return a schema_invalid error - Purpose: Refuse other files
        _ => Err(error_model_new(ErrorKind::SchemaInvalid, "schema_name must be guard_node_set or guard_graph", location, "Use a file written for one of the native schemas")),
    }
}

// Define a function called importer_import with bytes, a format name, a default stage and a location - Purpose: Turn any supported file into validated guard nodes
pub fn importer_import(bytes: &[u8], format: &str, default_stage: Stage, location: &str) -> GuardResult<Vec<GuardNode>> {
    // Create a text variable called chosen - Purpose: Resolve the format name
    let chosen = if format == "auto" { importer_detect_format(bytes) } else { format };
    // Create a helper called text decoding the bytes - Purpose: Read text formats
    let text = || String::from_utf8_lossy(bytes).to_string();
    // Conditional block: Pick the reader - Purpose: Support the named formats
    let mut nodes = match chosen {
        // If native then use the native reader - Purpose: Read the tool's own files
        "native" => importer_native(bytes, location)?,
        // If csv then use the table reader - Purpose: Read tables from Spark, dbt and scikit-learn jobs
        "csv" => importer_csv_parse(&text(), default_stage, location)?,
        // If prometheus then use the histogram reader - Purpose: Read Prometheus histogram text
        "prometheus" => importer_prometheus_parse(&text(), default_stage, location)?,
        // If TensorFlow Data Validation then use its reader - Purpose: Read statistics files
        "tensorflow_data_validation" | "tfdv" => importer_tensorflow_parse(bytes, default_stage, location)?,
        // Otherwise return a configuration_invalid error - Purpose: Say honestly which formats exist
        other => return Err(error_model_new(ErrorKind::ConfigurationInvalid, &format!("The input format {} is not supported (WhyLogs and Evidently readers are NOT BUILT in version 0.1.0)", other), location, "Use auto, native, csv, prometheus or tensorflow_data_validation")),
    };
    // Loop block: For each node - Purpose: Fill derived fields and validate
    for node in nodes.iter_mut() {
        // Fill the identifier and sample count - Purpose: Keep nodes consistent
        data_model_normalize_node(node);
        // Validate the sketch - Purpose: Refuse bad sketches early
        sketch_validate(&node.distribution_sketch, &format!("{} feature {}", location, node.feature_identifier))?;
    }
    // Return the nodes - Purpose: Hand them to the caller
    Ok(nodes)
}
