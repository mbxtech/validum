//! Provides the [`Validation`] trait, [`ValidationError`] / [`ValidationResult`], reusable
//! rule builders in [`validators`] and the `#[derive(Validate)]` macro
//! (see `validum-derive` for the supported rules).

// Lets the derive's `::validum::...` paths resolve inside this crate as well.
extern crate self as validum;

pub mod field_validator;
pub mod validation_error;
pub mod validation_result;
pub mod validation_trait;
pub mod validators;

pub use validum_derive::Validate;
pub use validation_error::ValidationError;
pub use validation_result::ValidationResult;
pub use validation_trait::Validation;

/// Re-exports used by generated code. Not part of the public API.
#[doc(hidden)]
pub mod __private {
    pub use regex;
}
