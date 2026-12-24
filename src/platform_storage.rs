// Import the error helpers - Purpose: Build refusal errors
use crate::error_model::GuardResult;
// Import the platform helpers - Purpose: Route by scheme
use crate::location::{location_platform_of, Platform};
// Import the local adapter and the trait - Purpose: Serve local paths and refuse cloud schemes that are not built
use crate::storage_adapter::{LocalStorage, StorageAdapter};

// Define a structure called PlatformStorage - Purpose: Route every location to the local adapter or the cloud adapter built for its platform
pub struct PlatformStorage {
    // Declare the field local - Purpose: Serve plain paths and refuse unbuilt cloud schemes
    local: LocalStorage,
    // Declare the field cloud - Purpose: Hold the cloud adapter, created on first use so default runs never touch it
    #[cfg(feature = "cloud_storage")]
    // Declare the field cloud as a lazily created adapter result - Purpose: Create the cloud adapter only when a cloud location is used
    cloud: std::sync::OnceLock<GuardResult<crate::cloud_storage::CloudStorage>>,
}

// Define a function called platform_storage_new - Purpose: Create the router the command line uses
pub fn platform_storage_new() -> PlatformStorage {
    // Return the router with an empty cloud slot - Purpose: Start without any cloud work
    PlatformStorage { local: LocalStorage, #[cfg(feature = "cloud_storage")] cloud: std::sync::OnceLock::new() }
}

// Define a function called platform_storage_is_built with a platform - Purpose: Say whether this build includes the platform's adapter
pub fn platform_storage_is_built(platform: Platform) -> bool {
    // Conditional block: Choose by platform - Purpose: Read the compile-time feature flags
    match platform {
        // If local then always built - Purpose: The open source path needs no feature
        Platform::Local => true,
        // If Google then the feature flag decides - Purpose: Keep the default build free of cloud code
        Platform::GoogleCloud => cfg!(feature = "google_cloud"),
        // If Amazon then the feature flag decides - Purpose: Keep the default build free of cloud code
        Platform::AmazonWebServices => cfg!(feature = "amazon_web_services"),
        // If Azure then the feature flag decides - Purpose: Keep the default build free of cloud code
        Platform::MicrosoftAzure => cfg!(feature = "microsoft_azure"),
    }
}

// Compile the next function only when a cloud feature is on - Purpose: Keep the default build free of cloud code
#[cfg(feature = "cloud_storage")]
// Define a function called platform_storage_build_client with a location - Purpose: Pick the platform adapter for a built feature
fn platform_storage_build_client(location: &crate::location::Location) -> GuardResult<std::sync::Arc<dyn object_store::ObjectStore>> {
    // Conditional block: Choose by platform - Purpose: Each platform has its own adapter file
    match location.platform {
        // If Google then use its adapter - Purpose: Only when built
        #[cfg(feature = "google_cloud")]
        // Declare the field cloud as a lazily created adapter result - Purpose: Create the cloud adapter only when a cloud location is used
        Platform::GoogleCloud => crate::platform_google_cloud::platform_google_cloud_store(location),
        // If Amazon then use its adapter - Purpose: Only when built
        #[cfg(feature = "amazon_web_services")]
        // Route this platform to its adapter - Purpose: Only compiled when its feature is on
        Platform::AmazonWebServices => crate::platform_amazon_web_services::platform_amazon_web_services_store(location),
        // If Azure then use its adapter - Purpose: Only when built
        #[cfg(feature = "microsoft_azure")]
        // Route this platform to its adapter - Purpose: Only compiled when its feature is on
        Platform::MicrosoftAzure => crate::platform_microsoft_azure::platform_microsoft_azure_store(location),
        // Otherwise refuse - Purpose: Never fall back to guessing
        _ => Err(crate::error_model::error_model_new(crate::error_model::ErrorKind::LocationUnreadable, "No adapter for this platform is built", &location.container, "Build with the matching feature flag")),
    }
}

// Define the methods of PlatformStorage - Purpose: Group the routing helper
impl PlatformStorage {
    // Define a function called platform_storage_pick with a location - Purpose: Return the cloud adapter for a built cloud scheme or nothing for the local path
    fn platform_storage_pick(&self, location: &str) -> Option<GuardResult<&dyn StorageAdapter>> {
        // Create the platform from the scheme - Purpose: Decide where the location goes
        let platform = location_platform_of(location);
        // Conditional block: If the platform is not built then use the local adapter, which refuses honestly - Purpose: Keep the NOT BUILT answer in the default build
        if !platform_storage_is_built(platform) || platform == Platform::Local { return None; }
        // Return the cloud adapter or its creation error - Purpose: Serve the location
        #[cfg(feature = "cloud_storage")]
        // Return the cloud adapter or its creation error - Purpose: Serve cloud locations when a cloud feature is built
        return Some(self.cloud.get_or_init(|| crate::cloud_storage::cloud_storage_new(Box::new(platform_storage_build_client))).as_ref().map(|adapter| adapter as &dyn StorageAdapter).map_err(|error| error.clone()));
        // Return nothing when no cloud feature exists - Purpose: Keep the default build free of cloud code
        #[cfg(not(feature = "cloud_storage"))]
        // Return nothing - Purpose: Keep the default build free of cloud code
        None
    }
}

// Implement StorageAdapter for PlatformStorage - Purpose: Let the command line use one adapter for every location form
impl StorageAdapter for PlatformStorage {
    // Define the read ability - Purpose: Route a read
    fn storage_adapter_read(&self, location: &str) -> GuardResult<Vec<u8>> {
        // Conditional block: Choose the adapter - Purpose: Cloud or local
        match self.platform_storage_pick(location) { Some(Ok(adapter)) => adapter.storage_adapter_read(location), Some(Err(error)) => Err(error), None => self.local.storage_adapter_read(location) }
    }
    // Define the write ability - Purpose: Route a write
    fn storage_adapter_write(&self, location: &str, bytes: &[u8]) -> GuardResult<()> {
        // Conditional block: Choose the adapter - Purpose: Cloud or local
        match self.platform_storage_pick(location) { Some(Ok(adapter)) => adapter.storage_adapter_write(location, bytes), Some(Err(error)) => Err(error), None => self.local.storage_adapter_write(location, bytes) }
    }
    // Define the list ability - Purpose: Route a listing
    fn storage_adapter_list(&self, prefix: &str) -> GuardResult<Vec<String>> {
        // Conditional block: Choose the adapter - Purpose: Cloud or local
        match self.platform_storage_pick(prefix) { Some(Ok(adapter)) => adapter.storage_adapter_list(prefix), Some(Err(error)) => Err(error), None => self.local.storage_adapter_list(prefix) }
    }
    // Define the exists ability - Purpose: Route an existence check
    fn storage_adapter_exists(&self, location: &str) -> bool {
        // Conditional block: Choose the adapter - Purpose: Cloud or local
        match self.platform_storage_pick(location) { Some(Ok(adapter)) => adapter.storage_adapter_exists(location), Some(Err(_)) => false, None => self.local.storage_adapter_exists(location) }
    }
}
