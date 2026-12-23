// Import the error helpers - Purpose: Report a client that cannot be created
use crate::error_model::{error_model_new, ErrorKind, GuardResult};
// Import the location type - Purpose: Read the container and account names
use crate::location::Location;
// Import the vendor builder - Purpose: Build the client from the standard credential search, only inside this platform adapter
use object_store::aws::AmazonS3Builder;
// Import the store trait - Purpose: Return the client behind the common interface
use object_store::ObjectStore;
// Import the shared pointer - Purpose: Share the client
use std::sync::Arc;

// Define a function called platform_amazon_web_services_store with a location - Purpose: Build the Amazon Simple Storage Service client using the platform's standard credential search, so the core never sees a credential
pub fn platform_amazon_web_services_store(location: &Location) -> GuardResult<Arc<dyn ObjectStore>> {
    // Create the builder from the standard environment settings and name the bucket - Purpose: Let environment variables, credential files or an attached service identity supply access
    let builder = AmazonS3Builder::from_env().with_bucket_name(&location.container);
    // Build the client or report a short error without library text - Purpose: Never put a secret or a guess in an error
    let client = builder.build().map_err(|_| error_model_new(ErrorKind::LocationUnreadable, "Cannot create the Amazon Simple Storage Service client; the standard credential settings are missing or incomplete", &location.container, "Set the standard credential settings for the platform or attach a service identity"))?;
    // Return the client behind the common interface - Purpose: Let the core stay unaware of the vendor
    Ok(Arc::new(client))
}
