use crate::validation_error::ValidationError;

pub type ValidationResult = Result<(), Vec<ValidationError>>;
