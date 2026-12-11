pub fn optional<T>(
    rule: impl Fn(&T) -> Option<String> + Send + Sync + 'static,
) -> impl Fn(&Option<T>) -> Option<String> + Send + Sync + 'static {
    move |opt| match opt {
        Some(v) => rule(v),
        None => None,
    }
}

pub mod str_rules {
    use regex::Regex;
    pub fn required() -> impl Fn(&String) -> Option<String> + Send + Sync + 'static {
        |s: &String| {
            if s.trim().is_empty() {
                Some("must be provided".into())
            } else {
                None
            }
        }
    }

    pub fn min_len(min: usize) -> impl Fn(&String) -> Option<String> + Send + Sync + 'static {
        move |s: &String| {
            if s.len() < min {
                Some(format!("length must be at least {min}"))
            } else {
                None
            }
        }
    }

    pub fn max_len(max: usize) -> impl Fn(&String) -> Option<String> + Send + Sync + 'static {
        move |s: &String| {
            if s.len() > max {
                Some(format!("length must be at most {max}"))
            } else {
                None
            }
        }
    }

    #[allow(dead_code)]
    pub fn pattern(regex: Regex) -> impl Fn(&String) -> Option<String> + Send + Sync + 'static {
        move |s: &String| {
            if !regex.is_match(s) {
                Some(format!("must match pattern {}", regex.as_str()))
            } else {
                None
            }
        }
    }
}

pub mod num_rules {
    pub fn min<T>(min: T) -> impl Fn(&T) -> Option<String> + Send + Sync + 'static
    where
        T: PartialOrd + std::fmt::Display + Send + Sync + 'static,
    {
        move |v: &T| {
            if *v < min {
                Some(format!("must be >= {min}"))
            } else {
                None
            }
        }
    }

    pub fn max<T>(max: T) -> impl Fn(&T) -> Option<String> + Send + Sync + 'static
    where
        T: PartialOrd + std::fmt::Display + Send + Sync + 'static,
    {
        move |v: &T| {
            if *v > max {
                Some(format!("must be <= {max}"))
            } else {
                None
            }
        }
    }
}

pub mod bool_rules {
    #[allow(dead_code)]
    pub fn must_be_true() -> impl Fn(&bool) -> Option<String> + Send + Sync + 'static {
        |b: &bool| {
            if !*b {
                Some("must be true".into())
            } else {
                None
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use regex::Regex;

    #[test]
    fn test_optional() {
        let rule = str_rules::required();
        let optional_rule = optional(rule);

        assert_eq!(optional_rule(&None), None);
        assert_eq!(
            optional_rule(&Some("".to_string())),
            Some("must be provided".into())
        );
        assert_eq!(optional_rule(&Some("val".to_string())), None);
    }

    #[test]
    fn test_str_rules() {
        let req = str_rules::required();
        assert_eq!(req(&"".to_string()), Some("must be provided".into()));
        assert_eq!(req(&"  ".to_string()), Some("must be provided".into()));
        assert_eq!(req(&"val".to_string()), None);

        let min = str_rules::min_len(3);
        assert_eq!(
            min(&"ab".to_string()),
            Some("length must be at least 3".into())
        );
        assert_eq!(min(&"abc".to_string()), None);

        let max = str_rules::max_len(3);
        assert_eq!(
            max(&"abcd".to_string()),
            Some("length must be at most 3".into())
        );
        assert_eq!(max(&"abc".to_string()), None);

        let pat = str_rules::pattern(Regex::new(r"^\d+$").unwrap());
        assert_eq!(
            pat(&"abc".to_string()),
            Some("must match pattern ^\\d+$".into())
        );
        assert_eq!(pat(&"123".to_string()), None);
    }

    #[test]
    fn test_num_rules() {
        let min = num_rules::min(10);
        assert_eq!(min(&9), Some("must be >= 10".into()));
        assert_eq!(min(&10), None);

        let max = num_rules::max(10);
        assert_eq!(max(&11), Some("must be <= 10".into()));
        assert_eq!(max(&10), None);
    }

    #[test]
    fn test_bool_rules() {
        let must_be_true = bool_rules::must_be_true();
        assert_eq!(must_be_true(&false), Some("must be true".into()));
        assert_eq!(must_be_true(&true), None);
    }
}
