use crate::rule::{Rule, RuleKind};
use syn::meta::ParseNestedMeta;
use syn::parse::ParseStream;
use syn::spanned::Spanned;
use syn::{
    DeriveInput, Expr, ExprLit, GenericArgument, Ident, Lit, LitStr, Path, PathArguments, Token,
    Type,
};

pub fn parse_struct_path(input: &DeriveInput) -> syn::Result<Path> {
    let mut path: Option<Path> = None;
    for attr in input.attrs.iter().filter(|a| a.path().is_ident("validate")) {
        attr.parse_nested_meta(|meta| {
            if meta.path.is_ident("path") {
                path = Some(meta.value()?.parse()?);
                Ok(())
            } else {
                Err(meta.error("unknown Option on Struct, expected: `path = ...`"))
            }
        })?;
    }
    Ok(path.unwrap_or_else(|| syn::parse_quote!(::validum)))
}

pub fn parse_field_rules(field: &syn::Field) -> syn::Result<Vec<Rule>> {
    let mut rules = Vec::new();
    for attr in field.attrs.iter().filter(|a| a.path().is_ident("validate")) {
        attr.parse_nested_meta(|meta| {
            rules.push(parse_rule(&meta)?);
            Ok(())
        })?;
    }
    Ok(rules)
}

pub fn parse_rule(meta: &ParseNestedMeta) -> syn::Result<Rule> {
    let name_ident = meta
        .path
        .get_ident()
        .ok_or_else(|| meta.error("expected rule name"))?
        .clone();
    let name = name_ident.to_string();
    let span = name_ident.span();

    // `each(rule, rule, ...)` – recursive
    if name == "each" {
        let mut inner = Vec::new();
        meta.parse_nested_meta(|m| {
            inner.push(parse_rule(&m)?);
            Ok(())
        })?;
        if inner.is_empty() {
            return Err(syn::Error::new(
                span,
                "`each(...)` requires at least one rule",
            ));
        }
        return Ok(Rule {
            kind: RuleKind::Each(inner),
            message: None,
            span,
        });
    }

    let (value, message) = if meta.input.peek(Token![=]) {
        (Some(meta.value()?.parse::<Expr>()?), None)
    } else if meta.input.peek(syn::token::Paren) {
        let content;
        syn::parenthesized!(content in meta.input);
        parse_rule_args(&content)?
    } else {
        (None, None)
    };

    let need = |v: Option<Expr>| {
        v.ok_or_else(|| {
            syn::Error::new(span, format!("`{name}` needs a value, e.g. `{name} = ...`"))
        })
    };
    let forbid = |v: &Option<Expr>| match v {
        Some(e) => Err(syn::Error::new(
            e.span(),
            format!("`{name}` not expecting a value"),
        )),
        None => Ok(()),
    };

    let kind = match name.as_str() {
        "required" => {
            forbid(&value)?;
            RuleKind::Required
        }
        "must_be_true" => {
            forbid(&value)?;
            RuleKind::MustBeTrue
        }
        "nested" => {
            forbid(&value)?;
            if message.is_some() {
                return Err(syn::Error::new(span, "`nested` not supporting `message`"));
            }
            RuleKind::Nested
        }
        "min_len" => RuleKind::MinLen(need(value)?),
        "max_len" => RuleKind::MaxLen(need(value)?),
        "min" => RuleKind::Min(need(value)?),
        "max" => RuleKind::Max(need(value)?),
        "min_items" => RuleKind::MinItems(need(value)?),
        "max_items" => RuleKind::MaxItems(need(value)?),
        "pattern" => {
            let lit = match need(value)? {
                Expr::Lit(ExprLit {
                    lit: Lit::Str(s), ..
                }) => s,
                other => {
                    return Err(syn::Error::new(
                        other.span(),
                        "`pattern` expects a String-Literal",
                    ))
                }
            };
            if let Err(err) = regex::Regex::new(&lit.value()) {
                return Err(syn::Error::new(lit.span(), format!("invalid Regex: {err}")));
            }
            RuleKind::Pattern(lit)
        }
        "custom" => match need(value)? {
            Expr::Path(p) => RuleKind::Custom(p.path),
            other => return Err(syn::Error::new(other.span(), "`custom` expects a function")),
        },
        _ => {
            return Err(syn::Error::new(
                span,
                format!(
                "unknown rule `{name}`; supported rules are: required, min_len, max_len, pattern, \
                     min, max, must_be_true, custom, min_items, max_items, each, nested"
            ),
            ))
        }
    };
    Ok(Rule {
        kind,
        message,
        span,
    })
}
pub fn parse_rule_args(input: ParseStream) -> syn::Result<(Option<Expr>, Option<LitStr>)> {
    let mut value = None;
    let mut message = None;
    while !input.is_empty() {
        if input.peek(Ident) && input.peek2(Token![=]) {
            let key: Ident = input.parse()?;
            input.parse::<Token![=]>()?;
            if key == "message" {
                message = Some(input.parse()?);
            } else {
                return Err(syn::Error::new(
                    key.span(),
                    "unknown key, expected: `message`",
                ));
            }
        } else {
            if value.is_some() {
                return Err(input.error("only one value is supported"));
            }
            value = Some(input.parse()?);
        }
        if !input.is_empty() {
            input.parse::<Token![,]>()?;
        }
    }
    Ok((value, message))
}

/// `Option<T>` / `Vec<T>` → `Some(T)` (also determines `std::option::Option<T>`)
pub fn generic_inner<'a>(ty: &'a Type, wrapper: &str) -> Option<&'a Type> {
    let Type::Path(tp) = ty else { return None };
    let seg = tp.path.segments.last()?;
    if seg.ident != wrapper {
        return None;
    }
    let PathArguments::AngleBracketed(args) = &seg.arguments else {
        return None;
    };
    match args.args.first()? {
        GenericArgument::Type(t) => Some(t),
        _ => None,
    }
}

pub fn is_string(ty: &Type) -> bool {
    matches!(ty, Type::Path(tp) if tp.path.segments.last().is_some_and(|s| s.ident == "String"))
}
