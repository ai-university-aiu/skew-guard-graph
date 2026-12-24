// Import the argument structures - Purpose: Read each command's flags
use crate::command_arguments::{CheckArguments, EvaluateArguments, ShadowDiffArguments, SimulateArguments};
// Import the shared helpers - Purpose: Share loading and output code
use crate::command_support::{command_support_finish, command_support_load_graph, command_support_load_nodes, command_support_load_policy, command_support_render_report, CommandResult, Options, Services};
// Import the shared types - Purpose: Name stages and verdicts
use crate::data_model::{GuardNode, Stage, Verdict};
// Import the dispatcher - Purpose: Send alerts after evaluate
use crate::dispatch::{dispatch_send_alerts, DispatchContext};
// Import the DOT renderer - Purpose: Write the optional DOT file
use crate::dot_format::dot_format_render;
// Import the error helpers - Purpose: Report faults
use crate::error_model::{error_model_from_json, error_model_new, ErrorKind, GuardResult};
// Import the repeated key checker - Purpose: Refuse a repeated key before parsing
use crate::repeated_json_key_checking::repeated_json_key_checking_check;
// Import the cycle finder - Purpose: Keep loaded graphs honest
use crate::graph::graph_find_cycle;
// Import the report builder - Purpose: Assemble reports
use crate::guard_report::{guard_report_build, guard_report_verdict, ReportInputs};
// Import the history store - Purpose: Keep windows
use crate::history_store::JsonLinesHistory;
// Import the hasher and pretty writer - Purpose: Digest inputs and write output
use crate::output_format::{output_format_pretty, output_format_sha256_hex};
// Import the validator - Purpose: Refuse broken policies before judging
use crate::policy::policy_validate;
// Import the report types - Purpose: Read batches
use crate::report_model::{GuardReport, ShadowBatch};
// Import the window evaluator - Purpose: Judge windows
use crate::runtime_evaluation::runtime_evaluation_run;
// Import the SARIF renderer - Purpose: Write the optional SARIF file
use crate::sarif_format::sarif_format_render;
// Import the header check - Purpose: Reject other documents
use crate::schema_registry::schema_registry_check_header;
// Import the shadow functions - Purpose: Build and score pairs
use crate::shadow_diff::{shadow_diff_build_sketches, shadow_diff_score};
// Import the simulation functions - Purpose: Run drills
use crate::simulation::{simulation_parse_drift, simulation_run};
// Import the sorted map - Purpose: Pass an empty rolling map
use std::collections::BTreeMap;

// Define a function called command_gate_policy with services, options and an optional graph - Purpose: Load a policy and refuse it when it is broken
fn command_gate_policy(services: &Services, options: &Options, graph: Option<&crate::data_model::GuardGraph>) -> GuardResult<(crate::policy_model::PolicyFile, String)> {
    // Load the policy - Purpose: Read the file
    let (policy, digest) = command_support_load_policy(services, options)?;
    // Refuse the first problem - Purpose: Never judge with a broken policy
    if let Some(problem) = policy_validate(&policy, graph, options.current_time, true).into_iter().next() { return Err(problem); }
    // Return the policy and digest - Purpose: Hand them to the caller
    Ok((policy, digest))
}

// Define a function called command_gate_output with services, options, a report, an optional graph and an exit code - Purpose: Render the report and finish
fn command_gate_output(services: &Services, options: &Options, report: &GuardReport, graph: Option<&crate::data_model::GuardGraph>, exit_code: i32) -> GuardResult<CommandResult> {
    // Create a text variable called format - Purpose: Default to JSON
    let format = options.output_format.clone().unwrap_or_else(|| "json".to_string());
    // Render the report - Purpose: Write it in the chosen format
    let text = command_support_render_report(report, &format, graph)?;
    // Return the finished result - Purpose: Write or print it
    command_support_finish(services, options, exit_code, text, Vec::new())
}

// Define a function called command_gate_check with services, options and the check flags - Purpose: Run the pre-promotion gate
pub fn command_gate_check(services: &Services, options: &Options, arguments: &CheckArguments) -> GuardResult<CommandResult> {
    // Create an optional graph - Purpose: Add blast radii when given
    let graph = arguments.graph.as_deref().map(|location| command_support_load_graph(services, location)).transpose()?;
    // Load the policy - Purpose: Know the limits
    let (policy, policy_digest) = command_gate_policy(services, options, None)?;
    // Load the baseline - Purpose: Know what training looked like
    let (baseline, baseline_digest) = command_support_load_nodes(services, &arguments.baseline, &arguments.baseline_format, Stage::Train)?;
    // Load the candidate - Purpose: Know what serving looks like
    let (candidate, candidate_digest) = command_support_load_nodes(services, &arguments.candidate, &arguments.candidate_format, Stage::Prod)?;
    // Conditional block: If a golden slice was named then perform the following actions - Purpose: Verify the candidate was computed on it
    if let Some(slice) = &arguments.golden_slice_identifier {
        // Refuse a candidate from another slice - Purpose: Compare like with like
        if candidate.iter().any(|node| node.slice_identifier.as_deref() != Some(slice.as_str())) { return Err(error_model_new(ErrorKind::SketchIncompatible, &format!("A candidate node was not computed on the golden slice {}", slice), "golden-slice-identifier", "Recompute the candidate sketches on the golden slice")); }
    }
    // Create the findings - Purpose: Judge every feature
    let findings = crate::pre_promotion_gate::pre_promotion_gate_evaluate_sets(&baseline, &candidate, &BTreeMap::new(), &policy, options.current_time)?;
    // Create the report - Purpose: Seal the result
    let report = guard_report_build(ReportInputs { report_kind: "pre_promotion", findings, graph: graph.as_ref(), policy_digest, baseline_digest, candidate_digest, fail_on_warning: arguments.fail_on_warning, shadow_disagreement: None });
    // Write the optional SARIF file - Purpose: Feed code review tools
    if let Some(location) = &arguments.sarif_out { services.storage.storage_adapter_write(location, output_format_pretty(&sarif_format_render(&report)).as_bytes())?; }
    // Write the optional DOT file - Purpose: Draw the blast radius
    if let (Some(location), Some(item)) = (&arguments.dot_out, &graph) { services.storage.storage_adapter_write(location, dot_format_render(item, Some(&report)).as_bytes())?; }
    // Return the rendered result - Purpose: Print or save the report
    command_gate_output(services, options, &report, graph.as_ref(), report.exit_code)
}

// Define a function called command_gate_shadow_diff with services, options and the flags - Purpose: Score mirrored traffic
pub fn command_gate_shadow_diff(services: &Services, options: &Options, arguments: &ShadowDiffArguments) -> GuardResult<CommandResult> {
    // Create an optional graph - Purpose: Add blast radii when given
    let graph = arguments.graph.as_deref().map(|location| command_support_load_graph(services, location)).transpose()?;
    // Load the policy - Purpose: Know the limits
    let (policy, policy_digest) = command_gate_policy(services, options, None)?;
    // Conditional block: If observations were given then perform the following actions - Purpose: Build sketches from pairs
    let (production, candidate, shares, digest) = if let Some(location) = &arguments.observations {
        // Read the batch - Purpose: Get the file
        let bytes = services.storage.storage_adapter_read(location)?;
        // Refuse a repeated key first - Purpose: Never let the last value silently win
        repeated_json_key_checking_check(&bytes, location)?;
        // Parse the JSON - Purpose: Check the header
        let value: serde_json::Value = serde_json::from_slice(&bytes).map_err(|error| error_model_from_json(&error, location))?;
        // Check the schema name - Purpose: Refuse other documents
        schema_registry_check_header(&value, "shadow_observation_batch")?;
        // Parse the batch - Purpose: Read the pairs
        let batch: ShadowBatch = serde_json::from_value(value).map_err(|error| error_model_from_json(&error, location))?;
        // Build the sketches - Purpose: Summarize the pairs
        let (left, right, shares) = shadow_diff_build_sketches(&batch, arguments.bin_count, arguments.paired_tolerance)?;
        // Keep the parts - Purpose: Continue
        (left, right, Some(shares), output_format_sha256_hex(&bytes))
    // Otherwise perform the following actions - Purpose: Read ready-made sketches
    } else {
        // Require both sketch locations - Purpose: Say what is missing
        let (Some(left), Some(right)) = (&arguments.production_sketches, &arguments.candidate_sketches) else { return Err(error_model_new(ErrorKind::ConfigurationInvalid, "Give --observations or both --production-sketches and --candidate-sketches", "arguments", "Add the missing flags")); };
        // Load production sketches - Purpose: Read the baseline side
        let (production, first) = command_support_load_nodes(services, left, "auto", Stage::Prod)?;
        // Load candidate sketches - Purpose: Read the candidate side
        let (candidate, second) = command_support_load_nodes(services, right, "auto", Stage::Shadow)?;
        // Keep the parts - Purpose: Continue
        (production, candidate, None, output_format_sha256_hex(format!("{}{}", first, second).as_bytes()))
    };
    // Score the divergence - Purpose: Judge each feature and modality
    let findings = shadow_diff_score(&production, &candidate, &policy, options.current_time)?;
    // Create the report - Purpose: Seal the result
    let report = guard_report_build(ReportInputs { report_kind: "shadow_diff", findings, graph: graph.as_ref(), policy_digest, baseline_digest: digest.clone(), candidate_digest: digest, fail_on_warning: arguments.fail_on_warning, shadow_disagreement: shares });
    // Return the rendered result - Purpose: Print or save the report
    command_gate_output(services, options, &report, graph.as_ref(), report.exit_code)
}

// Define a function called command_gate_simulate with services, options and the flags - Purpose: Predict a verdict without side effects
pub fn command_gate_simulate(services: &Services, options: &Options, arguments: &SimulateArguments) -> GuardResult<CommandResult> {
    // Load the graph - Purpose: Find the nodes and models
    let graph = command_support_load_graph(services, &arguments.graph)?;
    // Load the policy - Purpose: Know the limits
    let (policy, policy_digest) = command_gate_policy(services, options, None)?;
    // Parse the drift text - Purpose: Know what to inject
    let spec = simulation_parse_drift(&arguments.inject_drift)?;
    // Judge the drifted node - Purpose: Predict the outcome
    let findings = simulation_run(&graph, &policy, &spec, options.current_time)?;
    // Create the verdict - Purpose: Compare it with the expectation
    let verdict = guard_report_verdict(&findings);
    // Create a digest of the drift text - Purpose: Identify what was injected
    let digest = output_format_sha256_hex(arguments.inject_drift.as_bytes());
    // Create the report - Purpose: Seal the result
    let report = guard_report_build(ReportInputs { report_kind: "simulation", findings, graph: Some(&graph), policy_digest, baseline_digest: digest.clone(), candidate_digest: digest, fail_on_warning: false, shadow_disagreement: None });
    // Create a text variable called word - Purpose: Compare with --expect-verdict
    let word = match verdict { Verdict::Pass => "pass", Verdict::Warn => "warn", Verdict::Fail => "fail" };
    // Create the exit code, one only when the expectation fails - Purpose: Make the run a drill
    let exit_code = if arguments.expect_verdict.as_deref().is_some_and(|wanted| wanted != word) { 1 } else { 0 };
    // Return the rendered result - Purpose: Print or save the report
    command_gate_output(services, options, &report, Some(&graph), exit_code)
}

// Define a function called command_gate_window_nodes with services and the flags - Purpose: Load the production window
fn command_gate_window_nodes(services: &Services, arguments: &EvaluateArguments) -> GuardResult<(Vec<GuardNode>, String)> {
    // Return the nodes and digest - Purpose: Read the window
    command_support_load_nodes(services, &arguments.window_location, &arguments.window_format, Stage::Prod)
}

// Define a function called command_gate_evaluate with services, options and the flags - Purpose: Judge a production window against fixed and rolling baselines
pub fn command_gate_evaluate(services: &Services, options: &Options, arguments: &EvaluateArguments) -> GuardResult<CommandResult> {
    // Load the graph - Purpose: Find the training baseline and models
    let graph = command_support_load_graph(services, &arguments.graph)?;
    // Refuse a cyclic graph - Purpose: Keep blast radii finite
    if !graph_find_cycle(&graph).is_empty() { return Err(error_model_new(ErrorKind::GraphCycleDetected, "The graph has a cycle", "graph", "Rebuild the graph")); }
    // Load the policy - Purpose: Know the limits
    let (policy, policy_digest) = command_gate_policy(services, options, None)?;
    // Load the window - Purpose: Read the data
    let (window, digest) = command_gate_window_nodes(services, arguments)?;
    // Create the history store - Purpose: Read and record windows
    let mut history = JsonLinesHistory { storage: services.storage, folder: arguments.history.clone() };
    // Create the findings - Purpose: Judge the window
    let findings = runtime_evaluation_run(&mut history, &graph, &window, &format!("window-{}", &digest[..16]), &policy, options.current_time)?;
    // Create the report - Purpose: Seal the result
    let mut report = guard_report_build(ReportInputs { report_kind: "runtime_evaluation", findings, graph: Some(&graph), policy_digest, baseline_digest: output_format_sha256_hex(&serde_json::to_vec(&graph.nodes).unwrap_or_default()), candidate_digest: digest, fail_on_warning: arguments.fail_on_warning, shadow_disagreement: None });
    // Create a number variable called exit_code - Purpose: Possibly change it for failed delivery
    let mut exit_code = report.exit_code;
    // Conditional block: If dispatch was asked for then perform the following actions - Purpose: Send the alerts
    if arguments.dispatch {
        // Create the dispatch context - Purpose: Pass the boundaries
        let mut context = DispatchContext { policy: &policy, secrets: services.secrets, notifier: services.notifier, clock: services.clock, history: Some(&mut history), dry_run: false };
        // Send the alerts - Purpose: Notify owners
        let (results, failed) = dispatch_send_alerts(&report.alerts, &mut context);
        // Attach the results to the report - Purpose: Show delivery outcomes
        report.delivery_results = Some(results);
        // Use exit code four on failed delivery - Purpose: Leave the verdict unchanged
        if failed { exit_code = 4; }
    }
    // Return the rendered result - Purpose: Print or save the report
    command_gate_output(services, options, &report, Some(&graph), exit_code)
}
