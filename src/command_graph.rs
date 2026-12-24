// Import the blast radius - Purpose: Answer blast_radius
use crate::blast_radius::blast_radius_compute;
// Import the argument structures - Purpose: Read each command's flags
use crate::command_arguments::{BlastRadiusArguments, BuildGraphArguments, DispatchArguments, RenderArguments, SchemaArguments, ServeArguments, ValidatePolicyArguments};
// Import the shared helpers - Purpose: Share loading and output code
use crate::command_support::{command_support_finish, command_support_load_graph, command_support_load_nodes, command_support_load_policy, command_support_load_report, CommandResult, Options, Services};
// Import the graph types - Purpose: Read edges and models
use crate::data_model::{GuardEdge, ModelReference, Stage};
// Import the dispatcher - Purpose: Answer dispatch
use crate::dispatch::{dispatch_send_alerts, DispatchContext};
// Import the DOT renderer - Purpose: Answer render
use crate::dot_format::dot_format_render;
// Import the error helpers - Purpose: Report faults
use crate::error_model::{error_model_from_json, error_model_new, ErrorKind, GuardResult};
// Import the repeated key checker - Purpose: Refuse a repeated key before parsing
use crate::repeated_json_key_checking::repeated_json_key_checking_check;
// Import the graph builder - Purpose: Answer build_graph
use crate::graph::graph_build;
// Import the history store - Purpose: Remember sends
use crate::history_store::JsonLinesHistory;
// Import the writers - Purpose: Write JSON
use crate::output_format::{output_format_canonical_value, output_format_pretty};
// Import the policy functions - Purpose: Answer validate_policy
use crate::policy::{policy_expiring_warnings, policy_load, policy_validate};
// Import the SARIF renderer - Purpose: Answer render
use crate::sarif_format::sarif_format_render;
// Import the schema table - Purpose: Answer schema
use crate::schema_registry::{schema_registry_get, schema_registry_names};
// Import the JSON macro - Purpose: Write small documents
use serde_json::json;

// Define a function called command_graph_read_list with services, an optional location and a key - Purpose: Read a list from a file that is an array or an object holding the key
fn command_graph_read_list<T: for<'de> serde::Deserialize<'de>>(services: &Services, location: &Option<String>, key: &str) -> GuardResult<Vec<T>> {
    // Return an empty list when no location was given - Purpose: Make the file optional
    let Some(place) = location else { return Ok(Vec::new()); };
    // Read the file bytes - Purpose: Check them before parsing
    let bytes = services.storage.storage_adapter_read(place)?;
    // Refuse a repeated key first - Purpose: Never let the last value silently win
    repeated_json_key_checking_check(&bytes, place)?;
    // Parse the file - Purpose: Read the JSON
    let value: serde_json::Value = serde_json::from_slice(&bytes).map_err(|error| error_model_from_json(&error, place))?;
    // Create the list value - Purpose: Accept both layouts
    let list = if value.is_array() { value } else { value.get(key).cloned().unwrap_or(serde_json::Value::Null) };
    // Return the typed list - Purpose: Reject bad entries
    serde_json::from_value(list).map_err(|error| error_model_from_json(&error, place))
}

// Define a function called command_graph_build with services, options and the flags - Purpose: Build the guard graph
pub fn command_graph_build(services: &Services, options: &Options, arguments: &BuildGraphArguments) -> GuardResult<CommandResult> {
    // Load the nodes - Purpose: Read the sketches
    let (nodes, _) = command_support_load_nodes(services, &arguments.nodes, "auto", Stage::Train)?;
    // Load the edges - Purpose: Read the links
    let edges: Vec<GuardEdge> = command_graph_read_list(services, &arguments.edges, "edges")?;
    // Load the models - Purpose: Read the models
    let models: Vec<ModelReference> = command_graph_read_list(services, &arguments.models, "models")?;
    // Create a list called warnings of nodes with no owner - Purpose: Report graph rot
    let warnings: Vec<String> = nodes.iter().filter(|node| node.owner.is_empty()).map(|node| format!("warning: node {} @ {:?} has no owner", node.feature_identifier, node.stage)).collect();
    // Build and check the graph - Purpose: Reject cycles, duplicates and dangling links
    let graph = graph_build(&arguments.graph_identifier, nodes, edges, models)?;
    // Create the text as DOT or JSON - Purpose: Honor --output-format
    let text = if options.output_format.as_deref() == Some("dot") { dot_format_render(&graph, None) } else { output_format_pretty(&graph) };
    // Return the finished result - Purpose: Write or print the graph
    command_support_finish(services, options, 0, text, warnings)
}

// Define a function called command_graph_blast_radius with services, options and the flags - Purpose: List the models each feature can hurt
pub fn command_graph_blast_radius(services: &Services, options: &Options, arguments: &BlastRadiusArguments) -> GuardResult<CommandResult> {
    // Load the graph - Purpose: Walk it
    let graph = command_support_load_graph(services, &arguments.graph)?;
    // Create an empty list called results - Purpose: Collect the answers
    let mut results = Vec::new();
    // Loop block: For each feature asked about - Purpose: Answer each
    for feature in &arguments.feature {
        // Conditional block: If a stage was named then perform the following actions - Purpose: Require the node
        if let Some(stage) = &arguments.stage {
            // Refuse an unknown node - Purpose: Say exactly what is missing
            if !graph.nodes.iter().any(|node| node.node_identifier == format!("{}@{}", feature, stage)) { return Err(error_model_new(ErrorKind::ConfigurationInvalid, &format!("There is no node {}@{}", feature, stage), "stage", "Use a stage that the graph holds for the feature")); }
        }
        // Add the answer - Purpose: List the victims in fixed order
        results.push(json!({"feature_identifier": feature, "affected_models": output_format_canonical_value(&blast_radius_compute(&graph, feature)?)}));
    }
    // Create the text as lines or JSON - Purpose: Honor --output-format
    let text = if options.output_format.as_deref() == Some("text") { results.iter().map(|item| format!("{}: {}\n", item["feature_identifier"].as_str().unwrap_or(""), item["affected_models"].as_array().map(|list| list.iter().map(|model| model["model_identifier"].as_str().unwrap_or("").to_string()).collect::<Vec<_>>().join(", ")).unwrap_or_default())).collect() } else { output_format_pretty(&json!({"schema_name": "blast_radius_result", "schema_version": "1", "results": results})) };
    // Return the finished result - Purpose: Write or print it
    command_support_finish(services, options, 0, text, Vec::new())
}

// Define a function called command_graph_validate_policy with services, options and the flags - Purpose: List every problem in a policy file
pub fn command_graph_validate_policy(services: &Services, options: &Options, arguments: &ValidatePolicyArguments) -> GuardResult<CommandResult> {
    // Create a text variable called location - Purpose: Require the policy
    let location = options.policy.as_deref().ok_or_else(|| error_model_new(ErrorKind::ConfigurationInvalid, "validate_policy needs the policy flag", "policy", "Add --policy"))?;
    // Load the policy - Purpose: Read the file
    let policy = policy_load(&services.storage.storage_adapter_read(location)?, location)?;
    // Create an optional graph - Purpose: Check patterns against features
    let graph = arguments.graph.as_deref().map(|place| command_support_load_graph(services, place)).transpose()?;
    // Create the problem list - Purpose: Find every fault
    let problems = policy_validate(&policy, graph.as_ref(), options.current_time, false);
    // Create the warning list - Purpose: Warn about waivers about to expire
    let warnings = policy_expiring_warnings(&policy, options.current_time);
    // Create the report text - Purpose: Say plainly what is wrong
    let text = output_format_pretty(&json!({"schema_name": "policy_validation_report", "schema_version": "1", "valid": problems.is_empty(), "problems": output_format_canonical_value(&problems), "warnings": warnings}));
    // Return the result with exit code two when invalid - Purpose: Follow the Specification
    command_support_finish(services, options, if problems.is_empty() { 0 } else { 2 }, text, Vec::new())
}

// Define a function called command_graph_render with services, options and the flags - Purpose: Draw the graph or write SARIF
pub fn command_graph_render(services: &Services, options: &Options, arguments: &RenderArguments) -> GuardResult<CommandResult> {
    // Load the graph - Purpose: Draw it
    let graph = command_support_load_graph(services, &arguments.graph)?;
    // Create an optional report - Purpose: Color by health
    let report = arguments.report.as_deref().map(|place| command_support_load_report(services, place)).transpose()?;
    // Conditional block: Choose by format - Purpose: Support dot and sarif
    let text = match (options.output_format.as_deref().unwrap_or("dot"), &report) {
        // If dot then draw the graph - Purpose: Give a picture
        ("dot", _) => dot_format_render(&graph, report.as_ref()),
        // If sarif with a report then write SARIF - Purpose: Feed review tools
        ("sarif", Some(item)) => output_format_pretty(&sarif_format_render(item)),
        // Otherwise refuse - Purpose: Say what render can do
        _ => return Err(error_model_new(ErrorKind::ConfigurationInvalid, "render needs --output-format dot, or sarif together with --report", "output-format", "Use dot or sarif with a report")),
    };
    // Return the finished result - Purpose: Write or print it
    command_support_finish(services, options, 0, text, Vec::new())
}

// Define a function called command_graph_dispatch with services, options and the flags - Purpose: Send the alerts of a report
pub fn command_graph_dispatch(services: &Services, options: &Options, arguments: &DispatchArguments) -> GuardResult<CommandResult> {
    // Load the report - Purpose: Read its alerts
    let report = command_support_load_report(services, &arguments.report)?;
    // Load the policy - Purpose: Read the routes
    let (policy, _) = command_support_load_policy(services, options)?;
    // Create an optional history store - Purpose: Apply cooldowns across runs
    let mut history = arguments.history.as_ref().map(|folder| JsonLinesHistory { storage: services.storage, folder: folder.clone() });
    // Create the dispatch context - Purpose: Pass the boundaries
    let mut context = DispatchContext { policy: &policy, secrets: services.secrets, notifier: services.notifier, clock: services.clock, history: history.as_mut().map(|store| store as &mut dyn crate::history_store::HistoryStore), dry_run: arguments.dry_run };
    // Send the alerts - Purpose: Notify owners
    let (results, failed) = dispatch_send_alerts(&report.alerts, &mut context);
    // Create the result text - Purpose: Show one result per route
    let text = output_format_pretty(&json!({"schema_name": "delivery_report", "schema_version": "1", "delivery_results": output_format_canonical_value(&results)}));
    // Return the result with exit code four on failure - Purpose: Follow the Specification
    command_support_finish(services, options, if failed { 4 } else { 0 }, text, Vec::new())
}

// Define a function called command_graph_schema with services, options and the flags - Purpose: Print one schema or the list of names
pub fn command_graph_schema(services: &Services, options: &Options, arguments: &SchemaArguments) -> GuardResult<CommandResult> {
    // Create the text as one schema or the list - Purpose: Serve the schemas
    let text = match &arguments.name { Some(name) => schema_registry_get(name)?.to_string(), None => output_format_pretty(&json!({"schema_names": schema_registry_names()})) };
    // Return the finished result - Purpose: Write or print it
    command_support_finish(services, options, 0, text, Vec::new())
}

// Define a function called command_graph_serve with the flags - Purpose: Say honestly that the REST service is not built
pub fn command_graph_serve(_arguments: &ServeArguments) -> GuardResult<CommandResult> {
    // Return an error that maps to exit code three - Purpose: Never pretend a service exists
    Err(error_model_new(ErrorKind::LocationUnwritable, "The serve command and the REST interface are NOT BUILT in version 0.1.0", "serve", "Use the command line with --output-format json instead"))
}
