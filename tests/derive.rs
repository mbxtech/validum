use validum::{Validate, Validation, ValidationError};

fn no_admin(s: &String) -> Option<String> {
    (s == "admin").then(|| "reserved".to_string())
}

#[derive(Validate)]
struct Address {
    #[validate(required)]
    zip: String,
}

#[derive(Validate)]
struct User {
    #[validate(required, min_len = 3, max_len(10, message = "too long"), custom = no_admin)]
    name: String,
    #[validate(pattern = r"^[^@\s]+@[^@\s]+$")]
    email: String,
    #[validate(min = 18, max = 130)]
    age: u32,
    #[validate(must_be_true)]
    accepted: bool,
    #[validate(required(message = "bio missing"), max_len = 5)]
    bio: Option<String>,
    #[validate(max_items = 2, each(min_len = 2))]
    tags: Option<Vec<String>>,
    #[validate(min_items = 1)]
    roles: Vec<String>,
    #[validate(nested)]
    address: Address,
    #[validate(nested)]
    others: Option<Vec<Address>>,
}

fn valid_user() -> User {
    User {
        name: "alice".into(),
        email: "a@b.c".into(),
        age: 30,
        accepted: true,
        bio: Some("hi".into()),
        tags: Some(vec!["ab".into()]),
        roles: vec!["dev".into()],
        address: Address {
            zip: "12345".into(),
        },
        others: Some(vec![Address { zip: "1".into() }]),
    }
}

fn errors(u: &User) -> Vec<ValidationError> {
    u.validate().err().unwrap_or_default()
}

fn has(errs: &[ValidationError], field: &str, message: &str) -> bool {
    errs.iter()
        .any(|e| e.field == field && e.message == message)
}

#[test]
fn valid_struct_passes() {
    assert_eq!(valid_user().validate(), Ok(()));
}

#[test]
fn string_rules_and_custom_messages() {
    let mut u = valid_user();
    u.name = "averyveryverylongname".into();
    u.email = "not-an-email".into();
    let errs = errors(&u);
    assert!(has(&errs, "name", "too long"));
    assert!(errs
        .iter()
        .any(|e| e.field == "email" && e.message.starts_with("must match pattern")));

    u.name = "admin".into();
    assert!(has(&errors(&u), "name", "reserved"));

    u.name = "  ".into();
    let errs = errors(&u);
    assert!(has(&errs, "name", "must be provided"));
    assert!(has(&errs, "name", "length must be at least 3"));
}

#[test]
fn numeric_and_bool_rules() {
    let mut u = valid_user();
    u.age = 17;
    u.accepted = false;
    let errs = errors(&u);
    assert!(has(&errs, "age", "must be >= 18"));
    assert!(has(&errs, "accepted", "must be true"));

    u.age = 131;
    assert!(has(&errors(&u), "age", "must be <= 130"));
}

#[test]
fn option_required_and_unwrapping() {
    let mut u = valid_user();
    u.bio = None;
    u.tags = None;
    u.others = None;
    let errs = errors(&u);
    assert_eq!(errs, vec![ValidationError::new("bio", "bio missing")]);

    u.bio = Some("too long bio".into());
    assert!(has(&errors(&u), "bio", "length must be at most 5"));
}

#[test]
fn collection_rules() {
    let mut u = valid_user();
    u.tags = Some(vec!["ab".into(), "x".into(), "cd".into()]);
    u.roles = vec![];
    let errs = errors(&u);
    assert!(has(&errs, "tags", "must contain at most 2 items"));
    assert!(has(&errs, "tags[1]", "length must be at least 2"));
    assert!(has(&errs, "roles", "must contain at least 1 items"));
}

#[test]
fn nested_rules_prefix_field_paths() {
    let mut u = valid_user();
    u.address.zip = "".into();
    u.others = Some(vec![
        Address { zip: "1".into() },
        Address { zip: " ".into() },
    ]);
    let errs = errors(&u);
    assert!(has(&errs, "address.zip", "must be provided"));
    assert!(has(&errs, "others[1].zip", "must be provided"));
    assert_eq!(errs.len(), 2);
}
