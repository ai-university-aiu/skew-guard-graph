// Compile this file only when a cloud feature is on - Purpose: Keep the default test run free of cloud code
#![cfg(feature = "cloud_storage")]

// Import the parser trait - Purpose: Build command lines in tests
use clap::Parser;
// Import the object store pieces - Purpose: Build in-memory and recording stores that stand in for the clouds
use object_store::{memory::InMemory, path::Path as ObjectPath, CopyOptions, GetOptions, GetResult, ListResult, MultipartUpload, ObjectMeta, ObjectStore, ObjectStoreExt, PutMultipartOptions, PutOptions, PutPayload, PutResult};
// Import the command line type - Purpose: Parse arguments
use skew_guard_graph::command_arguments::Cli;
// Import the clock - Purpose: Build the services bundle
use skew_guard_graph::clock_adapter::SystemClock;
// Import the cloud adapter - Purpose: Test it
use skew_guard_graph::cloud_storage::{cloud_storage_new, CloudStorage, StoreFactory};
// Import the runner - Purpose: Run commands against the simulated clouds
use skew_guard_graph::command_line::command_line_run;
// Import the services bundle - Purpose: Pass the adapters
use skew_guard_graph::command_support::Services;
// Import the error helpers - Purpose: Check kinds and exit codes
use skew_guard_graph::error_model::{error_model_exit_code, error_model_new, ErrorKind, GuardResult};
// Import the notifier and secrets - Purpose: Build the services bundle
use skew_guard_graph::{notification_adapter::HttpNotifier, secret_adapter::LocalSecrets};
// Import the storage trait and local adapter - Purpose: Compare cloud and local reads
use skew_guard_graph::storage_adapter::{LocalStorage, StorageAdapter, STORAGE_ADAPTER_SIZE_LIMIT};
// Import shared pointers and locks - Purpose: Share the fake between the test and the adapter
use std::sync::{Arc, Mutex};
// Import the file system module - Purpose: Read fixtures
use std::fs;

// Derive copy and comparison for the fake's behavior - Purpose: Choose how the fake answers
#[derive(Clone, Copy, PartialEq, Debug)]
// Define a list of fake behaviors - Purpose: Simulate a healthy, denied or oversized service
enum Mode {
    // Add the healthy behavior - Purpose: Serve objects from memory
    Healthy,
    // Add the denied behavior - Purpose: Answer every request with permission denied
    Denied,
    // Add the oversized behavior - Purpose: Report a huge size in headers
    Oversized,
}

// Derive debug for the fake - Purpose: The store trait needs it
#[derive(Debug)]
// Define a hand-written fake store that records every request - Purpose: London style checking of exactly which paths are requested
struct RecordingStore { inner: InMemory, calls: Mutex<Vec<String>>, mode: Mode }

// Implement display for the fake - Purpose: The store trait needs it
impl std::fmt::Display for RecordingStore {
    // Define the formatting function - Purpose: Name the fake
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { write!(formatter, "RecordingStore") }
}

// Define the methods of the fake - Purpose: Share small helpers
impl RecordingStore {
    // Define a function called record with a call text - Purpose: Remember the request
    fn record(&self, text: String) { self.calls.lock().unwrap().push(text); }
    // Define a function called refuse - Purpose: Build the denied answer, with a fake secret in its text to prove it is never echoed
    fn refuse(&self) -> object_store::Error { object_store::Error::PermissionDenied { path: "p".into(), source: "SECRET-TOKEN-123".into() } }
}

// Rewrite the asynchronous methods the way the store trait expects - Purpose: Match the trait's signatures
#[async_trait::async_trait]
// Implement the store trait for the fake - Purpose: Stand in for a cloud service
impl ObjectStore for RecordingStore {
    // Define the put ability - Purpose: Record and serve puts
    async fn put_opts(&self, location: &ObjectPath, payload: PutPayload, options: PutOptions) -> object_store::Result<PutResult> {
        // Record the request - Purpose: Let tests check it
        self.record(format!("put:{}", location));
        // Conditional block: If denied then fail - Purpose: Simulate missing permission
        if self.mode == Mode::Denied { return Err(self.refuse()); }
        // Return the inner result - Purpose: Keep the bytes
        self.inner.put_opts(location, payload, options).await
    }
    // Define the multipart ability - Purpose: Required by the trait, unused by the adapter
    async fn put_multipart_opts(&self, location: &ObjectPath, options: PutMultipartOptions) -> object_store::Result<Box<dyn MultipartUpload>> {
        // Record the request - Purpose: Prove the adapter never uses it
        self.record(format!("multipart:{}", location));
        // Return the inner result - Purpose: Satisfy the trait
        self.inner.put_multipart_opts(location, options).await
    }
    // Define the get ability - Purpose: Record and serve gets and header requests
    async fn get_opts(&self, location: &ObjectPath, options: GetOptions) -> object_store::Result<GetResult> {
        // Record the request kind - Purpose: Tell header requests from body requests
        self.record(format!("{}:{}", if options.head { "head" } else { "get" }, location));
        // Conditional block: If denied then fail - Purpose: Simulate missing permission
        if self.mode == Mode::Denied { return Err(self.refuse()); }
        // Create the inner result - Purpose: Serve the stored object
        let mut result = self.inner.get_opts(location, options).await?;
        // Conditional block: If oversized then lie about the size - Purpose: Simulate a huge object without making one
        if self.mode == Mode::Oversized { result.meta.size = STORAGE_ADAPTER_SIZE_LIMIT + 1; }
        // Return the result - Purpose: Hand it to the adapter
        Ok(result)
    }
    // Define the delete ability - Purpose: Required by the trait, unused by the adapter
    fn delete_stream(&self, locations: futures::stream::BoxStream<'static, object_store::Result<ObjectPath>>) -> futures::stream::BoxStream<'static, object_store::Result<ObjectPath>> { self.inner.delete_stream(locations) }
    // Define the recursive list ability - Purpose: Required by the trait, unused by the adapter
    fn list(&self, prefix: Option<&ObjectPath>) -> futures::stream::BoxStream<'static, object_store::Result<ObjectMeta>> { self.inner.list(prefix) }
    // Define the one-level list ability - Purpose: Record and serve listings
    async fn list_with_delimiter(&self, prefix: Option<&ObjectPath>) -> object_store::Result<ListResult> {
        // Record the request - Purpose: Let tests check it
        self.record(format!("list:{}", prefix.map(|path| path.to_string()).unwrap_or_default()));
        // Conditional block: If denied then fail - Purpose: Simulate missing permission
        if self.mode == Mode::Denied { return Err(self.refuse()); }
        // Return the inner result - Purpose: Serve the listing
        self.inner.list_with_delimiter(prefix).await
    }
    // Define the copy ability - Purpose: Required by the trait, unused by the adapter
    async fn copy_opts(&self, from: &ObjectPath, to: &ObjectPath, options: CopyOptions) -> object_store::Result<()> { self.inner.copy_opts(from, to, options).await }
}

// Define a function called simulated with a mode - Purpose: Build an adapter whose every container is one shared recording store, and return both
fn simulated(mode: Mode) -> (CloudStorage, Arc<RecordingStore>) {
    // Create the shared fake - Purpose: Let the test see what the adapter asked
    let store = Arc::new(RecordingStore { inner: InMemory::new(), calls: Mutex::new(Vec::new()), mode });
    // Create a second pointer for the factory - Purpose: Hand the same fake to the adapter
    let for_factory = store.clone();
    // Create the factory - Purpose: Every platform and container gets the same fake
    let factory: StoreFactory = Box::new(move |_| -> GuardResult<Arc<dyn ObjectStore>> { Ok(for_factory.clone()) });
    // Return the adapter and the fake - Purpose: Use both in tests
    (cloud_storage_new(factory).unwrap(), store)
}

// Define a function called calls with a fake - Purpose: Read and clear the recorded requests
fn calls(store: &RecordingStore) -> Vec<String> { std::mem::take(&mut *store.calls.lock().unwrap()) }

// Define a function called seed with a fake, a path and bytes - Purpose: Put an object straight into the inner store without recording
fn seed(store: &RecordingStore, path: &str, bytes: &[u8]) { futures::executor::block_on(store.inner.put(&ObjectPath::from(path), PutPayload::from(bytes.to_vec()))).unwrap(); }

// Define a structure called Router - Purpose: Send cloud schemes to the simulated store and everything else to the local adapter, like the real router
struct Router { cloud: CloudStorage, local: LocalStorage }

// Implement the storage trait for the router - Purpose: Use it as the services storage
impl StorageAdapter for Router {
    // Define the read ability - Purpose: Route a read
    fn storage_adapter_read(&self, location: &str) -> GuardResult<Vec<u8>> { if location.contains("://") { self.cloud.storage_adapter_read(location) } else { self.local.storage_adapter_read(location) } }
    // Define the write ability - Purpose: Route a write
    fn storage_adapter_write(&self, location: &str, bytes: &[u8]) -> GuardResult<()> { if location.contains("://") { self.cloud.storage_adapter_write(location, bytes) } else { self.local.storage_adapter_write(location, bytes) } }
    // Define the list ability - Purpose: Route a listing
    fn storage_adapter_list(&self, prefix: &str) -> GuardResult<Vec<String>> { if prefix.contains("://") { self.cloud.storage_adapter_list(prefix) } else { self.local.storage_adapter_list(prefix) } }
    // Define the exists ability - Purpose: Route an existence check
    fn storage_adapter_exists(&self, location: &str) -> bool { if location.contains("://") { self.cloud.storage_adapter_exists(location) } else { self.local.storage_adapter_exists(location) } }
}

// Define a function called run with a router and arguments - Purpose: Run a command line against the simulated clouds
fn run(router: &Router, arguments: &[String]) -> (i32, String, String) {
    // Create the argument list with the program name - Purpose: Mimic a real call
    let mut full = vec!["skew_guard_graph".to_string()];
    // Add the arguments - Purpose: Build the command
    full.extend(arguments.iter().cloned());
    // Parse the command line - Purpose: Use the real parser
    let cli = Cli::try_parse_from(full).unwrap();
    // Create the services bundle - Purpose: Use the router as storage
    let services = Services { storage: router, secrets: &LocalSecrets, notifier: &HttpNotifier, clock: &SystemClock };
    // Run it - Purpose: Get the outcome
    let outcome = command_line_run(&cli, &services);
    // Return the parts - Purpose: Compare them
    (outcome.exit_code, outcome.standard_output, outcome.standard_error)
}

// Mark the next function as a test - Purpose: Let cargo run it
#[test]
// Define a test - Purpose: Chicago style - the same input through gs, s3 and abfss forms gives the same bytes as the local path
fn four_location_forms_give_byte_identical_output_when_simulated() {
    // Create the conformance root - Purpose: Find the fixtures
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("conformance");
    // Loop block: For each fixture - Purpose: Cover a clean case and a warning case
    for name in ["fixture_four_platform_digest", "fixture_psi_warn", "fixture_kl_div_fail"] {
        // Create the simulated clouds and seed every fixture file into them - Purpose: Make the objects exist
        let (cloud, store) = simulated(Mode::Healthy);
        // Loop block: For each file in the fixture - Purpose: Copy it in
        for entry in fs::read_dir(root.join(name)).unwrap() { let entry = entry.unwrap(); seed(&store, &format!("{}/{}", name, entry.file_name().to_string_lossy()), &fs::read(entry.path()).unwrap()); }
        // Create the router - Purpose: Send cloud forms to the fake
        let router = Router { cloud, local: LocalStorage };
        // Read the case - Purpose: Know the arguments
        let case: serde_json::Value = serde_json::from_str(&fs::read_to_string(root.join(name).join("case.json")).unwrap()).unwrap();
        // Create the local arguments - Purpose: The reference run
        let local: Vec<String> = case["arguments"].as_array().unwrap().iter().map(|item| item.as_str().unwrap().replace("{fixture}", &root.join(name).to_string_lossy())).collect();
        // Run the local reference - Purpose: Get the expected bytes
        let reference = run(&router, &local);
        // Check the reference matches the committed expectation - Purpose: Prove the reference is the real output
        assert_eq!(reference.1, fs::read_to_string(root.join(name).join("expected_output.txt")).unwrap().replace("{fixture}", &root.join(name).to_string_lossy()));
        // Loop block: For each cloud form - Purpose: Test all three platforms
        for prefix in ["gs://bucket", "s3://bucket", "abfss://box@acct.dfs.core.windows.net"] {
            // Create the cloud arguments - Purpose: Same command, cloud locations
            let remote: Vec<String> = case["arguments"].as_array().unwrap().iter().map(|item| item.as_str().unwrap().replace("{fixture}", &format!("{}/{}", prefix, name))).collect();
            // Run it - Purpose: Get the cloud outcome
            let outcome = run(&router, &remote);
            // Check the exit code and output match the local run, ignoring the location text itself - Purpose: Prove byte identical results
            assert_eq!((outcome.0, outcome.1.replace(&format!("{}/{}", prefix, name), &root.join(name).to_string_lossy()), outcome.2), (reference.0, reference.1.clone(), reference.2.clone()), "{} {}", name, prefix);
        }
    }
}

// Mark the next function as a test - Purpose: Let cargo run it
#[test]
// Define a test - Purpose: Check writing and listing through every cloud form
fn writes_lists_and_exists_work_through_every_cloud_form_with_sorted_output() {
    // Loop block: For each cloud form - Purpose: Cover three platforms
    for prefix in ["gs://bucket", "s3://bucket", "abfss://box@acct.dfs.core.windows.net"] {
        // Create the simulated cloud - Purpose: Start empty
        let (cloud, _store) = simulated(Mode::Healthy);
        // Write objects out of order - Purpose: Prove listing sorts them
        for name in ["dir/b.json", "dir/c.json", "dir/a.json", "dir/deeper/x.json", "other.json"] { cloud.storage_adapter_write(&format!("{}/{}", prefix, name), name.as_bytes()).unwrap(); }
        // Check the listing is sorted, one level deep, and full locations - Purpose: Match the local folder behavior
        assert_eq!(cloud.storage_adapter_list(&format!("{}/dir/", prefix)).unwrap(), ["a.json", "b.json", "c.json"].iter().map(|name| format!("{}/dir/{}", prefix, name)).collect::<Vec<_>>());
        // Check a read gives the written bytes - Purpose: Round trip
        assert_eq!(cloud.storage_adapter_read(&format!("{}/dir/a.json", prefix)).unwrap(), b"dir/a.json");
        // Check existence - Purpose: True and false cases
        assert!(cloud.storage_adapter_exists(&format!("{}/other.json", prefix)) && !cloud.storage_adapter_exists(&format!("{}/nope.json", prefix)));
    }
}

// Mark the next function as a test - Purpose: Let cargo run it
#[test]
// Define a test - Purpose: London style - check exactly which requests the adapter makes
fn the_adapter_asks_for_exactly_the_expected_paths() {
    // Create the simulated cloud - Purpose: Record requests
    let (cloud, store) = simulated(Mode::Healthy);
    // Seed an object - Purpose: Have something to read
    seed(&store, "dir/a.json", b"hello");
    // Read it - Purpose: Check the header request comes before the body request
    cloud.storage_adapter_read("gs://bucket/dir/a.json").unwrap();
    // Check the calls - Purpose: Prove the size check happens first
    assert_eq!(calls(&store), vec!["head:dir/a.json", "get:dir/a.json"]);
    // Write an object - Purpose: Check a single put
    cloud.storage_adapter_write("s3://bucket/dir/new.json", b"x").unwrap();
    // Check the calls - Purpose: Prove one put and no multipart upload
    assert_eq!(calls(&store), vec!["put:dir/new.json"]);
    // List a folder - Purpose: Check the prefix
    cloud.storage_adapter_list("abfss://box@acct.dfs.core.windows.net/dir").unwrap();
    // Check the calls - Purpose: Prove one level listing under the prefix
    assert_eq!(calls(&store), vec!["list:dir"]);
    // Check existence - Purpose: One header request
    cloud.storage_adapter_exists("gs://bucket/dir/a.json");
    // Check the calls - Purpose: Prove no body was fetched
    assert_eq!(calls(&store), vec!["head:dir/a.json"]);
}

// Mark the next function as a test - Purpose: Let cargo run it
#[test]
// Define a test - Purpose: Check errors map to exit code three and name the location
fn missing_denied_bad_and_oversized_objects_exit_three_naming_the_location() {
    // Create a missing object failure - Purpose: Check not found
    let (cloud, _store) = simulated(Mode::Healthy);
    // Read a missing object - Purpose: Get the error
    let missing = cloud.storage_adapter_read("gs://bucket/none.json").unwrap_err();
    // Check the kind, code and wording - Purpose: Match the tool's error rules
    assert!(missing.error_kind == ErrorKind::LocationUnreadable && error_model_exit_code(missing.error_kind) == 3 && missing.location == "gs://bucket/none.json" && missing.message.contains("not found"));
    // Create a denied service - Purpose: Check permission failures
    let (denied, store) = simulated(Mode::Denied);
    // Read, write and list through it - Purpose: Get the errors
    let errors = [denied.storage_adapter_read("s3://bucket/a").unwrap_err(), denied.storage_adapter_write("s3://bucket/a", b"x").unwrap_err(), denied.storage_adapter_list("s3://bucket/").unwrap_err()];
    // Check each error - Purpose: Exit code three, location named, no secret text echoed
    for error in &errors { assert!(error_model_exit_code(error.error_kind) == 3 && error.location.starts_with("s3://") && error.message.contains("denied") && !format!("{:?}", error).contains("SECRET-TOKEN-123")); }
    // Check the write error is the unwritable kind - Purpose: Match the trait's meaning
    assert_eq!(errors[1].error_kind, ErrorKind::LocationUnwritable);
    // Check existence is false when denied - Purpose: Never guess
    assert!(!denied.storage_adapter_exists("s3://bucket/a"));
    // Clear the recorded calls - Purpose: Prepare the bad location check
    calls(&store);
    // Check bad locations are refused before any request - Purpose: Path traversal never reaches the service
    for bad in ["gs://bucket/../secret", "gs://", "abfss://box/path", "s3://bucket/a//b"] { assert_eq!(error_model_exit_code(denied.storage_adapter_read(bad).unwrap_err().error_kind), 3); }
    // Check no request was made - Purpose: Prove the refusal happened in the adapter
    assert!(calls(&store).is_empty());
    // Check a bucket root is not a readable file - Purpose: Refuse clearly
    assert!(simulated(Mode::Healthy).0.storage_adapter_read("gs://bucket").is_err());
}

// Mark the next function as a test - Purpose: Let cargo run it
#[test]
// Define a test - Purpose: Check the size limit applies before the body is requested
fn an_oversized_object_is_refused_before_its_body_is_requested() {
    // Create the oversized simulation - Purpose: Report a huge size
    let (cloud, store) = simulated(Mode::Oversized);
    // Seed a small real object - Purpose: Have something to head
    seed(&store, "big.bin", b"tiny");
    // Read it - Purpose: Get the refusal
    let error = cloud.storage_adapter_read("gs://bucket/big.bin").unwrap_err();
    // Check the refusal - Purpose: Exit code three and the word larger
    assert!(error_model_exit_code(error.error_kind) == 3 && error.message.contains("larger than 256 MiB"));
    // Check only the header was requested - Purpose: Prove memory was protected
    assert_eq!(calls(&store), vec!["head:big.bin"]);
}

// Mark the next function as a test - Purpose: Let cargo run it
#[test]
// Define a test - Purpose: Check a client that cannot be built (missing credentials) is an exit three error and is not retried as a guess
fn a_factory_failure_reports_missing_credentials_without_guessing() {
    // Create a factory that always fails - Purpose: Simulate missing credentials
    let factory: StoreFactory = Box::new(|location| Err(error_model_new(ErrorKind::LocationUnreadable, "Cannot create the client; the standard credential settings are missing", &location.container, "Set them")));
    // Create the adapter - Purpose: Use the failing factory
    let cloud = cloud_storage_new(factory).unwrap();
    // Read and write - Purpose: Get the errors
    let (read, write) = (cloud.storage_adapter_read("gs://bucket/a").unwrap_err(), cloud.storage_adapter_write("gs://bucket/a", b"x").unwrap_err());
    // Check the kinds and codes - Purpose: Exit three for both
    assert!(read.error_kind == ErrorKind::LocationUnreadable && write.error_kind == ErrorKind::LocationUnwritable && error_model_exit_code(write.error_kind) == 3);
    // Check local locations are refused by this adapter - Purpose: Keep the roles separate
    assert!(cloud.storage_adapter_read("data/x.json").is_err());
}
