// Import the clock trait - Purpose: Read the current time
use crate::clock_adapter::ClockAdapter;
// Import the graph types - Purpose: Load graphs and nodes
use crate::data_model::{GuardGraph, GuardNode, Stage};
// Import the DOT renderer - Purpose: Draw graphs
use crate::dot_format::dot_format_render;
// Import the error helpers - Purpose: Report bad input
use crate::error_model::{error_model_from_json, error_model_new, ErrorKind, GuardResult};
// Import the repeated key checker - Purpose: Refuse a repeated key before parsing
use crate::repeated_json_key_checking::repeated_json_key_checking_check;
// Import the graph loader - Purpose: Read guard graphs
use crate::graph::graph_load;
// Import the importer - Purpose: Read sketch files
use crate::importer::importer_import;
// Import the notifier trait - Purpose: Carry it in Services
use crate::notification_adapter::NotificationAdapter;
// Import the renderers - Purpose: Write outputs
use crate::output_format::{output_format_pretty, output_format_render_prometheus, output_format_render_text, output_format_sha256_hex};
// Import the policy loader - Purpose: Read policy files
use crate::policy::policy_load;
// Import the policy type - Purpose: Return policies
use crate::policy_model::PolicyFile;
// Import the report type - Purpose: Render reports
use crate::report_model::GuardReport;
// Import the SARIF renderer - Purpose: Write SARIF
use crate::sarif_format::sarif_format_render;
// Import the secret trait - Purpose: Carry it in Services
use crate::secret_adapter::SecretAdapter;
// Import the storage trait - Purpose: Read and write locations
use crate::storage_adapter::StorageAdapter;
// Import the time parser - Purpose: Read --current-time
use crate::time_stamp::time_stamp_parse;

// Define a structure called Services - Purpose: Carry the four boundaries so tests can swap in fakes
pub struct Services<'a> {
    // Declare the field storage - Purpose: Read and write files
    pub storage: &'a dyn StorageAdapter,
    // Declare the field secrets - Purpose: Resolve secret references
    pub secrets: &'a dyn SecretAdapter,
    // Declare the field notifier - Purpose: Deliver alerts
    pub notifier: &'a dyn NotificationAdapter,
    // Declare the field clock - Purpose: Read time and pause
    pub clock: &'a dyn ClockAdapter,
}

// Define a structure called Options - Purpose: Hold the flags every command accepts
pub struct Options {
    // Declare the field output_format - Purpose: Choose the rendering
    pub output_format: Option<String>,
    // Declare the field out - Purpose: Choose where output goes
    pub out: Option<String>,
    // Declare the field policy - Purpose: Name the policy file
    pub policy: Option<String>,
    // Declare the field current_time - Purpose: Give the core its only notion of time
    pub current_time: i64,
}

// Define a structure called CommandResult - Purpose: Hold what a command produced
pub struct CommandResult {
    // Declare the field exit_code - Purpose: Choose the process exit code
    pub exit_code: i32,
    // Declare the field text - Purpose: Hold the output text
    pub text: String,
    // Declare the field warnings - Purpose: Hold messages for standard error
    pub warnings: Vec<String>,
}

// Define a function called command_support_resolve_time with optional text and a clock - Purpose: Use --current-time when given and the clock otherwise
pub fn command_support_resolve_time(text: Option<&str>, clock: &dyn ClockAdapter) -> GuardResult<i64> {
    // Conditional block: Check whether a time was given - Purpose: Allow reproducible runs
    match text {
        // If given then parse it or refuse it - Purpose: Never guess
        Some(value) => time_stamp_parse(value).ok_or_else(|| error_model_new(ErrorKind::ConfigurationInvalid, "current-time is not a valid UTC instant", "current-time", "Write it like 2026-12-23T10:30:00Z")),
        // If absent then read the clock - Purpose: Use real time by default
        None => Ok(clock.clock_adapter_now_seconds()),
    }
}

// Define a function called command_support_load_nodes with services, a location, a format and a default stage - Purpose: Read nodes from a file or a folder of files and digest the bytes
pub fn command_support_load_nodes(services: &Services, location: &str, format: &str, stage: Stage) -> GuardResult<(Vec<GuardNode>, String)> {
    // Create a list called files holding the folder's files or the location itself - Purpose: Accept both files and folders
    let files = match services.storage.storage_adapter_list(location) { Ok(names) if !names.is_empty() => names, _ => vec![location.to_string()] };
    // Create the node list and the byte list - Purpose: Collect input and digest it
    let (mut nodes, mut all_bytes) = (Vec::new(), Vec::new());
    // Loop block: For each file in sorted order - Purpose: Import each one
    for file in &files {
        // Read the file - Purpose: Get its bytes
        let bytes = services.storage.storage_adapter_read(file)?;
        // Import its nodes - Purpose: Turn bytes into nodes
        nodes.extend(importer_import(&bytes, format, stage, file)?);
        // Add the bytes to the digest input - Purpose: Digest every input byte
        all_bytes.extend(bytes);
    }
    // Return the nodes and the digest - Purpose: Hand them to the caller
    Ok((nodes, output_format_sha256_hex(&all_bytes)))
}

// Define a function called command_support_load_policy with services and options - Purpose: Read the policy file and digest it
pub fn command_support_load_policy(services: &Services, options: &Options) -> GuardResult<(PolicyFile, String)> {
    // Create a text variable called location or refuse - Purpose: Require a policy
    let location = options.policy.as_deref().ok_or_else(|| error_model_new(ErrorKind::ConfigurationInvalid, "This command needs the policy flag", "policy", "Add --policy followed by the policy file location"))?;
    // Read the policy bytes - Purpose: Get the file
    let bytes = services.storage.storage_adapter_read(location)?;
    // Return the policy and its digest - Purpose: Hand them to the caller
    Ok((policy_load(&bytes, location)?, output_format_sha256_hex(&bytes)))
}

// Define a function called command_support_load_graph with services and a location - Purpose: Read and recheck a guard graph file
pub fn command_support_load_graph(services: &Services, location: &str) -> GuardResult<GuardGraph> {
    // Return the loaded graph - Purpose: Apply the same rules as build_graph
    graph_load(&services.storage.storage_adapter_read(location)?, location)
}

// Define a function called command_support_load_report with services and a location - Purpose: Read a guard report file
pub fn command_support_load_report(services: &Services, location: &str) -> GuardResult<GuardReport> {
    // Read the bytes - Purpose: Get the file
    let bytes = services.storage.storage_adapter_read(location)?;
    // Refuse a repeated key first - Purpose: Never let the last value silently win
    repeated_json_key_checking_check(&bytes, location)?;
    // Parse the report - Purpose: Reject malformed files
    let report: GuardReport = serde_json::from_slice(&bytes).map_err(|error| error_model_from_json(&error, location))?;
    // Refuse other files - Purpose: Name the expected schema
    if report.schema_name != "guard_report" { return Err(error_model_new(ErrorKind::SchemaInvalid, "schema_name must be guard_report", location, "Use a file written by check, shadow_diff, evaluate or simulate")); }
    // Return the report - Purpose: Hand it to the caller
    Ok(report)
}

// Define a function called command_support_render_report with a report, a format and an optional graph - Purpose: Write a report in the chosen open format
pub fn command_support_render_report(report: &GuardReport, format: &str, graph: Option<&GuardGraph>) -> GuardResult<String> {
    // Conditional block: Choose by format - Purpose: Support the open formats
    match format {
        // If json then write canonical JSON - Purpose: Give machines the full report
        "json" => Ok(output_format_pretty(report)),
        // If text then write the summary - Purpose: Give people a short answer
        "text" => Ok(output_format_render_text(report)),
        // If sarif then write SARIF - Purpose: Feed code review tools
        "sarif" => Ok(output_format_pretty(&sarif_format_render(report))),
        // If prometheus then write gauges - Purpose: Feed dashboards
        "prometheus" => Ok(output_format_render_prometheus(report)),
        // If dot then draw the graph or ask for one - Purpose: Draw the blast radius
        "dot" => graph.map(|item| dot_format_render(item, Some(report))).ok_or_else(|| error_model_new(ErrorKind::ConfigurationInvalid, "The dot format needs a graph", "output-format", "Add --graph")),
        // Otherwise refuse - Purpose: Say which formats exist
        other => Err(error_model_new(ErrorKind::ConfigurationInvalid, &format!("Unknown output format {}", other), "output-format", "Use json, dot, sarif, text or prometheus")),
    }
}

// Define a function called command_support_finish with services, options, an exit code, text and warnings - Purpose: Write the output to --out when asked or hand it back for standard output
pub fn command_support_finish(services: &Services, options: &Options, exit_code: i32, text: String, warnings: Vec<String>) -> GuardResult<CommandResult> {
    // Conditional block: If an output location was given then perform the following actions - Purpose: Write the file instead of printing
    if let Some(location) = &options.out {
        // Write the text atomically - Purpose: Save the output
        services.storage.storage_adapter_write(location, text.as_bytes())?;
        // Return an empty text - Purpose: Print nothing to standard output
        return Ok(CommandResult { exit_code, text: String::new(), warnings });
    }
    // Return the text - Purpose: Print it to standard output
    Ok(CommandResult { exit_code, text, warnings })
}
