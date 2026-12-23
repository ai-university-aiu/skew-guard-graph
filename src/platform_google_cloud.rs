// Import the error helpers - Purpose: Report a client that cannot be created
use crate::error_model::{error_model_new, ErrorKind, GuardResult};
// Import the location type - Purpose: Read the container and account names
use crate::location::Location;
// Import the vendor builder - Purpose: Build the client from the standard credential search, only inside this platform adapter
use object_store::gcp::{GcpCredential, GoogleCloudStorageBuilder};
// Import the option and static credential helpers - Purpose: Allow plain http and an empty credential for the emulator only
use object_store::{ClientOptions, StaticCredentialProvider};
// Import the store trait - Purpose: Return the client behind the common interface
use object_store::ObjectStore;
// Import the shared pointer - Purpose: Share the client
use std::sync::Arc;

// Define a function called platform_google_cloud_emulator_address with the raw setting text - Purpose: Turn the standard emulator host setting into a plain web address, accepting both host:port and a full address
pub fn platform_google_cloud_emulator_address(setting: &str) -> String {
    // Create the trimmed text without a trailing slash - Purpose: Avoid double slashes in request addresses
    let trimmed = setting.trim().trim_end_matches('/');
    // Conditional block: If the setting already names a scheme then keep it - Purpose: Respect an explicit http or https choice
    if trimmed.starts_with("http://") || trimmed.starts_with("https://") { return trimmed.to_string(); }
    // Return the host with plain http - Purpose: The emulator convention is a bare host and port served over http
    format!("http://{}", trimmed)
}

// Define a function called platform_google_cloud_store with a location - Purpose: Build the Google Cloud Storage client using the platform's standard credential search, so the core never sees a credential
pub fn platform_google_cloud_store(location: &Location) -> GuardResult<Arc<dyn ObjectStore>> {
    // Create the builder from the standard environment settings and name the bucket - Purpose: Let environment variables, credential files or an attached service identity supply access
    let mut builder = GoogleCloudStorageBuilder::from_env().with_bucket_name(&location.container);
    // Conditional block: If the standard emulator host setting is present and not empty then point the client at it with no credentials - Purpose: Let tests and offline work use a local look-alike service, as Google's own client libraries allow
    if let Some(host) = std::env::var("STORAGE_EMULATOR_HOST").ok().filter(|text| !text.trim().is_empty()) {
        // Create the builder aimed at the emulator with an empty bearer value and plain http allowed - Purpose: The emulator needs no secret and the real service is never contacted
        builder = builder.with_base_url(&platform_google_cloud_emulator_address(&host)).with_credentials(Arc::new(StaticCredentialProvider::new(GcpCredential { bearer: String::new() }))).with_client_options(ClientOptions::new().with_allow_http(true));
    }
    // Build the client or report a short error without library text - Purpose: Never put a secret or a guess in an error
    let client = builder.build().map_err(|_| error_model_new(ErrorKind::LocationUnreadable, "Cannot create the Google Cloud Storage client; the standard credential settings are missing or incomplete", &location.container, "Set the standard credential settings for the platform or attach a service identity"))?;
    // Return the client behind the common interface - Purpose: Let the core stay unaware of the vendor
    Ok(Arc::new(client))
}

// Compile the tests only when testing - Purpose: Keep them out of release builds
#[cfg(test)]
// Define the test module - Purpose: Check the emulator address helper
mod tests {
    // Import the helper - Purpose: Test it
    use super::platform_google_cloud_emulator_address;

    // Mark the next function as a test - Purpose: Let cargo run it
    #[test]
    // Define a test - Purpose: Check every accepted form of the standard emulator host setting
    fn emulator_address_accepts_host_port_and_full_addresses() {
        // Check the bare form - Purpose: The convention used by Google's own libraries
        assert_eq!(platform_google_cloud_emulator_address("127.0.0.1:4443"), "http://127.0.0.1:4443");
        // Check the full http form with a trailing slash and spaces - Purpose: Tidy input
        assert_eq!(platform_google_cloud_emulator_address(" http://localhost:9023/ "), "http://localhost:9023");
        // Check the https form - Purpose: Keep an explicit scheme
        assert_eq!(platform_google_cloud_emulator_address("https://emulator.example:4443"), "https://emulator.example:4443");
    }
}
