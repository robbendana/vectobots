//! The product's name, in one place. Bot prompts, `botctl` help, page titles and every sentence a person
//! or a Bot reads take the name from here. The web gets it from `/api/state` (`product`) and from the
//! placeholder `{{product}}`, which `fill` replaces in the static files as they are served.
//! Nothing else is renamed: the crate, the binaries, the folders and the addresses keep their names.

pub const PRODUCT: &str = "VectoBots";

/// The placeholder a static file holds where the name goes.
pub const PLACEHOLDER: &str = "{{product}}";

/// A served file with the name filled in.
#[allow(dead_code)] // the botctl binary shares this file and only needs the name
pub fn fill(text: &str) -> String {
    text.replace(PLACEHOLDER, PRODUCT)
}
