use crate::validation_error::ValidationError;

type Rule<T> = Box<dyn Fn(&T) -> Option<String> + Send + Sync>;

pub struct FieldValidator<T> {
    field_name: String,
    rules: Vec<Rule<T>>,
}

impl<T> FieldValidator<T> {
    pub fn new(field_name: impl Into<String>) -> Self {
        Self {
            field_name: field_name.into(),
            rules: Vec::new(),
        }
    }

    pub fn rule(mut self, f: impl Fn(&T) -> Option<String> + Send + Sync + 'static) -> Self {
        self.rules.push(Box::new(f));
        self
    }

    pub fn validate(&self, value: &T) -> Vec<ValidationError> {
        self.rules
            .iter()
            .filter_map(|r| r(value).map(|msg| ValidationError::new(&self.field_name, msg)))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_field_validator_new() {
        let validator: FieldValidator<String> = FieldValidator::new("test_field");
        assert_eq!(validator.field_name, "test_field");
        assert!(validator.rules.is_empty());
    }

    #[test]
    fn test_field_validator_rule_and_validate() {
        let validator = FieldValidator::new("test_field")
            .rule(|s: &String| {
                if s.is_empty() {
                    Some("empty".into())
                } else {
                    None
                }
            })
            .rule(|s: &String| {
                if s.len() < 3 {
                    Some("too short".into())
                } else {
                    None
                }
            });

        let errors = validator.validate(&"".to_string());
        assert_eq!(errors.len(), 2);
        assert_eq!(errors[0].message, "empty");
        assert_eq!(errors[1].message, "too short");

        let errors = validator.validate(&"ab".to_string());
        assert_eq!(errors.len(), 1);
        assert_eq!(errors[0].message, "too short");

        let errors = validator.validate(&"abc".to_string());
        assert!(errors.is_empty());
    }
}
