# validum: technical documentation

This document describes how validum is built, exactly what each rule does, and how to extend
it. For a short introduction, see the [README](../README.md).

## Contents

1. [Architecture](#1-architecture)
2. [Runtime API (`validum`)](#2-runtime-api-validum)
3. [The derive macro (`validum_derive`)](#3-the-derive-macro-validum_derive)
4. [Rule reference](#4-rule-reference)
5. [Handling `Option`, `Vec` and nesting](#5-handling-option-vec-and-nesting)
6. [Field paths and error order](#6-field-paths-and-error-order)
7. [Generated code](#7-generated-code)
8. [Compile-time diagnostics](#8-compile-time-diagnostics)
9. [Manual validation with `FieldValidator`](#9-manual-validation-with-fieldvalidator)
10. [Limitations and pitfalls](#10-limitations-and-pitfalls)
11. [Extending validum: adding a rule](#11-extending-validum-adding-a-rule)
12. [Testing and lints](#12-testing-and-lints)

---

## 1. Architecture

validum is a Cargo workspace with two crates:

| Crate | Kind | Responsibility |
|---|---|---|
| `validum` (root, `src/`) | library | Runtime types (`Validation`, `ValidationError`, `ValidationResult`), the rule functions in `validators`, `FieldValidator`, and the re-export of the derive |
| `validum_derive` (`validum-derive/`) | `proc-macro` | Parses `#[validate(...)]` attributes and generates an `impl Validation` |

Proc-macro crates can only export macros, so the split is required. Users depend only on
`validum`. It re-exports the macro as `validum::Validate`, so `validum_derive` never has to
appear in a user's `Cargo.toml`.

```text
 user struct + #[validate(...)]
            │
            ▼
 validum_derive::derive_validate         (validum-derive/src/lib.rs)
            │  parse_struct_path()        struct-level `path = ...`
            │  parse_field_rules()        field attributes → Vec<Rule>   (parsing.rs)
            │  gen_rule() / gen_nested()  Rule → TokenStream             (rule.rs)
            ▼
 impl ::validum::validation_trait::Validation for T { fn validate(&self) ... }
            │  calls at runtime
            ▼
 ::validum::validators::{str_rules, num_rules, bool_rules}   (src/validators.rs)
 ::validum::validation_error::ValidationError                (src/validation_error.rs)
```

### Source files

| File | Contents |
|---|---|
| `src/lib.rs` | Module declarations, public re-exports, `#[doc(hidden)] __private` (re-exports `regex` for generated code), `extern crate self as validum` |
| `src/validation_trait.rs` | `trait Validation` |
| `src/validation_result.rs` | `type ValidationResult = Result<(), Vec<ValidationError>>` |
| `src/validation_error.rs` | `struct ValidationError { field, message }` |
| `src/validators.rs` | Rule builders: `optional`, `str_rules`, `num_rules`, `bool_rules` |
| `src/field_validator.rs` | `FieldValidator<T>`: a builder that combines rules for one value |
| `validum-derive/src/lib.rs` | Entry point `#[proc_macro_derive(Validate, attributes(validate))]` |
| `validum-derive/src/parsing.rs` | Attribute parsing and type inspection helpers |
| `validum-derive/src/rule.rs` | `Rule` / `RuleKind` and code generation |
| `tests/derive.rs` | End-to-end tests of the derive |

### Dependencies

- Runtime: `serde` (with the `derive` feature, for `ValidationError`) and `regex`.
- Derive: `syn` (`full`), `quote`, `proc-macro2`, and `regex`. The derive uses `regex` to
  check patterns at compile time.

**Minimum Rust version:** 1.80, because generated code uses `std::sync::LazyLock`.

---

## 2. Runtime API (`validum`)

### `Validation`

```rust
pub trait Validation {
    fn validate(&self) -> ValidationResult;
}
```

`#[derive(Validate)]` implements this trait. You can also implement it by hand, for example
for cross-field checks. A hand-written implementation works with `#[validate(nested)]` the
same way a derived one does.

### `ValidationResult`

```rust
pub type ValidationResult = Result<(), Vec<ValidationError>>;
```

`Ok(())` means valid. `Err(errors)` always contains at least one error when the derive
produced it.

### `ValidationError`

```rust
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ValidationError {
    pub field: String,    // path, e.g. "address.zip" or "tags[1]"
    pub message: String,  // human-readable message
}
```

- `ValidationError::new(field, message)` accepts anything `Into<String>`.
- `Display` prints `field: message`.
- It implements `std::error::Error`.
- It serializes to JSON as `{"field": "...", "message": "..."}`.

### `validators`

Each rule builder returns a closure `impl Fn(&T) -> Option<String> + Send + Sync + 'static`.
The closure returns `None` when the value is valid and `Some(message)` when it is not. The
derive uses these functions, and you can use them directly as well.

| Function | Input | Default message |
|---|---|---|
| `str_rules::required()` | `&String` | `must be provided` |
| `str_rules::min_len(n)` | `&String` | `length must be at least {n}` |
| `str_rules::max_len(n)` | `&String` | `length must be at most {n}` |
| `str_rules::pattern(regex)` | `&String` | `must match pattern {regex}` |
| `num_rules::min(x)` | `&T: PartialOrd + Display` | `must be >= {x}` |
| `num_rules::max(x)` | `&T: PartialOrd + Display` | `must be <= {x}` |
| `bool_rules::must_be_true()` | `&bool` | `must be true` |
| `optional(rule)` | `&Option<T>` | Applies `rule` to `Some(v)`. `None` is valid. |

### `__private`

`validum::__private::regex` re-exports the `regex` crate so generated code can use it
without the user adding `regex` to their own dependencies. It is not part of the public API.

### `extern crate self as validum`

Generated code uses absolute paths such as `::validum::validators::...`. This line makes
those paths resolve inside the `validum` crate too, which lets the crate use its own
derive (for example in unit tests).

---

## 3. The derive macro (`validum_derive`)

### Supported input

Only **structs with named fields**. The derive rejects tuple structs, unit structs, enums
and unions with a compile error. Generic structs are supported: the generated `impl` keeps
the struct's generics and `where` clause, but adds no extra bounds (see
[Limitations](#10-limitations-and-pitfalls)).

### Attribute syntax

```rust
#[validate(rule, rule = value, rule(value, message = "…"), each(rule, …), …)]
```

- A field can have several `#[validate]` attributes. Their rules are combined in order.
- A rule takes one of three forms:
  - **Flag:** `required`, `must_be_true`, `nested`
  - **Name/value:** `min_len = 3`, `pattern = r"..."`, `custom = my_fn`
  - **List:** `min_len(3, message = "too short")`, `required(message = "…")`.
    A list holds at most one value and an optional `message` (a string literal).
- Values are arbitrary Rust expressions (except for `pattern` and `custom`, see below).
  `max_len = MAX_NAME` and `min = Self::LIMIT` both work.

### Struct-level attribute

```rust
#[derive(Validate)]
#[validate(path = my_crate::reexports::validum)]
struct Foo { … }
```

`path` changes the root path that generated code uses for the runtime. The default is
`::validum`. You only need it when `validum` is renamed in `Cargo.toml` or reached through
a re-export, for example a facade crate that re-exports `validum`. No other struct-level
options exist.

---

## 4. Rule reference

Below, *T* is the field type after any `Option` wrapper has been removed (see §5).

### `required`

| Field type | Behaviour |
|---|---|
| `String` | Fails if `s.trim().is_empty()`, so whitespace-only strings fail too |
| `Option<String>` | Fails if `None`. If `Some(s)`, also fails when `s` is blank. Both checks use the custom message if one is given. |
| `Option<U>` (U not `String`) | Fails only if `None` |
| anything else | Compile error: the generated call expects `&String` |

Default message: `must be provided`.

### `min_len = n`, `max_len = n`

For `String` fields only. Compares `s.len()`, which counts **bytes in UTF-8**, not
characters: `"ä".len() == 2`. The value can be any expression of type `usize`.

### `pattern = "regex"`

- The value must be a **string literal**. Raw strings (`r"..."`) are recommended.
- The derive compiles the regex at **compile time**, so an invalid regex is a compile error.
- At runtime, each pattern lives in its own `static LazyLock<Regex>` and is compiled on
  first use.
- Matching uses `Regex::is_match`, which is **not anchored**. Add `^…$` if the whole
  string must match.
- Default message: `must match pattern {regex}`.

### `min = x`, `max = x`

Works for any `T: PartialOrd + Display + Send + Sync + 'static`, including integers,
floats, and `String` (lexicographic order). The value expression must have the same type
as the field. For an `f64` field, write `min = 0.0`, not `min = 0`.

Default messages: `must be >= {x}` and `must be <= {x}`.

### `must_be_true`

For `bool` fields. Default message: `must be true`.

### `custom = path::to::function`

The value must be a path to a function with the signature
`fn(&T) -> Option<String>`. Return `None` if the value is valid and `Some(message)` if not.
A `message` override, if given, replaces whatever message the function returns.

On an `Option<U>` field, the function receives `&U` and is only called for `Some`.

```rust
fn not_reserved(name: &String) -> Option<String> {
    (name == "admin").then(|| "is a reserved name".into())
}
```

### `min_items = n`, `max_items = n`

Works for any type with a `.len()` method: `Vec`, `HashMap`, `HashSet`, `String`, and so on.
Default messages: `must contain at least {n} items` and `must contain at most {n} items`.

### `each(rule, …)`

Applies the inner rules to every element of a `Vec<T>` (or of an `Option<Vec<T>>`, which
is unwrapped first). Any rule can go inside, including `custom`, `nested` and another
`each` for `Vec<Vec<T>>`. Element errors use the path `field[index]`.

`each` must contain at least one rule and cannot take a `message`. Give the inner rules
their own messages instead.

### `nested`

The field's type must implement `Validation`. Errors from the nested value are added to
the outer result, with the field name as a prefix (`address.zip`). `nested` sees through
`Option` and `Vec` at any depth, so `Option<Vec<Address>>` produces paths such as
`others[1].zip`. `nested` takes no value and no `message`.

---

## 5. Handling `Option`, `Vec` and nesting

The derive decides how to handle a type by **looking at its syntax** (`parsing.rs`):

- `generic_inner(ty, "Option")` / `generic_inner(ty, "Vec")` returns the first type
  argument if the **last path segment** is `Option` or `Vec`. So `Option<T>`,
  `std::option::Option<T>` and `::std::vec::Vec<T>` are all recognised.
- `is_string(ty)` is true if the last path segment is `String`.

Rules are then applied like this:

1. **`nested`** goes to `gen_nested`, which unwraps `Option` (`if let Some`) and loops over
   `Vec` (with indexed paths) recursively, then calls `Validation::validate`.
2. **`Option<U>` with `required`** produces a `match` that reports `None` and, for
   `U = String`, also checks that the string is not blank.
3. **`Option<U>` with any other rule** produces `if let Some(v) = &self.field { <rule on U> }`.
   This is recursive, so `Option<Option<U>>` is unwrapped twice.
4. **Everything else** calls the matching `validators` function on `&self.field`.

---

## 6. Field paths and error order

| Situation | `field` value |
|---|---|
| Plain field | `name` |
| Element of `each` / `nested` over a `Vec` | `tags[2]` |
| Nested struct | `address.zip` |
| Combined | `others[1].zip`, `matrix[0][3]` |

Errors are collected without stopping early, in this order:

1. Fields in **declaration order**.
2. Within a field, rules in **attribute order** (left to right, then the next `#[validate]`).
3. Within `each` / `nested` over a `Vec`, elements in **index order**.

So a field can have several errors at once. For example, `"  "` with
`required, min_len = 3` reports both `must be provided` and `length must be at least 3`.

---

## 7. Generated code

For this input:

```rust
#[derive(Validate)]
struct User {
    #[validate(required, max_len(10, message = "too long"))]
    name: String,
    #[validate(pattern = r"^\d+$")]
    zip: Option<String>,
    #[validate(nested)]
    address: Address,
}
```

the derive expands to roughly this (simplified):

```rust
impl ::validum::validation_trait::Validation for User {
    fn validate(&self) -> ::validum::validation_result::ValidationResult {
        let mut __errors = Vec::new();

        // required
        if let Some(__msg) = (::validum::validators::str_rules::required())(&self.name) {
            __errors.push(ValidationError::new("name", __msg));
        }
        // max_len with a custom message
        if let Some(__msg) = (::validum::validators::str_rules::max_len(10))(&self.name) {
            __errors.push(ValidationError::new("name", String::from("too long")));
        }
        // pattern on Option<String>
        if let Some(__v) = &self.zip {
            if let Some(__msg) = ({
                static __RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\d+$").unwrap());
                ::validum::validators::str_rules::pattern(__RE.clone())
            })(__v) {
                __errors.push(ValidationError::new("zip", __msg));
            }
        }
        // nested
        if let Err(__nested) = Validation::validate(&self.address) {
            __errors.extend(__nested.into_iter().map(|e|
                ValidationError::new(format!("address.{}", e.field), e.message)));
        }

        if __errors.is_empty() { Ok(()) } else { Err(__errors) }
    }
}
```

Notes:

- The `unwrap()` on `Regex::new` cannot panic: the same pattern was already compiled
  successfully at macro expansion time.
- The generated code spans point at the rule in the attribute (`quote_spanned!`), so type
  errors such as `min_len` on a `u32` are reported at the rule, not at the derive.
- To see the real expansion, use `cargo expand` (from the `cargo-expand` crate).

---

## 8. Compile-time diagnostics

The derive reports these errors at the offending token:

| Mistake | Message |
|---|---|
| Unknown rule | `unknown rule `x`; supported rules are: …` |
| Value missing (`min_len`) | `` `min_len` needs a value, e.g. `min_len = ...` `` |
| Value given to a flag (`required = 1`) | `` `required` not expecting a value `` |
| `message` on `nested` | `` `nested` not supporting `message` `` |
| Non-literal `pattern` | `` `pattern` expects a String-Literal `` |
| Invalid regex | `invalid Regex: …` |
| `custom` with a non-path value | `` `custom` expects a function `` |
| Empty `each()` | `` `each(...)` requires at least one rule `` |
| `each` on a non-`Vec` field | `` `each` expects a field of type Vec<T> or Option<Vec<T>> `` |
| Unknown key in a list (`min_len(3, msg = "…")`) | `unknown key, expected: `message`` |
| Two values in a list | `only one value is supported` |
| Unknown struct option | ``unknown Option on Struct, expected: `path = ...` `` |
| Enum / tuple struct | `#[derive(Validate)] supports only structs [with named fields]` |

Type mismatches, such as `must_be_true` on a `String` or `nested` on a type without a
`Validation` implementation, are reported by the regular Rust type checker at the rule's
span.

---

## 9. Manual validation with `FieldValidator`

`FieldValidator<T>` combines rule closures for one value without a derive. This is useful
for values that are not struct fields, such as query parameters or configuration entries.

```rust
use validum::field_validator::FieldValidator;
use validum::validators::{optional, str_rules, num_rules};

let nickname = FieldValidator::new("nickname")
    .rule(optional(str_rules::min_len(3)))
    .rule(|v: &Option<String>| v.as_deref().filter(|s| s.contains(' '))
        .map(|_| "must not contain spaces".to_string()));

let errors = nickname.validate(&Some("ab".to_string()));
// [ValidationError { field: "nickname", message: "length must be at least 3" }]

let port = FieldValidator::new("port").rule(num_rules::min(1024u16));
assert_eq!(port.validate(&80).len(), 1);
```

- `rule` accepts any `Fn(&T) -> Option<String> + Send + Sync + 'static`. Because of
  these bounds, a `FieldValidator` can be stored in a `static` or shared between threads.
- `validate` runs every rule and returns a `Vec<ValidationError>`. It does not return a
  `Result`.

---

## 10. Limitations and pitfalls

- **Types are matched by name.** A type alias (`type Opt<T> = Option<T>`) or a custom
  type called `Vec` or `String` is not handled as expected. Write `Option`/`Vec`/`String`
  directly on validated fields.
- **`min_len` / `max_len` count bytes.** For limits on visible characters, use a `custom`
  rule with `s.chars().count()`.
- **The string rules only accept `String`.** `&str`, `Cow<str>` and `Box<str>` fields do not
  work with `required`, `min_len`, `max_len` or `pattern`. Use `custom` for those.
- **`each` only supports `Vec`.** It does not support arrays, slices, `HashSet` or
  `VecDeque`. `nested` over a collection is likewise limited to `Option` and `Vec`.
- **No automatic bounds on generics.** For `struct Page<T> { #[validate(nested)] items: Vec<T> }`,
  add the bound yourself: `struct Page<T: Validation>`.
- **No cross-field or struct-level rules.** Implement `Validation` by hand (you can call
  a derived implementation from an inner type) or use `custom` on a single field.
- **No i18n or error codes.** Messages are plain `String`s. Use `message = "…"` to override
  them per rule.
- **Grammar in default messages:** `must contain at least 1 items`.
- **`pattern` clones the `Regex` on each call.** The clone is cheap (internally
  reference-counted), but not free.

---

## 11. Extending validum: adding a rule

Example: a new `non_zero` rule for numbers.

1. **Runtime function** in `src/validators.rs`:
   ```rust
   pub mod num_rules {
       pub fn non_zero<T>() -> impl Fn(&T) -> Option<String> + Send + Sync + 'static
       where T: PartialEq + Default + 'static {
           |v: &T| (*v == T::default()).then(|| "must not be zero".into())
       }
   }
   ```
2. **Variant** in `RuleKind` (`validum-derive/src/rule.rs`): `NonZero`.
3. **Parsing** in `parse_rule` (`validum-derive/src/parsing.rs`): add an arm
   `"non_zero" => { forbid(&value)?; RuleKind::NonZero }`, and add the name to the
   "supported rules" error message.
4. **Code generation** in `gen_rule`:
   `RuleKind::NonZero => call(quote_spanned!(span=> #v::num_rules::non_zero())),`.
   `Option` unwrapping and `message` overrides then work automatically.
5. **Tests:** a unit test in `validators.rs` and a case in `tests/derive.rs`.
6. **Docs:** the rule list in `validum-derive/src/lib.rs`, the table in the README and §4
   of this document.

---

## 12. Testing and lints

```sh
cargo test --workspace     # unit tests (src/*) + integration tests (tests/derive.rs)
cargo clippy --workspace
```

- Unit tests cover the rule functions, `FieldValidator` and `ValidationError`.
- `tests/derive.rs` exercises every rule through the derive, including custom messages,
  `Option` handling, collections and nested paths.
- Workspace-wide clippy lints (`Cargo.toml`): `unwrap_used`, `expect_used`,
  `clone_on_ref_ptr` and `redundant_clone` are set to `warn`. `clippy.toml` allows
  `unwrap`/`expect` in tests.
- Generated code includes `#[allow(clippy::len_zero)]` and `#[allow(unused_mut)]`, so that
  user crates get no warnings from the expansion.
