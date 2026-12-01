//! Server-side application: session boot (metadata propagation) and the
//! server-side cell locator over a stored notebook document.

pub mod notebook;
pub mod session;

pub use notebook::cell_by_id;
pub use session::{dynrt_of, exposed_slugs, metadata_of, notebook_metadata};
