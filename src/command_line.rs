// Import the real clock - Purpose: Use real time by default
use crate::clock_adapter::SystemClock;
// Import the argument types - Purpose: Read the command line
use crate::command_arguments::{Cli, Commands};
// Import the gate commands - Purpose: Run them
use crate::command_gate::{command_gate_check, command_gate_evaluate, command_gate_shadow_diff, command_gate_simulate};
// Import the graph commands - Purpose: Run them
use crate::command_graph::{command_graph_blast_radius, command_graph_build, command_graph_dispatch, command_graph_render, command_graph_schema, command_graph_serve, command_graph_validate_policy};
// Import the shared types - Purpose: Build options and services
use crate::command_support::{command_support_resolve_time, CommandResult, Options, Services};
// Import the error helpers - Purpose: Map errors to exit codes
use crate::error_model::{error_model_exit_code, error_model_to_line, GuardResult};
// Import the real notifier - Purpose: Send real alerts
use crate::notification_adapter::HttpNotifier;
// Import the local secrets - Purpose: Resolve environment and file references
use crate::secret_adapter::LocalSecrets;
// Import the storage router - Purpose: Read and write local files and the cloud locations that are built
use crate::platform_storage::platform_storage_new;
// Import the parser trait - Purpose: Read the command line
use clap::Parser;

// Derive debug and comparison for the outcome - Purpose: Check outcomes in tests
#[derive(Debug, Clone, PartialEq)]
// Define a structure called Outcome - Purpose: Hold everything a run produced so tests can inspect it
pub struct Outcome {
    // Declare the field exit_code - Purpose: Hold the process exit code
    pub exit_code: i32,
    // Declare the field standard_output - Purpose: Hold what is printed to standard output
    pub standard_output: String,
    // Declare the field standard_error - Purpose: Hold what is printed to standard error
    pub standard_error: String,
}

// Define a function called command_line_dispatch with the parsed command line, services and options - Purpose: Call the library function for the chosen command
fn command_line_dispatch(cli: &Cli, services: &Services, options: &Options) -> GuardResult<CommandResult> {
    // Conditional block: Choose by command - Purpose: Keep the program a thin shell over the library
    match &cli.command {
        // If build_graph then call it - Purpose: Build the graph
        Commands::BuildGraph(arguments) => command_graph_build(services, options, arguments),
        // If check then call it - Purpose: Run the gate
        Commands::Check(arguments) => command_gate_check(services, options, arguments),
        // If shadow_diff then call it - Purpose: Score mirrored traffic
        Commands::ShadowDiff(arguments) => command_gate_shadow_diff(services, options, arguments),
        // If evaluate then call it - Purpose: Judge a window
        Commands::Evaluate(arguments) => command_gate_evaluate(services, options, arguments),
        // If blast_radius then call it - Purpose: List victims
        Commands::BlastRadius(arguments) => command_graph_blast_radius(services, options, arguments),
        // If simulate then call it - Purpose: Run a drill
        Commands::Simulate(arguments) => command_gate_simulate(services, options, arguments),
        // If dispatch then call it - Purpose: Send alerts
        Commands::Dispatch(arguments) => command_graph_dispatch(services, options, arguments),
        // If validate_policy then call it - Purpose: Check the policy
        Commands::ValidatePolicy(arguments) => command_graph_validate_policy(services, options, arguments),
        // If render then call it - Purpose: Draw or write SARIF
        Commands::Render(arguments) => command_graph_render(services, options, arguments),
        // If serve then call it - Purpose: Report that it is not built
        Commands::Serve(arguments) => command_graph_serve(arguments),
        // If schema then call it - Purpose: Print schemas
        Commands::Schema(arguments) => command_graph_schema(services, options, arguments),
    }
}

// Define a function called command_line_run with the parsed command line and services - Purpose: Run one command and turn the result or error into an outcome
pub fn command_line_run(cli: &Cli, services: &Services) -> Outcome {
    // Create the current time or an error - Purpose: Give the core its only clock value
    let time = command_support_resolve_time(cli.current_time.as_deref(), services.clock);
    // Create the result by running the command - Purpose: Catch every error in one place
    let result = time.and_then(|current_time| { let options = Options { output_format: cli.output_format.clone(), out: cli.out.clone(), policy: cli.policy.clone(), current_time }; command_line_dispatch(cli, services, &options) });
    // Conditional block: Check whether the command succeeded - Purpose: Map errors to exit codes and short messages
    match result {
        // If it succeeded then return its output and warnings - Purpose: Print results
        Ok(done) => Outcome { exit_code: done.exit_code, standard_output: done.text, standard_error: done.warnings.iter().map(|line| format!("{}\n", line)).collect() },
        // If it failed then return the short error report on standard error - Purpose: Never print a stack trace
        Err(error) => Outcome { exit_code: error_model_exit_code(error.error_kind), standard_output: String::new(), standard_error: format!("{}\n", error_model_to_line(&error)) },
    }
}

// Define a function called command_line_execute with the argument list - Purpose: Parse the arguments, build the real adapters and run
pub fn command_line_execute(arguments: Vec<String>) -> Outcome {
    // Conditional block: Parse the arguments - Purpose: Report bad flags as errors
    let cli = match Cli::try_parse_from(arguments) {
        // If parsed then use it - Purpose: Run the command
        Ok(parsed) => parsed,
        // If not then return code two with the first line of the message, or help text with code zero - Purpose: Keep errors short
        Err(error) => return Outcome { exit_code: if error.use_stderr() { 2 } else { 0 }, standard_output: if error.use_stderr() { String::new() } else { error.to_string() }, standard_error: if error.use_stderr() { format!("{}\n", error.to_string().lines().next().unwrap_or("")) } else { String::new() } },
    };
    // Create the real adapters - Purpose: Use the open source path, plus any cloud adapters this build includes
    let (storage, secrets, notifier, clock) = (platform_storage_new(), LocalSecrets, HttpNotifier, SystemClock);
    // Return the outcome of the run - Purpose: Hand it to main
    command_line_run(&cli, &Services { storage: &storage, secrets: &secrets, notifier: &notifier, clock: &clock })
}
