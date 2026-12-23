// Import the argument reading traits - Purpose: Read the command line with a well-known library
use clap::{Args, Parser, Subcommand};

// Derive the argument parser for the top-level structure - Purpose: Let clap read the command line
#[derive(Parser, Debug)]
// Name the program and describe it - Purpose: Give help text
#[command(name = "skew_guard_graph", version, about = "Scores feature health on a graph and gates releases on drift past a written policy")]
// Define a structure called Cli - Purpose: Hold the flags every command accepts plus the chosen command
pub struct Cli {
    // Declare the field command - Purpose: Hold the chosen subcommand
    #[command(subcommand)] pub command: Commands,
    // Declare the flag output-format - Purpose: Choose json, dot, sarif, text or prometheus
    #[arg(long, global = true)] pub output_format: Option<String>,
    // Declare the flag out - Purpose: Write the output to a location instead of standard output
    #[arg(long, global = true)] pub out: Option<String>,
    // Declare the flag policy - Purpose: Name the policy file location
    #[arg(long, global = true)] pub policy: Option<String>,
    // Declare the flag current-time - Purpose: Fix the clock for reproducible waiver checks
    #[arg(long, global = true)] pub current_time: Option<String>,
}

// Derive the subcommand parser - Purpose: Let clap read the command name
#[derive(Subcommand, Debug)]
// Define a list of commands - Purpose: Name the eleven commands
pub enum Commands {
    // Add the command build_graph - Purpose: Build and check a guard graph
    #[command(name = "build_graph")] BuildGraph(BuildGraphArguments),
    // Add the command check - Purpose: Run the pre-promotion gate
    #[command(name = "check")] Check(CheckArguments),
    // Add the command shadow_diff - Purpose: Score mirrored traffic
    #[command(name = "shadow_diff")] ShadowDiff(ShadowDiffArguments),
    // Add the command evaluate - Purpose: Judge a production window
    #[command(name = "evaluate")] Evaluate(EvaluateArguments),
    // Add the command blast_radius - Purpose: List models a feature can hurt
    #[command(name = "blast_radius")] BlastRadius(BlastRadiusArguments),
    // Add the command simulate - Purpose: Drill an injected drift
    #[command(name = "simulate")] Simulate(SimulateArguments),
    // Add the command dispatch - Purpose: Send the alerts of a report
    #[command(name = "dispatch")] Dispatch(DispatchArguments),
    // Add the command validate_policy - Purpose: Check a policy file
    #[command(name = "validate_policy")] ValidatePolicy(ValidatePolicyArguments),
    // Add the command render - Purpose: Draw a graph or write SARIF
    #[command(name = "render")] Render(RenderArguments),
    // Add the command serve - Purpose: Name the REST service, which is not built
    #[command(name = "serve")] Serve(ServeArguments),
    // Add the command schema - Purpose: Print published schemas
    #[command(name = "schema")] Schema(SchemaArguments),
}

// Derive the argument reader - Purpose: Read the build_graph flags
#[derive(Args, Debug)]
// Define a structure called BuildGraphArguments - Purpose: Hold the build_graph flags
pub struct BuildGraphArguments {
    // Declare the flag nodes - Purpose: Name the sketch files or folder
    #[arg(long)] pub nodes: String,
    // Declare the flag edges - Purpose: Name the edge definitions
    #[arg(long)] pub edges: Option<String>,
    // Declare the flag models - Purpose: Name the model references
    #[arg(long)] pub models: Option<String>,
    // Declare the flag graph-identifier - Purpose: Name the graph
    #[arg(long, default_value = "guard_graph")] pub graph_identifier: String,
}

// Derive the argument reader - Purpose: Read the check flags
#[derive(Args, Debug)]
// Define a structure called CheckArguments - Purpose: Hold the check flags
pub struct CheckArguments {
    // Declare the flag baseline - Purpose: Name the baseline location
    #[arg(long)] pub baseline: String,
    // Declare the flag candidate - Purpose: Name the candidate location
    #[arg(long)] pub candidate: String,
    // Declare the flag golden-slice-identifier - Purpose: Require the candidate to use that slice
    #[arg(long)] pub golden_slice_identifier: Option<String>,
    // Declare the flag baseline-format - Purpose: Choose the baseline importer
    #[arg(long, default_value = "auto")] pub baseline_format: String,
    // Declare the flag candidate-format - Purpose: Choose the candidate importer
    #[arg(long, default_value = "auto")] pub candidate_format: String,
    // Declare the flag fail-on-warning - Purpose: Make warnings fail the gate
    #[arg(long)] pub fail_on_warning: bool,
    // Declare the flag graph - Purpose: Add blast radii to alerts
    #[arg(long)] pub graph: Option<String>,
    // Declare the flag sarif-out - Purpose: Also write a SARIF file
    #[arg(long)] pub sarif_out: Option<String>,
    // Declare the flag dot-out - Purpose: Also write a DOT file
    #[arg(long)] pub dot_out: Option<String>,
}

// Derive the argument reader - Purpose: Read the shadow_diff flags
#[derive(Args, Debug)]
// Define a structure called ShadowDiffArguments - Purpose: Hold the shadow_diff flags
pub struct ShadowDiffArguments {
    // Declare the flag observations - Purpose: Name a shadow_observation_batch
    #[arg(long)] pub observations: Option<String>,
    // Declare the flag production-sketches - Purpose: Name production sketches
    #[arg(long)] pub production_sketches: Option<String>,
    // Declare the flag candidate-sketches - Purpose: Name candidate sketches
    #[arg(long)] pub candidate_sketches: Option<String>,
    // Declare the flag graph - Purpose: Add blast radii to alerts
    #[arg(long)] pub graph: Option<String>,
    // Declare the flag bin-count - Purpose: Set the histogram bins built from observations
    #[arg(long, default_value_t = 10)] pub bin_count: usize,
    // Declare the flag paired-tolerance - Purpose: Set how close paired numbers must be to agree
    #[arg(long, default_value_t = 0.0)] pub paired_tolerance: f64,
    // Declare the flag fail-on-warning - Purpose: Make warnings fail the gate
    #[arg(long)] pub fail_on_warning: bool,
}

// Derive the argument reader - Purpose: Read the evaluate flags
#[derive(Args, Debug)]
// Define a structure called EvaluateArguments - Purpose: Hold the evaluate flags
pub struct EvaluateArguments {
    // Declare the flag graph - Purpose: Name the guard graph
    #[arg(long)] pub graph: String,
    // Declare the flag window-location - Purpose: Name the production window
    #[arg(long)] pub window_location: String,
    // Declare the flag history - Purpose: Name the history folder
    #[arg(long)] pub history: String,
    // Declare the flag window-format - Purpose: Choose the window importer
    #[arg(long, default_value = "auto")] pub window_format: String,
    // Declare the flag dispatch - Purpose: Send alerts after evaluating
    #[arg(long)] pub dispatch: bool,
    // Declare the flag fail-on-warning - Purpose: Make warnings fail the gate
    #[arg(long)] pub fail_on_warning: bool,
}

// Derive the argument reader - Purpose: Read the blast_radius flags
#[derive(Args, Debug)]
// Define a structure called BlastRadiusArguments - Purpose: Hold the blast_radius flags
pub struct BlastRadiusArguments {
    // Declare the flag graph - Purpose: Name the guard graph
    #[arg(long)] pub graph: String,
    // Declare the flag feature, which may repeat - Purpose: Name the features to look up
    #[arg(long, required = true)] pub feature: Vec<String>,
    // Declare the flag stage - Purpose: Require the feature at that stage
    #[arg(long)] pub stage: Option<String>,
}

// Derive the argument reader - Purpose: Read the simulate flags
#[derive(Args, Debug)]
// Define a structure called SimulateArguments - Purpose: Hold the simulate flags
pub struct SimulateArguments {
    // Declare the flag graph - Purpose: Name the guard graph
    #[arg(long)] pub graph: String,
    // Declare the flag inject-drift - Purpose: Say what drift to inject
    #[arg(long)] pub inject_drift: String,
    // Declare the flag expect-verdict - Purpose: Turn the run into a drill
    #[arg(long)] pub expect_verdict: Option<String>,
}

// Derive the argument reader - Purpose: Read the dispatch flags
#[derive(Args, Debug)]
// Define a structure called DispatchArguments - Purpose: Hold the dispatch flags
pub struct DispatchArguments {
    // Declare the flag report - Purpose: Name the guard report
    #[arg(long)] pub report: String,
    // Declare the flag dry-run - Purpose: Show payloads without sending
    #[arg(long)] pub dry_run: bool,
    // Declare the flag history - Purpose: Remember sends for cooldowns
    #[arg(long)] pub history: Option<String>,
}

// Derive the argument reader - Purpose: Read the validate_policy flags
#[derive(Args, Debug)]
// Define a structure called ValidatePolicyArguments - Purpose: Hold the validate_policy flags
pub struct ValidatePolicyArguments {
    // Declare the flag graph - Purpose: Check patterns against the graph
    #[arg(long)] pub graph: Option<String>,
}

// Derive the argument reader - Purpose: Read the render flags
#[derive(Args, Debug)]
// Define a structure called RenderArguments - Purpose: Hold the render flags
pub struct RenderArguments {
    // Declare the flag graph - Purpose: Name the guard graph
    #[arg(long)] pub graph: String,
    // Declare the flag report - Purpose: Name the report to color by
    #[arg(long)] pub report: Option<String>,
}

// Derive the argument reader - Purpose: Read the serve flags
#[derive(Args, Debug)]
// Define a structure called ServeArguments - Purpose: Hold the serve flags
pub struct ServeArguments {
    // Declare the flag listen - Purpose: Name the address to listen on
    #[arg(long)] pub listen: Option<String>,
    // Declare the flag graph - Purpose: Name the guard graph
    #[arg(long)] pub graph: Option<String>,
    // Declare the flag history - Purpose: Name the history folder
    #[arg(long)] pub history: Option<String>,
    // Declare the flag evaluation-interval-seconds - Purpose: Set the evaluation timer
    #[arg(long)] pub evaluation_interval_seconds: Option<u64>,
}

// Derive the argument reader - Purpose: Read the schema flags
#[derive(Args, Debug)]
// Define a structure called SchemaArguments - Purpose: Hold the schema arguments
pub struct SchemaArguments {
    // Declare the optional schema name - Purpose: Choose one schema to print
    pub name: Option<String>,
}
