// Compile this file only when a cloud feature is on - Purpose: Keep the default test run free of cloud code
#![cfg(feature = "cloud_storage")]

// Import the parser trait - Purpose: Build command lines in tests
use clap::Parser;
// Import the in-memory store - Purpose: Stand in for a cloud bucket without any network
use object_store::{memory::InMemory, path::Path as ObjectPath, ObjectStore, ObjectStoreExt, PutPayload};
// Import the command line type - Purpose: Parse arguments
use skew_guard_graph::command_arguments::Cli;
// Import the clock - Purpose: Build the services bundle
use skew_guard_graph::clock_adapter::SystemClock;
// Import the cloud adapter - Purpose: Read through the simulated store
use skew_guard_graph::cloud_storage::{cloud_storage_new, StoreFactory};
// Import the runner - Purpose: Run a command against the simulated cloud
use skew_guard_graph::command_line::command_line_run;
// Import the services bundle - Purpose: Pass the adapters
use skew_guard_graph::command_support::Services;
// Import the error result type - Purpose: Type the factory
use skew_guard_graph::error_model::GuardResult;
// Import the notifier and secrets - Purpose: Build the services bundle
use skew_guard_graph::{notification_adapter::HttpNotifier, secret_adapter::LocalSecrets};
// Import shared pointers - Purpose: Share the store with the factory
use std::sync::Arc;

// Define a function called run_policy_command with a document - Purpose: Put a policy in the simulated store and validate it through a gs location
fn run_policy_command(document: &str) -> (i32, String, String) {
    // Create the store - Purpose: Hold the object in memory
    let store = Arc::new(InMemory::new());
    // Put the policy in it - Purpose: Have something to read
    futures::executor::block_on(store.put(&ObjectPath::from("policy.json"), PutPayload::from(document.as_bytes().to_vec()))).unwrap();
    // Create the factory - Purpose: Every container gets the same store
    let for_factory = store.clone();
    // Build the factory - Purpose: Hand the store to the adapter
    let factory: StoreFactory = Box::new(move |_| -> GuardResult<Arc<dyn ObjectStore>> { Ok(for_factory.clone()) });
    // Create the adapter - Purpose: Use it as the services storage
    let cloud = cloud_storage_new(factory).unwrap();
    // Parse the command line - Purpose: Use the real parser
    let cli = Cli::try_parse_from(["skew_guard_graph", "validate_policy", "--policy", "gs://bucket/policy.json", "--current-time", "2026-12-23T00:00:00Z"]).unwrap();
    // Run it - Purpose: Get the outcome
    let outcome = command_line_run(&cli, &Services { storage: &cloud, secrets: &LocalSecrets, notifier: &HttpNotifier, clock: &SystemClock });
    // Return the parts - Purpose: Compare them
    (outcome.exit_code, outcome.standard_output, outcome.standard_error)
}

// Mark the next function as a test - Purpose: Let cargo run it
#[test]
// Define a test - Purpose: A policy with a repeated key is refused when read from a simulated gs location, and the same policy without the repeat is accepted
fn a_repeated_key_is_refused_through_the_simulated_cloud_store() {
    // Read the valid policy - Purpose: Use a real conformance policy
    let valid = std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("conformance/fixture_validate_policy_ok/policy.json")).unwrap();
    // Run the valid policy - Purpose: It must be accepted
    let (accepted_code, _, accepted_error) = run_policy_command(&valid);
    // Check acceptance - Purpose: Distinct keys pass
    assert_eq!((accepted_code, accepted_error.as_str()), (0, ""));
    // Plant a repeated key right after the first brace - Purpose: Make the document invalid
    let repeated = valid.replacen('{', "{\"maximum_waiver_days\": 1,", 1);
    // Run the repeated policy - Purpose: It must be refused
    let (code, output, error) = run_policy_command(&repeated);
    // Check the refusal - Purpose: Exit two, no output, the key named
    assert!(code == 2 && output.is_empty() && error.contains("repeats the key \\\"maximum_waiver_days\\\""), "{} {}", code, error);
}
