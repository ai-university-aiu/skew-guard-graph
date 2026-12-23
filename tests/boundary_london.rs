// Import the parser trait - Purpose: Build a command line in tests
use clap::Parser;
// Import the clock trait - Purpose: Fake it
use skew_guard_graph::clock_adapter::ClockAdapter;
// Import the command line type - Purpose: Parse arguments
use skew_guard_graph::command_arguments::Cli;
// Import the runner - Purpose: Run commands against fakes
use skew_guard_graph::command_line::command_line_run;
// Import the services bundle - Purpose: Pass the fakes
use skew_guard_graph::command_support::Services;
// Import the dispatcher - Purpose: Test it
use skew_guard_graph::dispatch::{dispatch_send_alerts, DispatchContext};
// Import the error helpers - Purpose: Fail fakes on purpose
use skew_guard_graph::error_model::{error_model_new, ErrorKind, GuardResult};
// Import the history store - Purpose: Test it
use skew_guard_graph::history_store::{HistoryStore, JsonLinesHistory, WindowRecord};
// Import the notifier trait - Purpose: Fake it
use skew_guard_graph::notification_adapter::NotificationAdapter;
// Import the policy type - Purpose: Build policies
use skew_guard_graph::policy_model::PolicyFile;
// Import the report types - Purpose: Reuse a recorded alert
use skew_guard_graph::report_model::GuardReport;
// Import the secret trait - Purpose: Fake it
use skew_guard_graph::secret_adapter::SecretAdapter;
// Import the storage trait - Purpose: Fake it
use skew_guard_graph::storage_adapter::StorageAdapter;
// Import the interior mutability cell - Purpose: Record calls through shared references
use std::cell::RefCell;
// Import the sorted map - Purpose: Hold fake files
use std::collections::BTreeMap;

// Define a hand-written fake storage that records every call - Purpose: Check the conversation with storage
struct MockStorage { files: RefCell<BTreeMap<String, Vec<u8>>>, calls: RefCell<Vec<String>> }

// Implement the storage trait for the fake - Purpose: Stand in for the file system
impl StorageAdapter for MockStorage {
    // Define the read ability - Purpose: Record and serve reads
    fn storage_adapter_read(&self, location: &str) -> GuardResult<Vec<u8>> {
        // Record the call - Purpose: Let tests check it
        self.calls.borrow_mut().push(format!("read:{}", location));
        // Return the bytes or an error - Purpose: Mimic a missing file
        self.files.borrow().get(location).cloned().ok_or_else(|| error_model_new(ErrorKind::LocationUnreadable, "missing in the fake", location, "none"))
    }
    // Define the write ability - Purpose: Record and keep writes
    fn storage_adapter_write(&self, location: &str, bytes: &[u8]) -> GuardResult<()> {
        // Record the call - Purpose: Let tests check it
        self.calls.borrow_mut().push(format!("write:{}", location));
        // Keep the bytes - Purpose: Let later reads see them
        self.files.borrow_mut().insert(location.to_string(), bytes.to_vec());
        // Return success - Purpose: Mimic a good write
        Ok(())
    }
    // Define the list ability - Purpose: Record and serve lists
    fn storage_adapter_list(&self, prefix: &str) -> GuardResult<Vec<String>> {
        // Record the call - Purpose: Let tests check it
        self.calls.borrow_mut().push(format!("list:{}", prefix));
        // Return the keys under the prefix - Purpose: Mimic a folder
        Ok(self.files.borrow().keys().filter(|name| name.starts_with(&format!("{}/", prefix))).cloned().collect())
    }
    // Define the exists ability that checks the fake files - Purpose: Mimic the file system
    fn storage_adapter_exists(&self, location: &str) -> bool { self.files.borrow().contains_key(location) }
}

// Define a fake secret store that records requests - Purpose: Prove a secret is requested once per use
struct MockSecrets { value: String, calls: RefCell<Vec<String>> }
// Implement the secret trait for the fake - Purpose: Stand in for the store
impl SecretAdapter for MockSecrets {
    // Define the resolve ability that records the reference and returns the fake value - Purpose: Count requests
    fn secret_adapter_resolve(&self, reference: &str) -> GuardResult<String> { self.calls.borrow_mut().push(reference.to_string()); Ok(self.value.clone()) }
}

// Define a fake notifier that fails its first calls on purpose - Purpose: Prove the retry rules
struct MockNotifier { calls: RefCell<Vec<String>>, failures_first: usize }
// Implement the notifier trait for the fake - Purpose: Stand in for the network
impl NotificationAdapter for MockNotifier {
    // Define the deliver ability - Purpose: Record and maybe fail
    fn notification_adapter_deliver(&self, url: &str, _body: &str) -> Result<(), String> {
        // Record the url - Purpose: Count attempts
        self.calls.borrow_mut().push(url.to_string());
        // Fail while within the failure budget - Purpose: Mimic a flaky service
        if self.calls.borrow().len() <= self.failures_first { Err("the service answered with status 503".to_string()) } else { Ok(()) }
    }
}

// Define a fake clock that records pauses and lets tests move time - Purpose: Prove growing delays and cooldowns without waiting
struct FakeClock { now: RefCell<i64>, pauses: RefCell<Vec<u64>> }
// Implement the clock trait for the fake - Purpose: Stand in for the system clock
impl ClockAdapter for FakeClock {
    // Define the now ability that returns the fake time - Purpose: Control time
    fn clock_adapter_now_seconds(&self) -> i64 { *self.now.borrow() }
    // Define the pause ability that records the delay - Purpose: Check the delays
    fn clock_adapter_pause_milliseconds(&self, milliseconds: u64) { self.pauses.borrow_mut().push(milliseconds); }
}

// Define a helper called recorded_report that reads a real recorded report - Purpose: Use a real alert
fn recorded_report() -> GuardReport { serde_json::from_str(&std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/conformance/fixture_psi_fail/expected_output.txt")).unwrap()).unwrap() }

// Define a helper called route_policy that builds a policy with one webhook route - Purpose: Test routing
fn route_policy(cooldown: u64) -> PolicyFile { serde_json::from_str(&format!("{{\"schema_name\":\"policy_file\",\"schema_version\":\"1\",\"alert_routes\":[{{\"route_identifier\":\"r\",\"channel\":\"webhook\",\"minimum_severity\":\"warn\",\"cooldown_seconds\":{},\"destination_reference\":\"environment:HOOK\"}}]}}", cooldown)).unwrap() }

// Define a helper called fakes that builds the three fakes - Purpose: Keep tests short
fn fakes(failures: usize, secret: &str) -> (MockSecrets, MockNotifier, FakeClock) { (MockSecrets { value: secret.to_string(), calls: RefCell::new(vec![]) }, MockNotifier { calls: RefCell::new(vec![]), failures_first: failures }, FakeClock { now: RefCell::new(1000), pauses: RefCell::new(vec![]) }) }

// Mark the next function as a test - Purpose: Let cargo run it
#[test]
// Define a test - Purpose: Prove the retry count, the delays and the failure flag
fn dispatch_retries_three_times_with_growing_delays_then_reports_failure() {
    // Create fakes that always fail - Purpose: Exhaust the retries
    let (secrets, notifier, clock) = fakes(99, "http://127.0.0.1:1/very-secret-path");
    // Create the policy and an alert - Purpose: Dispatch it
    let (policy, alert) = (route_policy(0), recorded_report().alerts[0].clone());
    // Create the context - Purpose: Pass the fakes
    let mut context = DispatchContext { policy: &policy, secrets: &secrets, notifier: &notifier, clock: &clock, history: None, dry_run: false };
    // Create the results - Purpose: Check them
    let (results, failed) = dispatch_send_alerts(&[alert], &mut context);
    // Check failure after three attempts - Purpose: Match requirement_alert_dispatch
    assert!(failed && results[0].status == "failed" && results[0].attempts == 3);
    // Check that exactly three calls were made - Purpose: Match the retry count
    assert_eq!(notifier.calls.borrow().len(), 3);
    // Check the growing delays - Purpose: Match one second then two
    assert_eq!(*clock.pauses.borrow(), vec![1000, 2000]);
    // Check that the secret was requested once - Purpose: Match the secret rule
    assert_eq!(secrets.calls.borrow().len(), 1);
    // Check that the secret value is nowhere in the results - Purpose: Match requirement_secret_safety
    assert!(!serde_json::to_string(&results).unwrap().contains("very-secret-path"));
}

// Mark the next function as a test - Purpose: Let cargo run it
#[test]
// Define a test - Purpose: Check partial failure
fn dispatch_succeeds_on_the_second_attempt_after_one_pause() {
    // Create fakes that fail once - Purpose: Test the retry
    let (secrets, notifier, clock) = fakes(1, "http://localhost:9/hook");
    // Create the policy and an alert - Purpose: Dispatch it
    let (policy, alert) = (route_policy(0), recorded_report().alerts[0].clone());
    // Create the context - Purpose: Pass the fakes
    let mut context = DispatchContext { policy: &policy, secrets: &secrets, notifier: &notifier, clock: &clock, history: None, dry_run: false };
    // Create the results - Purpose: Check them
    let (results, failed) = dispatch_send_alerts(&[alert], &mut context);
    // Check success on attempt two - Purpose: Match the retry rule
    assert!(!failed && results[0].status == "sent" && results[0].attempts == 2);
    // Check one pause - Purpose: Match the schedule
    assert_eq!(*clock.pauses.borrow(), vec![1000]);
}

// Mark the next function as a test - Purpose: Let cargo run it
#[test]
// Define a test - Purpose: Check deduplication with a cooldown
fn dispatch_skips_a_repeat_inside_the_cooldown_and_sends_again_after_it() {
    // Create the fake storage - Purpose: Hold history
    let storage = MockStorage { files: RefCell::new(BTreeMap::new()), calls: RefCell::new(vec![]) };
    // Create working fakes - Purpose: Deliver
    let (secrets, notifier, clock) = fakes(0, "http://127.0.0.1:9/hook");
    // Create the policy and an alert - Purpose: Dispatch it
    let (policy, alert) = (route_policy(600), recorded_report().alerts[0].clone());
    // Create the history store - Purpose: Remember sends
    let mut history = JsonLinesHistory { storage: &storage, folder: "history".to_string() };
    // Create an empty list called statuses - Purpose: Collect outcomes
    let mut statuses = Vec::new();
    // Loop block: For three moments in time - Purpose: Send inside and after the cooldown
    for moment in [1000, 1100, 1700] {
        // Move the fake clock - Purpose: Control time
        *clock.now.borrow_mut() = moment;
        // Create the context - Purpose: Pass the fakes
        let mut context = DispatchContext { policy: &policy, secrets: &secrets, notifier: &notifier, clock: &clock, history: Some(&mut history), dry_run: false };
        // Record the status - Purpose: Check the sequence
        statuses.push(dispatch_send_alerts(std::slice::from_ref(&alert), &mut context).0[0].status.clone());
    }
    // Check sent, skipped inside six hundred seconds, then sent - Purpose: Match the cooldown rule
    assert_eq!(statuses, vec!["sent", "skipped_duplicate", "sent"]);
    // Check that the skipped one never reached the network - Purpose: Match the deduplication rule
    assert_eq!(notifier.calls.borrow().len(), 2);
}

// Mark the next function as a test - Purpose: Let cargo run it
#[test]
// Define a test - Purpose: Check dry runs
fn dispatch_dry_run_builds_payloads_and_touches_nothing() {
    // Create the fakes - Purpose: Prove they are untouched
    let (secrets, notifier, clock) = fakes(0, "http://127.0.0.1:9/hook");
    // Create the policy and an alert - Purpose: Dispatch it
    let (policy, alert) = (route_policy(0), recorded_report().alerts[0].clone());
    // Create the dry-run context - Purpose: Skip sending
    let mut context = DispatchContext { policy: &policy, secrets: &secrets, notifier: &notifier, clock: &clock, history: None, dry_run: true };
    // Create the results - Purpose: Check them
    let (results, failed) = dispatch_send_alerts(&[alert], &mut context);
    // Check the dry-run status and payload - Purpose: Match the fixture
    assert!(!failed && results[0].status == "dry_run" && results[0].payload.is_some());
    // Check that no secret was read and nothing was sent - Purpose: Keep dry runs side-effect free
    assert!(secrets.calls.borrow().is_empty() && notifier.calls.borrow().is_empty());
}

// Mark the next function as a test - Purpose: Let cargo run it
#[test]
// Define a test - Purpose: Check the HTTPS rule
fn dispatch_refuses_a_plain_http_destination_that_is_not_loopback() {
    // Create fakes with an unsafe address - Purpose: Provoke the refusal
    let (secrets, notifier, clock) = fakes(0, "http://example.com/hook");
    // Create the policy and an alert - Purpose: Dispatch it
    let (policy, alert) = (route_policy(0), recorded_report().alerts[0].clone());
    // Create the context - Purpose: Pass the fakes
    let mut context = DispatchContext { policy: &policy, secrets: &secrets, notifier: &notifier, clock: &clock, history: None, dry_run: false };
    // Create the results - Purpose: Check them
    let (results, failed) = dispatch_send_alerts(&[alert], &mut context);
    // Check failure without any network call - Purpose: Match the security rule
    assert!(failed && notifier.calls.borrow().is_empty() && results[0].attempts == 0);
}

// Mark the next function as a test - Purpose: Let cargo run it
#[test]
// Define a test - Purpose: Check the history conversation
fn history_store_appends_in_order_and_reads_the_last_windows() {
    // Create the fake storage - Purpose: Watch the calls
    let storage = MockStorage { files: RefCell::new(BTreeMap::new()), calls: RefCell::new(vec![]) };
    // Create the history store - Purpose: Test it
    let mut history = JsonLinesHistory { storage: &storage, folder: "h/".to_string() };
    // Create a node - Purpose: Record it
    let node = recorded_node();
    // Append three windows - Purpose: Fill the history
    for window in ["w1", "w2", "w3"] { history.history_store_append_window(&[WindowRecord { window_identifier: window.to_string(), node: node.clone() }]).unwrap(); }
    // Check window lookup - Purpose: Avoid double recording
    assert!(history.history_store_has_window("w2").unwrap() && !history.history_store_has_window("w9").unwrap());
    // Check that two windows come back - Purpose: Match the request
    assert_eq!(history.history_store_last_windows("income", 2, "").unwrap().len(), 2);
    // Check that the excluded window is left out - Purpose: Keep the current window out of its own baseline
    assert_eq!(history.history_store_last_windows("income", 5, "w3").unwrap().len(), 2);
    // Record a sent alert - Purpose: Test cooldown memory
    history.history_store_record_alert("key", 42).unwrap();
    // Check that it is remembered - Purpose: Match the interface
    assert_eq!(history.history_store_last_sent("key").unwrap(), Some(42));
    // Check that each append wrote the history file once - Purpose: Prove the atomic whole-file writes
    assert_eq!(storage.calls.borrow().iter().filter(|call| call.starts_with("write:h/windows.jsonl")).count(), 3);
}

// Define a helper called recorded_node that reads a real node - Purpose: Use real data
fn recorded_node() -> skew_guard_graph::data_model::GuardNode { let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/conformance/fixture_clean_pair/candidate.json")).unwrap(); serde_json::from_value::<skew_guard_graph::data_model::GuardNodeSet>(serde_json::from_str(&text).unwrap()).unwrap().nodes[0].clone() }

// Mark the next function as a test - Purpose: Let cargo run it
#[test]
// Define a test - Purpose: Prove arguments reach the library and the gate exit code is applied
fn command_line_sends_the_right_calls_to_storage_and_applies_the_exit_code_rule() {
    // Create the fixture folder - Purpose: Copy its files into the fake
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/conformance/fixture_psi_fail/");
    // Create the fake storage - Purpose: Watch the calls
    let storage = MockStorage { files: RefCell::new(BTreeMap::new()), calls: RefCell::new(vec![]) };
    // Put the three inputs into the fake - Purpose: Serve them
    for name in ["baseline.json", "candidate.json", "policy.json"] { storage.files.borrow_mut().insert(format!("mem/{}", name), std::fs::read(format!("{}{}", folder, name)).unwrap()); }
    // Create the other fakes - Purpose: Fill the services
    let (secrets, notifier, clock) = fakes(0, "x");
    // Create the parsed command line - Purpose: Run it
    let cli = Cli::try_parse_from(["skew_guard_graph", "check", "--baseline", "mem/baseline.json", "--candidate", "mem/candidate.json", "--policy", "mem/policy.json", "--out", "mem/report.json", "--current-time", "2026-12-23T00:00:00Z"]).unwrap();
    // Create the outcome - Purpose: Check it
    let outcome = command_line_run(&cli, &Services { storage: &storage, secrets: &secrets, notifier: &notifier, clock: &clock });
    // Check the failed gate exit code - Purpose: Apply the exit code rule
    assert_eq!(outcome.exit_code, 1);
    // Check that nothing was printed because --out was given - Purpose: Honor --out
    assert!(outcome.standard_output.is_empty());
    // Check that the report was written to the named location exactly once - Purpose: Prove the call
    assert_eq!(storage.calls.borrow().iter().filter(|call| call.starts_with("write:")).collect::<Vec<_>>(), vec!["write:mem/report.json"]);
    // Check that the policy was read from the named location - Purpose: Prove the call
    assert!(storage.calls.borrow().contains(&"read:mem/policy.json".to_string()));
}

// Mark the next function as a test - Purpose: Let cargo run it
#[test]
// Define a test - Purpose: Enforce requirement_core_without_vendor_software at build time
fn core_modules_never_import_adapters_vendor_code_or_the_clock() {
    // Create the list of core module names - Purpose: Scan each
    let core = ["data_model", "schema_registry", "sketch", "metric", "policy", "policy_model", "waiver", "sample_guard", "pre_promotion_gate", "health_score", "graph", "blast_radius", "shadow_diff", "simulation", "alert", "guard_report", "report_model", "output_format", "sarif_format", "dot_format", "time_stamp", "error_model"];
    // Create the list of forbidden names - Purpose: Keep the core pure
    let forbidden = ["storage_adapter", "secret_adapter", "notification_adapter", "clock_adapter", "history_store", "ureq", "std::fs", "std::env", "std::net", "SystemTime", "aws_", "google_", "azure_", "cloud_storage", "platform_storage", "platform_google_cloud", "platform_amazon_web_services", "platform_microsoft_azure", "object_store"];
    // Loop block: For each core module - Purpose: Scan its source
    for name in core {
        // Read the source - Purpose: Look inside
        let text = std::fs::read_to_string(format!("{}/src/{}.rs", env!("CARGO_MANIFEST_DIR"), name)).unwrap();
        // Create the code without comment lines - Purpose: Ignore explanations
        let code: String = text.lines().filter(|line| !line.trim_start().starts_with("//")).collect::<Vec<_>>().join("\n");
        // Check that no forbidden name appears - Purpose: Fail the build on a breach
        for word in forbidden { assert!(!code.contains(word), "core module {} mentions {}", name, word); }
    }
    // Read the manifest - Purpose: Check the dependencies
    let manifest = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml")).unwrap();
    // Create the lines of the dependencies section only - Purpose: Ignore feature names, which are not dependencies
    let dependencies: Vec<&str> = manifest.split("[dependencies]").nth(1).unwrap().split("\n[").next().unwrap().lines().filter(|line| line.contains('=')).collect();
    // Check that no vendor SDK is a dependency - Purpose: Match the Specification
    assert!(dependencies.iter().all(|line| !line.starts_with("aws-") && !line.starts_with("google-") && !line.starts_with("azure")));
    // Check that the one cloud library and its helpers are optional, so the default build gains none of them - Purpose: Keep the default build free of cloud dependencies
    assert!(["object_store", "tokio", "futures"].iter().all(|name| dependencies.iter().any(|line| line.starts_with(name) && line.contains("optional = true"))));
}
