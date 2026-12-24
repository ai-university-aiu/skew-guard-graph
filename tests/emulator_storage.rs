// Compile this file only when a cloud feature is on - Purpose: Keep the default test run free of cloud code
#![cfg(feature = "cloud_storage")]

// Import the parser trait - Purpose: Build command lines in tests
use clap::Parser;
// Import the object store pieces - Purpose: Wrap a real emulator client so the size answer can be inflated
use object_store::{path::Path as ObjectPath, CopyOptions, GetOptions, GetResult, ListResult, MultipartUpload, ObjectMeta, ObjectStore, PutMultipartOptions, PutOptions, PutPayload, PutResult};
// Import the command line type - Purpose: Parse arguments
use skew_guard_graph::command_arguments::Cli;
// Import the clock - Purpose: Build the services bundle
use skew_guard_graph::clock_adapter::SystemClock;
// Import the cloud adapter - Purpose: Build an adapter around a real emulator client
use skew_guard_graph::cloud_storage::{cloud_storage_new, StoreFactory};
// Import the runner - Purpose: Run commands against the emulators
use skew_guard_graph::command_line::command_line_run;
// Import the services bundle - Purpose: Pass the adapters
use skew_guard_graph::command_support::Services;
// Import the error helpers - Purpose: Check kinds and exit codes
use skew_guard_graph::error_model::{error_model_exit_code, ErrorKind, GuardResult};
// Import the real router - Purpose: Test exactly what the command line uses
use skew_guard_graph::platform_storage::platform_storage_new;
// Import the notifier and secrets - Purpose: Build the services bundle
use skew_guard_graph::{notification_adapter::HttpNotifier, secret_adapter::LocalSecrets};
// Import the storage trait and the size limit - Purpose: Call the abilities and build the oversized answer
use skew_guard_graph::storage_adapter::{StorageAdapter, STORAGE_ADAPTER_SIZE_LIMIT};
// Import shared pointers, locks and the one-time guard - Purpose: Share the recording wrapper and set the environment once
use std::sync::{Arc, Mutex, Once};

// Define the well-known public Azure development account name - Purpose: Azurite always uses this account
const AZURE_ACCOUNT: &str = "devstoreaccount1";
// Define the well-known public Azure development key published in Microsoft documentation - Purpose: Sign the container requests that only the emulator accepts
const AZURE_KEY: &str = "Eby8vdM02xNOcqFlqUwJPLlmEtlCDXJ1OUzFT50uSRZ6IFsuFq2UVErCz4I6tq/K1SZFPTOtr/KBHBeksoGMGw==";
// Define the three emulator addresses - Purpose: Name every network endpoint these tests may touch
const S3_URL: &str = "http://127.0.0.1:5001";
// Define a dummy Amazon authorization header - Purpose: moto refuses delete requests that carry no authorization header at all, and accepts any dummy credential
const S3_DUMMY_AUTHORIZATION: &str = "AWS4-HMAC-SHA256 Credential=testing/20261223/us-east-1/s3/aws4_request, SignedHeaders=host, Signature=dummy";
// Define the Google look-alike address - Purpose: Name the second endpoint
const GCS_URL: &str = "http://127.0.0.1:4443";
// Define the Azure look-alike address - Purpose: Name the third endpoint
const AZURE_URL: &str = "http://127.0.0.1:10000";

// Define the three platforms - Purpose: Pick the emulator and the location form
#[derive(Clone, Copy, PartialEq, Debug)]
// Define the enum of platform kinds - Purpose: Name the three emulator-backed platforms
pub enum Kind {
    // Add Google Cloud Storage - Purpose: Served by fake-gcs-server
    Google,
    // Add Amazon S3 - Purpose: Served by moto
    Amazon,
    // Add Azure - Purpose: Served by Azurite
    Azure,
}

// Define a function called enabled - Purpose: Skip cleanly with a printed note unless EMULATOR_TESTS is 1
fn enabled(name: &str) -> bool {
    // Create the answer from the environment - Purpose: Keep cargo test hermetic by default
    let on = std::env::var("EMULATOR_TESTS").map(|value| value == "1").unwrap_or(false);
    // Conditional block: If disabled then print the note - Purpose: Tell the reader why nothing ran
    if !on { println!("skipped {}: set EMULATOR_TESTS=1 to run against the local emulators", name); }
    // Return the answer - Purpose: Let the caller stop
    on
}

// Define a function called prepare_environment - Purpose: Remove every real cloud setting and point each platform at its emulator, once per process
fn prepare_environment() {
    // Create the once guard - Purpose: Set the process environment a single time before any client is built
    static ONCE: Once = Once::new();
    // Run the setup once - Purpose: Avoid races between parallel tests
    ONCE.call_once(|| {
        // Loop block: For each existing variable - Purpose: Make sure no real credential or endpoint can be picked up
        for (key, _) in std::env::vars() { if key.starts_with("AWS_") || key.starts_with("GOOGLE_") || key.starts_with("AZURE_") || key.starts_with("AZURITE_") || key == "STORAGE_EMULATOR_HOST" { std::env::remove_var(key); } }
        // Point Amazon at the look-alike with dummy keys, plain http and a region - Purpose: The standard Amazon settings the adapter already reads
        for (key, value) in [("AWS_ACCESS_KEY_ID", "testing"), ("AWS_SECRET_ACCESS_KEY", "testing"), ("AWS_REGION", "us-east-1"), ("AWS_ENDPOINT_URL_S3", S3_URL), ("AWS_ALLOW_HTTP", "true")] { std::env::set_var(key, value); }
        // Point Google at the look-alike by the standard convention - Purpose: The setting the adapter now reads
        std::env::set_var("STORAGE_EMULATOR_HOST", "127.0.0.1:4443");
        // Switch Azure to its emulator mode - Purpose: The standard object_store setting that selects the public development account and key
        std::env::set_var("AZURE_STORAGE_USE_EMULATOR", "true");
    });
}

// Define a function called hmac_sha256 with a key and a message - Purpose: Sign Azure container requests without another dependency
fn hmac_sha256(key: &[u8], message: &[u8]) -> Vec<u8> {
    // Import the hash trait - Purpose: Use the digest interface
    use sha2::{Digest, Sha256};
    // Create the block-sized key - Purpose: Follow the standard keyed hash recipe
    let mut block = [0u8; 64];
    // Conditional block: If the key is long then hash it first - Purpose: Keys longer than a block are shortened by hashing
    if key.len() > 64 { block[..32].copy_from_slice(&Sha256::digest(key)); } else { block[..key.len()].copy_from_slice(key); }
    // Create the inner hash input - Purpose: Pad with the inner constant and add the message
    let mut inner: Vec<u8> = block.iter().map(|byte| byte ^ 0x36).collect();
    // Add the message - Purpose: Finish the inner input
    inner.extend_from_slice(message);
    // Create the outer hash input - Purpose: Pad with the outer constant and add the inner hash
    let mut outer: Vec<u8> = block.iter().map(|byte| byte ^ 0x5c).collect();
    // Add the inner hash - Purpose: Finish the outer input
    outer.extend_from_slice(&Sha256::digest(&inner));
    // Return the final hash - Purpose: The signature bytes
    Sha256::digest(&outer).to_vec()
}

// Define a function called azure_container_request with a method and a container - Purpose: Create or delete an Azurite container with a SharedKey signed request, since the storage library has no container call
fn azure_container_request(method: &str, container: &str) -> Result<u16, String> {
    // Import the base64 engine - Purpose: Decode the key and encode the signature
    use base64::{engine::general_purpose::STANDARD, Engine};
    // Create the date text from the system date tool - Purpose: Azure requires a date within fifteen minutes
    let date = String::from_utf8(std::process::Command::new("date").env("LC_ALL", "C").args(["-u", "+%a, %d %b %Y %H:%M:%S GMT"]).output().map_err(|error| error.to_string())?.stdout).map_err(|error| error.to_string())?.trim().to_string();
    // Create the version text - Purpose: A version Azurite 3.38 accepts
    let version = "2021-08-06";
    // Create the text to sign - Purpose: The documented SharedKey layout with an empty body
    let to_sign = format!("{}\n\n\n\n\n\n\n\n\n\n\n\nx-ms-date:{}\nx-ms-version:{}\n/{}/{}/{}\nrestype:container", method, date, version, AZURE_ACCOUNT, AZURE_ACCOUNT, container);
    // Create the signature - Purpose: Prove the request is from the account holder
    let signature = STANDARD.encode(hmac_sha256(&STANDARD.decode(AZURE_KEY).map_err(|error| error.to_string())?, to_sign.as_bytes()));
    // Create the request address - Purpose: Path style addressing with the account in the path
    let url = format!("{}/{}/{}?restype=container", AZURE_URL, AZURE_ACCOUNT, container);
    // Send the request - Purpose: Create or delete the container
    let answer = ureq::request(method, &url).set("x-ms-date", &date).set("x-ms-version", version).set("Authorization", &format!("SharedKey {}:{}", AZURE_ACCOUNT, signature)).send_string("");
    // Return the status code - Purpose: Let the caller decide
    match answer { Ok(response) => Ok(response.status()), Err(ureq::Error::Status(code, _)) => Ok(code), Err(error) => Err(error.to_string()) }
}

// Define a function called encode_segment with text - Purpose: Percent-encode an object name for the Google JSON interface
fn encode_segment(text: &str) -> String {
    // Return the text with every byte outside the safe set encoded - Purpose: Slashes become %2F as the interface requires
    text.bytes().map(|byte| if byte.is_ascii_alphanumeric() || b"-_.~".contains(&byte) { (byte as char).to_string() } else { format!("%{:02X}", byte) }).collect()
}

// Define a structure called Setup - Purpose: Hold one test's unique container, its router, and the names it wrote so they can be deleted
pub struct Setup {
    // Declare the field kind - Purpose: Know which emulator to clean
    pub kind: Kind,
    // Declare the field container - Purpose: The unique bucket or container name
    pub container: String,
    // Declare the field base - Purpose: The location text up to the object path
    pub base: String,
    // Declare the field storage - Purpose: The real router the command line uses
    pub storage: skew_guard_graph::platform_storage::PlatformStorage,
    // Declare the field written - Purpose: Object names to delete at the end
    written: Mutex<Vec<String>>,
}

// Define the methods of Setup - Purpose: Group creation, writing and cleanup
impl Setup {
    // Define a function called new with a kind and a test name - Purpose: Create the unique container in the emulator, or return nothing when tests are disabled
    pub fn new(kind: Kind, name: &str) -> Option<Setup> {
        // Conditional block: If disabled then stop - Purpose: Skip cleanly
        if !enabled(name) { return None; }
        // Prepare the environment - Purpose: Point the adapters at the emulators
        prepare_environment();
        // Create the short platform word - Purpose: Keep the container name readable
        let word = match kind { Kind::Google => "google", Kind::Amazon => "amazon", Kind::Azure => "azure" };
        // Create the unique container name - Purpose: Start with the tool name and never clash with the other builders
        let container = format!("skew-guard-graph-{}-{}-{}", word, name, std::process::id());
        // Create the container in the emulator - Purpose: Objects need somewhere to live
        let created = match kind {
            // Create a bucket in the Google look-alike - Purpose: JSON interface bucket creation
            Kind::Google => ureq::post(&format!("{}/storage/v1/b?project=skew-guard-graph-test", GCS_URL)).set("Content-Type", "application/json").send_string(&format!("{{\"name\":\"{}\"}}", container)).map(|response| response.status()).map_err(|error| error.to_string()),
            // Create a bucket in the Amazon look-alike - Purpose: Plain path style bucket creation
            Kind::Amazon => ureq::put(&format!("{}/{}", S3_URL, container)).send_string("").map(|response| response.status()).map_err(|error| error.to_string()),
            // Create a container in the Azure look-alike - Purpose: Signed container creation
            Kind::Azure => azure_container_request("PUT", &container),
        };
        // Check the creation worked - Purpose: Fail loudly when an emulator does not answer
        assert!(matches!(created, Ok(200) | Ok(201)), "the {} emulator did not create {}: {:?}", word, container, created);
        // Create the location base - Purpose: The form each platform uses
        let base = match kind { Kind::Google => format!("gs://{}", container), Kind::Amazon => format!("s3://{}", container), Kind::Azure => format!("abfss://{}@{}.dfs.core.windows.net", container, AZURE_ACCOUNT) };
        // Return the setup - Purpose: Hand it to the test
        Some(Setup { kind, container, base, storage: platform_storage_new(), written: Mutex::new(Vec::new()) })
    }

    // Define a function called put with a name and bytes - Purpose: Write an object through the real adapter and remember it for cleanup
    pub fn put(&self, name: &str, bytes: &[u8]) {
        // Conditional block: If this is the Google look-alike then seed through its JSON upload interface - Purpose: fake-gcs-server does not implement the XML put request that the adapter's library sends, so only reads can be tested for Google
        if self.kind == Kind::Google { ureq::post(&format!("{}/upload/storage/v1/b/{}/o?uploadType=media&name={}", GCS_URL, self.container, encode_segment(name))).send_bytes(bytes).expect("the seed upload to the Google look-alike failed"); }
        // Otherwise write through the real router - Purpose: Exercise the real write path
        else { self.storage.storage_adapter_write(&format!("{}/{}", self.base, name), bytes).expect("the write to the emulator failed"); }
        // Remember the name - Purpose: Delete it at the end
        self.written.lock().unwrap().push(name.to_string());
    }

    // Define a function called at with a name - Purpose: Build the full location of an object
    pub fn at(&self, name: &str) -> String { format!("{}/{}", self.base, name) }
}

// Implement the drop behavior for Setup - Purpose: Delete everything the test created even when it fails
impl Drop for Setup {
    // Define the drop function - Purpose: Clean the shared emulator
    fn drop(&mut self) {
        // Create the list of written names - Purpose: Delete each one
        let names = self.written.lock().map(|names| names.clone()).unwrap_or_default();
        // Choose the cleanup by platform - Purpose: Each emulator has its own delete calls
        match self.kind {
            // Delete from the Google look-alike - Purpose: Objects first then the bucket
            Kind::Google => { for name in names { let _ = ureq::delete(&format!("{}/storage/v1/b/{}/o/{}", GCS_URL, self.container, encode_segment(&name))).call(); } let _ = ureq::delete(&format!("{}/storage/v1/b/{}", GCS_URL, self.container)).call(); }
            // Delete from the Amazon look-alike - Purpose: Objects first then the bucket
            Kind::Amazon => { for name in names { let _ = ureq::delete(&format!("{}/{}/{}", S3_URL, self.container, name)).set("Authorization", S3_DUMMY_AUTHORIZATION).call(); } let _ = ureq::delete(&format!("{}/{}", S3_URL, self.container)).set("Authorization", S3_DUMMY_AUTHORIZATION).call(); }
            // Delete the Azure container - Purpose: Deleting the container removes its objects
            Kind::Azure => { let _ = azure_container_request("DELETE", &self.container); }
        }
    }
}

// Define a hand-written wrapper around a real emulator client - Purpose: Record the request kinds and inflate the size in header answers so the size limit can be tested without a huge upload
#[derive(Debug)]
// Define the structure of the wrapper - Purpose: Hold the real client and the recorded calls
struct InflatingStore { inner: Arc<dyn ObjectStore>, calls: Mutex<Vec<String>> }

// Implement display for the wrapper - Purpose: The store trait needs it
impl std::fmt::Display for InflatingStore {
    // Define the formatting function - Purpose: Name the wrapper
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { write!(formatter, "InflatingStore") }
}

// Rewrite the asynchronous methods the way the store trait expects - Purpose: Match the trait's signatures
#[async_trait::async_trait]
// Implement the store trait for the wrapper - Purpose: Pass every call to the real client
impl ObjectStore for InflatingStore {
    // Define the put ability - Purpose: Pass it on
    async fn put_opts(&self, location: &ObjectPath, payload: PutPayload, options: PutOptions) -> object_store::Result<PutResult> { self.inner.put_opts(location, payload, options).await }
    // Define the multipart ability - Purpose: Pass it on
    async fn put_multipart_opts(&self, location: &ObjectPath, options: PutMultipartOptions) -> object_store::Result<Box<dyn MultipartUpload>> { self.inner.put_multipart_opts(location, options).await }
    // Define the get ability - Purpose: Record the request kind and inflate header sizes
    async fn get_opts(&self, location: &ObjectPath, options: GetOptions) -> object_store::Result<GetResult> {
        // Create the flag for a header request - Purpose: Remember the kind before the options are consumed
        let is_head = options.head;
        // Record the request kind - Purpose: Prove no body was requested
        self.calls.lock().unwrap().push(format!("{}:{}", if is_head { "head" } else { "get" }, location));
        // Create the real result - Purpose: Ask the emulator for real
        let mut result = self.inner.get_opts(location, options).await?;
        // Conditional block: If this was a header request then claim a huge size - Purpose: Simulate an oversized object
        if is_head { result.meta.size = STORAGE_ADAPTER_SIZE_LIMIT + 1; }
        // Return the result - Purpose: Hand it to the adapter
        Ok(result)
    }
    // Define the delete ability - Purpose: Pass it on
    fn delete_stream(&self, locations: futures::stream::BoxStream<'static, object_store::Result<ObjectPath>>) -> futures::stream::BoxStream<'static, object_store::Result<ObjectPath>> { self.inner.delete_stream(locations) }
    // Define the recursive list ability - Purpose: Pass it on
    fn list(&self, prefix: Option<&ObjectPath>) -> futures::stream::BoxStream<'static, object_store::Result<ObjectMeta>> { self.inner.list(prefix) }
    // Define the one-level list ability - Purpose: Pass it on
    async fn list_with_delimiter(&self, prefix: Option<&ObjectPath>) -> object_store::Result<ListResult> { self.inner.list_with_delimiter(prefix).await }
    // Define the copy ability - Purpose: Pass it on
    async fn copy_opts(&self, from: &ObjectPath, to: &ObjectPath, options: CopyOptions) -> object_store::Result<()> { self.inner.copy_opts(from, to, options).await }
}

// Define a function called check_roundtrip with a setup - Purpose: Write then read back byte for byte, and check existence both ways
fn check_roundtrip(setup: &Setup) {
    // Create bytes holding every possible value - Purpose: Prove binary data survives unchanged
    let every_byte: Vec<u8> = (0..=255u8).collect();
    // Create a five megabyte pattern - Purpose: Prove a larger object survives unchanged
    let large: Vec<u8> = (0..5 * 1024 * 1024u32).map(|index| (index % 251) as u8).collect();
    // Loop block: For each object - Purpose: Check each one
    for (name, bytes) in [("round/small.bin", every_byte), ("round/large.bin", large), ("round/empty.bin", Vec::new())] {
        // Write it - Purpose: Use the real write path
        setup.put(name, &bytes);
        // Read it back - Purpose: Use the real read path
        assert_eq!(setup.storage.storage_adapter_read(&setup.at(name)).unwrap(), bytes, "{}", name);
        // Check it exists - Purpose: The true case
        assert!(setup.storage.storage_adapter_exists(&setup.at(name)), "{}", name);
    }
    // Check a missing object does not exist - Purpose: The false case
    assert!(!setup.storage.storage_adapter_exists(&setup.at("round/absent.bin")));
}

// Define a function called check_listing with a setup - Purpose: Check the listing is sorted, one level deep and made of readable locations
fn check_listing(setup: &Setup) {
    // Loop block: For each name written out of order - Purpose: Prove the listing sorts them
    for name in ["dir/b.json", "dir/c.json", "dir/a.json", "dir/deeper/x.json", "other.json"] { setup.put(name, name.as_bytes()); }
    // Check the listing under the prefix with and without a trailing slash - Purpose: Both forms must agree
    for prefix in ["dir/", "dir"] { assert_eq!(setup.storage.storage_adapter_list(&setup.at(prefix)).unwrap(), ["a.json", "b.json", "c.json"].iter().map(|name| setup.at(&format!("dir/{}", name))).collect::<Vec<_>>(), "{}", prefix); }
    // Check a listed location reads back - Purpose: Listings are usable
    assert_eq!(setup.storage.storage_adapter_read(&setup.at("dir/a.json")).unwrap(), b"dir/a.json");
    // Check an empty prefix lists nothing - Purpose: No guessing
    assert!(setup.storage.storage_adapter_list(&setup.at("nothing/")).unwrap().is_empty());
}

// Define a function called check_missing with a setup - Purpose: A missing object, and a missing container, give exit code three naming the location
fn check_missing(setup: &Setup) {
    // Create the missing object location - Purpose: Name the failing place
    let location = setup.at("none/absent.json");
    // Read it - Purpose: Get the error
    let error = setup.storage.storage_adapter_read(&location).unwrap_err();
    // Check kind, code, location and wording - Purpose: Match the tool's rules
    assert!(error.error_kind == ErrorKind::LocationUnreadable && error_model_exit_code(error.error_kind) == 3 && error.location == location && error.message.contains("not found"), "{:?}", error);
    // Create a location in a container that does not exist - Purpose: Check the other failure
    let nowhere = setup.base.replace(&setup.container, &format!("{}-nowhere", setup.container)) + "/a.json";
    // Read it - Purpose: Get the error
    let error = setup.storage.storage_adapter_read(&nowhere).unwrap_err();
    // Check it is exit code three and names the location - Purpose: Never fall back to guessing
    assert!(error_model_exit_code(error.error_kind) == 3 && error.location == nowhere, "{:?}", error);
}

// Define a function called check_oversized with a setup - Purpose: An object reported as too large is refused after a header request and its body is never requested
fn check_oversized(setup: &Setup) {
    // Write a small real object - Purpose: Something for the emulator to answer about
    setup.put("big.bin", b"tiny");
    // Create the real client for the location through the real adapter - Purpose: Wrap what the command line would really use
    let location = skew_guard_graph::location::location_parse(&setup.at("big.bin")).unwrap();
    // Build the real client by platform - Purpose: Use the platform adapter file under test
    let real: GuardResult<Arc<dyn ObjectStore>> = match setup.kind {
        // Build the Google client - Purpose: Only when its feature is on
        #[cfg(feature = "google_cloud")]
        // Route this kind to its platform adapter - Purpose: Use the vendor adapter file under test
        Kind::Google => skew_guard_graph::platform_google_cloud::platform_google_cloud_store(&location),
        // Build the Amazon client - Purpose: Only when its feature is on
        #[cfg(feature = "amazon_web_services")]
        // Route this kind to its platform adapter - Purpose: Use the vendor adapter file under test
        Kind::Amazon => skew_guard_graph::platform_amazon_web_services::platform_amazon_web_services_store(&location),
        // Build the Azure client - Purpose: Only when its feature is on
        #[cfg(feature = "microsoft_azure")]
        // Route this kind to its platform adapter - Purpose: Use the vendor adapter file under test
        Kind::Azure => skew_guard_graph::platform_microsoft_azure::platform_microsoft_azure_store(&location),
        // Refuse other combinations - Purpose: A feature that is off cannot be tested
        #[allow(unreachable_patterns)]
        // Refuse the rest with a clear message - Purpose: A switched-off feature cannot be tested
        _ => panic!("the feature for this platform is off"),
    };
    // Create the wrapper around the real client - Purpose: Record calls and inflate sizes
    let wrapper = Arc::new(InflatingStore { inner: real.unwrap(), calls: Mutex::new(Vec::new()) });
    // Create the factory handing out the wrapper - Purpose: Plug it into the real cloud adapter
    let shared = wrapper.clone();
    // Create the factory - Purpose: Every container gets the wrapper
    let factory: StoreFactory = Box::new(move |_| Ok(shared.clone()));
    // Create the adapter - Purpose: The real cloud adapter code under test
    let adapter = cloud_storage_new(factory).unwrap();
    // Read the object - Purpose: Get the refusal
    let error = adapter.storage_adapter_read(&setup.at("big.bin")).unwrap_err();
    // Check the refusal - Purpose: Exit code three and the size wording
    assert!(error_model_exit_code(error.error_kind) == 3 && error.message.contains("larger than 256 MiB"), "{:?}", error);
    // Check only a header request went out - Purpose: Prove the body was never downloaded
    assert_eq!(*wrapper.calls.lock().unwrap(), vec!["head:big.bin".to_string()]);
}

// Define a function called run with the storage and arguments - Purpose: Run one command line against the given storage
fn run(storage: &dyn StorageAdapter, arguments: &[String]) -> (i32, String, String) {
    // Create the full argument list - Purpose: Mimic a real call
    let mut full = vec!["skew_guard_graph".to_string()];
    // Add the arguments - Purpose: Build the command
    full.extend(arguments.iter().cloned());
    // Parse them - Purpose: Use the real parser
    let cli = Cli::try_parse_from(full).unwrap();
    // Create the services bundle - Purpose: Use the given storage
    let services = Services { storage, secrets: &LocalSecrets, notifier: &HttpNotifier, clock: &SystemClock };
    // Run the command - Purpose: Get the outcome
    let outcome = command_line_run(&cli, &services);
    // Return the parts - Purpose: Compare them
    (outcome.exit_code, outcome.standard_output, outcome.standard_error)
}

// Define a function called check_headline with a setup - Purpose: The check command on emulator locations gives the same result as on local files, modulo the location text
fn check_headline(setup: &Setup) {
    // Create the conformance root - Purpose: Find the fixtures
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("conformance");
    // Loop block: For each fixture - Purpose: Cover a clean, a warning and a failing case
    for name in ["fixture_four_platform_digest", "fixture_psi_warn", "fixture_kl_div_fail"] {
        // Loop block: For each file in the fixture - Purpose: Upload it through the real adapter
        for entry in std::fs::read_dir(root.join(name)).unwrap() { let entry = entry.unwrap(); setup.put(&format!("{}/{}", name, entry.file_name().to_string_lossy()), &std::fs::read(entry.path()).unwrap()); }
        // Read the case - Purpose: Know the arguments
        let case: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(root.join(name).join("case.json")).unwrap()).unwrap();
        // Create the arguments with a given location base - Purpose: Same command, different places
        let make = |place: &str| -> Vec<String> { case["arguments"].as_array().unwrap().iter().map(|item| item.as_str().unwrap().replace("{fixture}", place)).collect() };
        // Run on local files - Purpose: The reference result
        let local_place = root.join(name).to_string_lossy().to_string();
        // Run it - Purpose: Get the reference
        let reference = run(&setup.storage, &make(&local_place));
        // Run on the emulator - Purpose: The result under test
        let remote_place = setup.at(name);
        // Run it - Purpose: Get the emulator result
        let outcome = run(&setup.storage, &make(&remote_place));
        // Compare exit code, output with the location text swapped back, and error text - Purpose: Prove identical behavior
        assert_eq!((outcome.0, outcome.1.replace(&remote_place, &local_place), outcome.2.replace(&remote_place, &local_place)), reference, "{}", name);
        // Check the exit code is the one the fixture promises - Purpose: Prove the reference run is the real thing
        assert_eq!(reference.0 as i64, case["expected_exit_code"].as_i64().unwrap(), "{}", name);
    }
}

// Compile the next function only with the Google feature - Purpose: Avoid an unused function warning in other builds
#[cfg(feature = "google_cloud")]
// Define a function called check_google_write_limit with a setup - Purpose: Record, as a test, that the adapter's write reaches fake-gcs-server and is refused there with exit code three and no secret, so the limit is visible and a future emulator that accepts it is noticed
fn check_google_write_limit(setup: &Setup) {
    // Write through the real router - Purpose: Use the adapter's real put request
    let error = setup.storage.storage_adapter_write(&setup.at("limit.bin"), b"x");
    // Conditional block: If the emulator accepted the write then remove the object and fail the test so the documents are updated - Purpose: Never leave a stale claim of a limit
    if error.is_ok() { setup.written.lock().unwrap().push("limit.bin".to_string()); panic!("fake-gcs-server now accepts the XML put: update the Completion matrix and this test"); }
    // Check the error kind and code - Purpose: A refused write is the unwritable kind with exit code three
    let error = error.unwrap_err();
    // Check the details - Purpose: Exit code three, the location named, the kind unwritable
    assert!(error.error_kind == ErrorKind::LocationUnwritable && error_model_exit_code(error.error_kind) == 3 && error.location == setup.at("limit.bin"), "{:?}", error);
}

// Define a macro that writes the five tests for one platform - Purpose: Keep the three platforms exactly alike
macro_rules! platform_tests {
    // Take the module name, feature name and kind - Purpose: Generate a test module per platform
    ($module:ident, $feature:literal, $kind:expr) => {
        // Compile only with the platform feature - Purpose: Default builds contain nothing
        #[cfg(feature = $feature)]
        // Define the module - Purpose: Group test names by platform
        mod $module {
            // Import the helpers - Purpose: Use the checks above
            use super::*;
            // Mark the test - Purpose: Let cargo run it
            #[test]
            // Define the test - Purpose: Round trip and existence
            fn roundtrip_and_exists() { if let Some(setup) = Setup::new($kind, "roundtrip") { check_roundtrip(&setup); } }
            // Mark the test - Purpose: Let cargo run it
            #[test]
            // Define the test - Purpose: Sorted listing
            fn sorted_listing() { if let Some(setup) = Setup::new($kind, "listing") { check_listing(&setup); } }
            // Mark the test - Purpose: Let cargo run it
            #[test]
            // Define the test - Purpose: Missing object and missing container
            fn missing_gives_exit_three() { if let Some(setup) = Setup::new($kind, "missing") { check_missing(&setup); } }
            // Mark the test - Purpose: Let cargo run it
            #[test]
            // Define the test - Purpose: Oversized refusal
            fn oversized_is_refused_after_head_only() { if let Some(setup) = Setup::new($kind, "oversized") { check_oversized(&setup); } }
            // Mark the test - Purpose: Let cargo run it
            #[test]
            // Define the test - Purpose: Headline command equals local
            fn headline_command_matches_local() { if let Some(setup) = Setup::new($kind, "headline") { check_headline(&setup); } }
        }
    };
}

// Generate the Google tests - Purpose: Run against fake-gcs-server
platform_tests!(google_cloud, "google_cloud", Kind::Google);
// Compile only with the Google feature - Purpose: Default builds contain nothing
#[cfg(feature = "google_cloud")]
// Define the module - Purpose: Hold the one extra Google test
mod google_cloud_limit {
    // Import the helpers - Purpose: Use the check above
    use super::*;
    // Mark the test - Purpose: Let cargo run it
    #[test]
    // Define the test - Purpose: Record the emulator's write limit
    fn emulator_refuses_the_xml_put_request() { if let Some(setup) = Setup::new(Kind::Google, "writelimit") { check_google_write_limit(&setup); } }
}
// Generate the Amazon tests - Purpose: Run against moto
platform_tests!(amazon_web_services, "amazon_web_services", Kind::Amazon);
// Generate the Azure tests - Purpose: Run against Azurite
platform_tests!(microsoft_azure, "microsoft_azure", Kind::Azure);
