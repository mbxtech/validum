//! `#[derive(Validate)]`: declarative validation in the style of Java Bean Validation.
//!
//! ```ignore
//! #[derive(Validate)]
//! struct CreateUser {
//!     #[validate(required, min_len = 3, max_len = 50)]
//!     name: String,
//!     #[validate(pattern = r"^[^@\s]+@[^@\s]+$")]
//!     email: String,
//!     #[validate(min = 18, max(130, message = "unrealistic"))]
//!     age: u32,
//!     #[validate(max_len = 200)]            // Option<T> is detected automatically
//!     bio: Option<String>,
//!     #[validate(max_items = 5, each(min_len = 2, max_len = 20))]
//!     tags: Option<Vec<String>>,
//!     #[validate(nested)]
//!     address: Address,
//! }
//! ```
//!
//! Supported rules (field level):
//! - `required`                 – String: not empty/whitespace; Option: must be `Some`
//! - `min_len = n`, `max_len = n`
//! - `pattern = "regex"`        – the regex is checked at compile time and compiled only once
//! - `min = x`, `max = x`       – anything with `PartialOrd + Display`
//! - `must_be_true`
//! - `custom = path::to::fn`    – `fn(&T) -> Option<String>`
//! - `min_items = n`, `max_items = n` – number of elements of a collection (anything with `.len()`)
//! - `each(rules...)`           – applies the rules to every element of a `Vec<T>` (`tags[2]`)
//! - `nested`                   – the type implements `Validation` itself; may be nested in `Option`/`Vec` at any depth (`Option<Vec<Address>>` → `addr[1].zip`)
//!
//! `Option<T>` is unwrapped transparently for every rule except `required`: `None` is valid.
//!
//! Every rule can also be written in list form with its own message:
//! `min_len(3, message = "too short")`, `required(message = "mandatory field")`.
//!
//! Struct level: `#[validate(path = my_crate::reexported::validation)]` sets the path
//! to the validation runtime (default: `::validum`). Only needed when the
//! runtime crate is renamed or re-exported.
//!
//! Do not use this crate directly: `validum::Validate` re-exports the derive.

mod parsing;
mod rule;
use crate::rule::expand;
use proc_macro::TokenStream;
use syn::{parse_macro_input, DeriveInput};

#[proc_macro_derive(Validate, attributes(validate))]
pub fn derive_validate(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    expand(&input)
        .unwrap_or_else(|e| e.to_compile_error())
        .into()
}
