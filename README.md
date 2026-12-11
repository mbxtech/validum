# validum

**Declarative struct validation for Rust.** Annotate your struct fields with rules like
`required`, `min_len`, `pattern` or `nested`, derive `Validate`, and call `.validate()`
to get back a list of every problem it found, with a field path for each one.

```rust
#[derive(Validate)]
struct SignUp {
    #[validate(required, min_len = 3, max_len = 20)]
    username: String,
    #[validate(min = 18)]
    age: u32,
}
```

The style follows Java Bean Validation (`@NotBlank`, `@Size`, `@Valid`, …), adapted to Rust:

- **Checked at compile time.** Unknown rules, missing values and invalid regular expressions
  are compile errors that point at the attribute.
- **No runtime reflection.** The derive generates plain Rust code. Each regex is compiled
  once, on first use.
- **Reports every error.** Validation does not stop at the first failure. You get every
  error, each with a path such as `address.zip` or `tags[2]`.
- **Handles `Option` and `Vec`.** `Option<T>` fields are unwrapped automatically (`None`
  is valid unless the field is `required`). `Vec<T>` elements can be validated one by one.
- **Serializable errors.** `ValidationError` implements `serde::Serialize`, so you can
  return it straight from an HTTP API.

## Quickstart

### 1. Add the dependency

validum is not published on crates.io yet. Add it as a path (or git) dependency:

```toml
[dependencies]
validum = { path = "../validum" }
```

Requires **Rust 1.80 or newer** (the generated code uses `std::sync::LazyLock`).

### 2. Annotate a struct

```rust
use validum::{Validate, Validation};

fn not_reserved(name: &String) -> Option<String> {
    (name == "admin").then(|| "is a reserved name".to_string())
}

#[derive(Validate)]
struct Address {
    #[validate(required)]
    street: String,
    #[validate(pattern = r"^\d{5}$")]
    zip: String,
}

#[derive(Validate)]
struct SignUp {
    #[validate(required, min_len = 3, max_len(20, message = "is too long"), custom = not_reserved)]
    username: String,
    #[validate(pattern = r"^[^@\s]+@[^@\s]+\.[^@\s]+$")]
    email: String,
    #[validate(min = 18, max = 130)]
    age: u32,
    #[validate(must_be_true(message = "terms must be accepted"))]
    accepted_terms: bool,
    #[validate(max_len = 160)]          // None is valid, Some(..) is checked
    bio: Option<String>,
    #[validate(max_items = 5, each(min_len = 2))]
    tags: Vec<String>,
    #[validate(nested)]
    address: Address,
}
```

### 3. Validate

```rust
fn main() {
    let input = SignUp {
        username: "al".into(),
        email: "not-an-email".into(),
        age: 16,
        accepted_terms: false,
        bio: None,
        tags: vec!["rust".into(), "x".into()],
        address: Address { street: " ".into(), zip: "123".into() },
    };

    match input.validate() {
        Ok(()) => println!("valid"),
        Err(errors) => {
            for e in &errors {
                println!("{e}");
            }
        }
    }
}
```

Output:

```text
username: length must be at least 3
email: must match pattern ^[^@\s]+@[^@\s]+\.[^@\s]+$
age: must be >= 18
accepted_terms: terms must be accepted
tags[1]: length must be at least 2
address.street: must be provided
address.zip: must match pattern ^\d{5}$
```

## Rules at a glance

| Rule | Applies to | Fails when |
|---|---|---|
| `required` | `String`, `Option<T>` | String is empty or whitespace only; Option is `None` |
| `min_len = n` / `max_len = n` | `String` | byte length is `< n` / `> n` |
| `pattern = "regex"` | `String` | the regex does not match |
| `min = x` / `max = x` | any `PartialOrd + Display` | value is `< x` / `> x` |
| `must_be_true` | `bool` | value is `false` |
| `custom = path::to::fn` | any `T` | `fn(&T) -> Option<String>` returns `Some(msg)` |
| `min_items = n` / `max_items = n` | anything with `.len()` | length is `< n` / `> n` |
| `each(rules…)` | `Vec<T>` | any element fails one of the inner rules |
| `nested` | `T: Validation`, also inside `Option`/`Vec` | the nested value's `validate()` fails |

Every rule except `nested` takes a custom message:
`min_len(3, message = "too short")`, `required(message = "mandatory")`.

See [docs/TECHNICAL.md](docs/TECHNICAL.md) for the full reference: what each rule does exactly,
how `Option`/`Vec` are handled, the generated code, the manual `FieldValidator` API, and the
known limitations.

## Project layout

```text
validum/
├── src/              # runtime crate `validum`: trait, error type, rule functions
├── validum-derive/   # proc-macro crate `validum_derive`: #[derive(Validate)]
└── tests/derive.rs   # integration tests for the derive
```

## Development

```sh
cargo test --workspace      # unit and integration tests
cargo clippy --workspace    # lints configured in Cargo.toml / clippy.toml
```

## License

Licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE) or <http://www.apache.org/licenses/LICENSE-2.0>)
- MIT license ([LICENSE-MIT](LICENSE-MIT) or <http://opensource.org/licenses/MIT>)

at your option.

### Contribution

Unless you explicitly state otherwise, any contribution intentionally submitted
for inclusion in the work by you, as defined in the Apache-2.0 license, shall be
dual licensed as above, without any additional terms or conditions.
