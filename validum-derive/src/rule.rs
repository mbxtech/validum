use crate::parsing::{generic_inner, is_string, parse_field_rules, parse_struct_path};
use proc_macro2::Span;
use quote::{quote, quote_spanned};
use syn::__private::TokenStream2;
use syn::{Data, DeriveInput, Expr, Fields, LitStr, Path, Type};

pub enum RuleKind {
    Required,
    MinLen(Expr),
    MaxLen(Expr),
    Pattern(LitStr),
    Min(Expr),
    Max(Expr),
    MustBeTrue,
    Custom(Path),
    MinItems(Expr),
    MaxItems(Expr),
    Each(Vec<Rule>),
    Nested,
}

pub struct Rule {
    pub(crate) kind: RuleKind,
    pub(crate) message: Option<LitStr>,
    pub(crate) span: Span,
}

pub fn expand(input: &DeriveInput) -> syn::Result<TokenStream2> {
    let base = parse_struct_path(input)?;

    // Validate derived type
    let fields = match &input.data {
        Data::Struct(s) => match &s.fields {
            Fields::Named(f) => &f.named,
            _ => {
                return Err(syn::Error::new(
                    input.ident.span(),
                    "#[derive(Validate)] supports only structs with named fields",
                ))
            }
        },
        _ => {
            return Err(syn::Error::new(
                input.ident.span(),
                "#[derive(Validate)] supports only structs",
            ))
        }
    };

    let mut checks = Vec::new();
    for field in fields {
        let ident = field
            .ident
            .as_ref()
            .ok_or_else(|| syn::Error::new_spanned(field, "expected a named field"))?;
        let fname = ident.to_string();
        for rule in parse_field_rules(field)? {
            checks.push(gen_rule(
                &base,
                &quote!(&self.#ident),
                &quote!(#fname),
                &field.ty,
                &rule,
            )?);
        }
    }

    let name = &input.ident;
    let (impl_g, ty_g, where_g) = input.generics.split_for_impl();

    Ok(quote! {
        impl #impl_g #base::validation_trait::Validation for #name #ty_g #where_g {
            #[allow(clippy::len_zero)]
            fn validate(&self) -> #base::validation_result::ValidationResult {
                #[allow(unused_mut)]
                let mut __errors: ::std::vec::Vec<#base::validation_error::ValidationError> =
                    ::std::vec::Vec::new();
                #(#checks)*
                if __errors.is_empty() { Ok(()) } else { Err(__errors) }
            }
        }
    })
}

pub fn gen_rule(
    base: &Path,
    access: &TokenStream2,
    name: &TokenStream2,
    ty: &Type,
    rule: &Rule,
) -> syn::Result<TokenStream2> {
    let span = rule.span;
    let ve = quote!(#base::validation_error::ValidationError);
    let v = quote!(#base::validators);

    let msg = |default: TokenStream2| match &rule.message {
        Some(m) => quote!(::std::string::String::from(#m)),
        None => default,
    };

    if let RuleKind::Nested = rule.kind {
        return Ok(gen_nested(base, access, name, ty));
    }

    if let Some(inner) = generic_inner(ty, "Option") {
        if let RuleKind::Required = rule.kind {
            let none_msg = msg(quote!(::std::string::String::from("must be provided")));
            let inner_check = if is_string(inner) {
                let m = msg(quote!(__msg));
                quote_spanned! {span=>
                    if let Some(__msg) = (#v::str_rules::required())(__v) {
                        __errors.push(#ve::new(#name, #m));
                    }
                }
            } else {
                quote!(let _ = __v;)
            };
            return Ok(quote_spanned! {span=>
                match #access {
                    None => __errors.push(#ve::new(#name, #none_msg)),
                    Some(__v) => { #inner_check }
                }
            });
        }
        let body = gen_rule(base, &quote!(__v), name, inner, rule)?;
        return Ok(quote!(if let Some(__v) = #access { #body }));
    }

    let call = |rule_expr: TokenStream2| {
        let m = msg(quote!(__msg));
        quote_spanned! {span=>
            if let Some(__msg) = (#rule_expr)(#access) {
                __errors.push(#ve::new(#name, #m));
            }
        }
    };

    Ok(match &rule.kind {
        RuleKind::Required => call(quote_spanned!(span=> #v::str_rules::required())),
        RuleKind::MinLen(e) => call(quote_spanned!(span=> #v::str_rules::min_len(#e))),
        RuleKind::MaxLen(e) => call(quote_spanned!(span=> #v::str_rules::max_len(#e))),
        RuleKind::Min(e) => call(quote_spanned!(span=> #v::num_rules::min(#e))),
        RuleKind::Max(e) => call(quote_spanned!(span=> #v::num_rules::max(#e))),
        RuleKind::MustBeTrue => call(quote_spanned!(span=> #v::bool_rules::must_be_true())),
        RuleKind::Custom(p) => call(quote_spanned!(span=> #p)),
        RuleKind::Pattern(lit) => call(quote_spanned! {span=>
            {
                static __RE: ::std::sync::LazyLock<#base::__private::regex::Regex> =
                    ::std::sync::LazyLock::new(|| #base::__private::regex::Regex::new(#lit).unwrap());
                #v::str_rules::pattern(::std::clone::Clone::clone(&*__RE))
            }
        }),
        RuleKind::MinItems(e) => {
            let m = msg(quote!(format!("must contain at least {} items", #e)));
            quote_spanned! {span=>
                if (#access).len() < (#e) { __errors.push(#ve::new(#name, #m)); }
            }
        }
        RuleKind::MaxItems(e) => {
            let m = msg(quote!(format!("must contain at most {} items", #e)));
            quote_spanned! {span=>
                if (#access).len() > (#e) { __errors.push(#ve::new(#name, #m)); }
            }
        }
        RuleKind::Each(rules) => {
            let Some(elem) = generic_inner(ty, "Vec") else {
                return Err(syn::Error::new(
                    span,
                    "`each` expects a field of type Vec<T> or Option<Vec<T>>",
                ));
            };
            let inner = rules
                .iter()
                .map(|r| gen_rule(base, &quote!(__e), &quote!(__n.as_str()), elem, r))
                .collect::<syn::Result<Vec<_>>>()?;
            quote! {
                for (__i, __e) in ::std::iter::IntoIterator::into_iter(#access).enumerate() {
                    let __n = format!("{}[{}]", #name, __i);
                    #(#inner)*
                }
            }
        }
        RuleKind::Nested => unreachable!(),
    })
}

fn gen_nested(base: &Path, access: &TokenStream2, name: &TokenStream2, ty: &Type) -> TokenStream2 {
    let ve = quote!(#base::validation_error::ValidationError);
    let tr = quote!(#base::validation_trait::Validation);

    if let Some(inner) = generic_inner(ty, "Option") {
        let body = gen_nested(base, &quote!(__v), name, inner);
        quote!(if let Some(__v) = #access { #body })
    } else if let Some(inner) = generic_inner(ty, "Vec") {
        let body = gen_nested(base, &quote!(__e), &quote!(__n.as_str()), inner);
        quote! {
            for (__i, __e) in ::std::iter::IntoIterator::into_iter(#access).enumerate() {
                let __n = format!("{}[{}]", #name, __i);
                #body
            }
        }
    } else {
        quote! {
            if let Err(__nested) = #tr::validate(#access) {
                let __prefix: &str = #name;
                __errors.extend(__nested.into_iter().map(|e| {
                    #ve::new(format!("{}.{}", __prefix, e.field), e.message)
                }));
            }
        }
    }
}
