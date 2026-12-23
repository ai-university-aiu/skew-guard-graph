// Import the command runner - Purpose: Run commands in process
use skew_guard_graph::command_line::command_line_execute;

// Define a function called run with an argument list - Purpose: Run the program and return the exit code and both outputs
fn run(arguments: &[&str]) -> (i32, String, String) {
    // Create the argument list with the program name - Purpose: Mimic a real call
    let mut full = vec!["skew_guard_graph".to_string()];
    // Add the arguments - Purpose: Build the command
    full.extend(arguments.iter().map(|item| item.to_string()));
    // Create the outcome - Purpose: Run it
    let outcome = command_line_execute(full);
    // Return the three parts - Purpose: Hand them to the test
    (outcome.exit_code, outcome.standard_output, outcome.standard_error)
}

// Define a helper called fixture that builds a fixture path - Purpose: Find the files
fn fixture(name: &str) -> String { format!("{}/conformance/{}", env!("CARGO_MANIFEST_DIR"), name) }

// Mark the next function as a test - Purpose: Let cargo run it
#[test]
// Define a test - Purpose: Check input errors
fn unknown_feature_unknown_schema_and_bad_flags_exit_two() {
    // Create the graph path - Purpose: Use a real graph
    let graph = fixture("fixture_blast_radius_diamond/graph.json");
    // Check an unknown feature exits two - Purpose: Match the Specification
    assert_eq!(run(&["blast_radius", "--graph", &graph, "--feature", "nope"]).0, 2);
    // Check an unknown schema exits two - Purpose: Match the Specification
    assert_eq!(run(&["schema", "no_such_schema"]).0, 2);
    // Check missing flags exit two - Purpose: Report configuration errors
    assert_eq!(run(&["check"]).0, 2);
    // Check a missing policy flag exits two - Purpose: Report configuration errors
    assert_eq!(run(&["check", "--baseline", "a", "--candidate", "b"]).0, 2);
    // Check an unreadable policy exits three - Purpose: Report unreadable locations
    assert_eq!(run(&["check", "--baseline", "a", "--candidate", "b", "--policy", "missing.json"]).0, 3);
}

// Mark the next function as a test - Purpose: Let cargo run it
#[test]
// Define a test - Purpose: Check storage errors
fn unreadable_locations_and_unbuilt_adapters_exit_three_with_a_short_message() {
    // Create the outcome for a missing file - Purpose: Check it
    let (code, out, err) = run(&["validate_policy", "--policy", "/definitely/not/here.json"]);
    // Check exit three and no output - Purpose: Match the Specification
    assert_eq!((code, out.is_empty()), (3, true));
    // Check one short JSON line and no stack trace - Purpose: Match the error rules
    assert!(err.contains("location_unreadable") && !err.contains("panicked") && err.lines().count() == 1);
    // Create the outcome of writing to a cloud location, using a form with no bucket when the adapter is built so that no network call can happen - Purpose: Check the honest refusal
    let (code, _, err) = run(&["schema", "--out", if cfg!(feature = "amazon_web_services") { "s3://" } else { "s3://bucket/x.json" }]);
    // Check exit three - Purpose: Never pretend a cloud adapter exists
    assert_eq!(code, 3);
    // Check the message says so plainly when the adapter is not built - Purpose: Be honest
    assert_eq!(err.contains("NOT BUILT"), !cfg!(feature = "amazon_web_services"));
    // Check serve exits three because it is not built - Purpose: Match the Specification
    assert_eq!(run(&["serve", "--listen", "127.0.0.1:0"]).0, 3);
}

// Mark the next function as a test - Purpose: Let cargo run it
#[test]
// Define a test - Purpose: Check one, zero and the warning flag
fn check_exit_codes_follow_the_gate_and_fail_on_warning() {
    // Create a helper called base that builds the arguments for a fixture - Purpose: Share them
    let base = |name: &str| vec!["check".to_string(), "--baseline".to_string(), fixture(&format!("{}/baseline.json", name)), "--candidate".to_string(), fixture(&format!("{}/candidate.json", name)), "--policy".to_string(), fixture(&format!("{}/policy.json", name)), "--current-time".to_string(), "2026-12-23T00:00:00Z".to_string()];
    // Create a helper called call that runs owned arguments - Purpose: Share the runner
    let call = |arguments: Vec<String>| { let borrowed: Vec<&str> = arguments.iter().map(|item| item.as_str()).collect(); run(&borrowed).0 };
    // Check the clean fixture exits zero - Purpose: Match the acceptance criterion
    assert_eq!(call(base("fixture_clean_pair")), 0);
    // Check the failing fixture exits one - Purpose: Match the acceptance criterion
    assert_eq!(call(base("fixture_psi_fail")), 1);
    // Check a warning exits zero - Purpose: Match the Specification
    assert_eq!(call(base("fixture_psi_warn")), 0);
    // Create the arguments again - Purpose: Add the flag
    let mut strict = base("fixture_psi_warn");
    // Add fail-on-warning - Purpose: Turn the warning into a failure
    strict.push("--fail-on-warning".to_string());
    // Check it now exits one - Purpose: Match the flag
    assert_eq!(call(strict), 1);
    // Check thin data exits zero - Purpose: Match the acceptance criterion
    assert_eq!(call(base("fixture_low_volume_suppression")), 0);
}

// Mark the next function as a test - Purpose: Let cargo run it
#[test]
// Define a test - Purpose: Check the drill rule
fn simulate_drill_exits_one_when_the_expected_verdict_is_wrong() {
    // Create the input paths - Purpose: Use real files
    let (graph, policy) = (fixture("fixture_simulation_income_shift/graph.json"), fixture("fixture_simulation_income_shift/policy.json"));
    // Create a helper called drill - Purpose: Try expectations
    let drill = |expected: &str| run(&["simulate", "--graph", &graph, "--policy", &policy, "--inject-drift", "feature=income,shift=+0.25", "--expect-verdict", expected, "--current-time", "2026-12-23T00:00:00Z"]).0;
    // Check the matching expectation exits zero and the wrong one exits one - Purpose: Match the Specification
    assert_eq!((drill("pass"), drill("fail")), (0, 1));
}

// Mark the next function as a test - Purpose: Let cargo run it
#[test]
// Define a test - Purpose: Check history recording
fn evaluate_writes_history_once_and_a_repeat_adds_nothing() {
    // Create a temporary folder path - Purpose: Hold history
    let folder = std::env::temp_dir().join(format!("skew_guard_graph_history_{}", std::process::id()));
    // Remove any old folder - Purpose: Start clean
    let _ = std::fs::remove_dir_all(&folder);
    // Create the input paths - Purpose: Use real files
    let (graph, window, policy) = (fixture("fixture_rolling_baseline_seasonal/graph.json"), fixture("fixture_rolling_baseline_seasonal/window.json"), fixture("fixture_rolling_baseline_seasonal/policy.json"));
    // Create a text variable called history - Purpose: Pass it
    let history = folder.to_string_lossy().to_string();
    // Create a helper called evaluate - Purpose: Run it twice
    let evaluate = || run(&["evaluate", "--graph", &graph, "--window-location", &window, "--policy", &policy, "--history", &history, "--current-time", "2026-12-23T00:00:00Z"]);
    // Create the first outcome - Purpose: Record the window
    let first = evaluate();
    // Count the history lines - Purpose: Check recording
    let lines_after_first = std::fs::read_to_string(folder.join("windows.jsonl")).unwrap().lines().count();
    // Create the second outcome - Purpose: Try to record again
    let second = evaluate();
    // Count the history lines again - Purpose: Check nothing was added
    let lines_after_second = std::fs::read_to_string(folder.join("windows.jsonl")).unwrap().lines().count();
    // Check one line each time - Purpose: Record each window once
    assert_eq!((lines_after_first, lines_after_second), (1, 1));
    // Check that with no earlier windows the fixed baseline alone fails and both answers are identical - Purpose: Match the both-mode rule and determinism
    assert!(first.1.contains("\"verdict\": \"fail\"") && first.1 == second.1);
    // Remove the temporary folder - Purpose: Leave no litter
    let _ = std::fs::remove_dir_all(&folder);
}
