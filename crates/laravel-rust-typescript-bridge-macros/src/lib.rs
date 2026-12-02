//! Procedural macros for `laravel-rust-typescript-bridge`.
//!
//! Depend on `laravel-rust-typescript-bridge` instead of using this crate directly.

mod typed;

use proc_macro::TokenStream;
use proc_macro2::TokenStream as TokenStream2;
use quote::{format_ident, quote};
use syn::ext::IdentExt;
use syn::spanned::Spanned;
use syn::{
    Attribute, Data, DataEnum, DataStruct, DeriveInput, Expr, Fields, GenericArgument, GenericParam, Ident, LitBool,
    LitStr, Meta, Path, PathArguments, Token, Type, TypePath, parse_macro_input,
};

/// Export the routes that a function registers with the types of what their handlers take and
/// answer with.
///
/// Put it on the function that registers your routes. Each handler's signature is read as its
/// route is registered: the input that a `Valid<T>` validates, the query string that a `Query<T>`
/// reads, and the JSON that a `Json<T>` or a `Created<T>` answers with.
///
/// ```ignore
/// use laravel::prelude::*;
/// use laravel_rust_typescript_bridge::typed;
///
/// #[typed]
/// pub fn routes(route: &mut Router) {
///     route.get("/posts", posts::index);
///     route.post("/posts", posts::store);
///     resource!(comments);
/// }
/// ```
///
/// The attribute finds the handlers that are passed by name to `get`, `post`, `put`, `patch`,
/// `delete`, `options`, `any`, `on`, and `fallback`, to a `Resource`'s actions, and to
/// `resource!`. Where it doesn't find a handler, pass the handler through the function `typed`:
/// `route.get("/health", typed(health::show))`.
///
/// `#[typed(crate = "path")]` names the bridge's crate, when it's a dependency under another name.
#[proc_macro_attribute]
pub fn typed(arguments: TokenStream, item: TokenStream) -> TokenStream {
    match typed::expand(arguments.into(), item.into()) {
        Ok(tokens) => tokens.into(),
        Err(error) => error.into_compile_error().into(),
    }
}

/// Derive `TypeScript` for a struct or enum so `laravel-rust-typescript-bridge` can emit
/// TypeScript declarations for it and discover it automatically.
///
/// The derive follows serde's attributes (`rename`, `rename_all`, `skip`, `flatten`, `tag`,
/// `content`, `untagged`, `transparent`, `default`, `skip_serializing_if`) and understands
/// Laravel's `#[model]`, `#[laravel::input]`, `#[laravel::query]`, `#[join_row]`, and `#[morph]`.
///
/// # Container attributes
///
/// - `#[ts(rename = "Name")]`: the TypeScript name.
/// - `#[ts(namespace = "Admin")]`: emit inside `export namespace Admin { .. }`.
/// - `#[ts(readonly)]`: mark every property `readonly`.
/// - `#[ts(input)]`, `#[ts(query)]`, `#[ts(model)]`, `#[ts(output)]`: override what the type is.
/// - `#[ts(relations = "with_aggregates" | "basic" | "none")]`: how a model's relations are emitted.
/// - `#[ts(no_register)]`: don't discover the type automatically.
///
/// # Field attributes
///
/// - `#[ts(skip)]`, `#[ts(rename = "name")]`, `#[ts(readonly)]`, `#[ts(nullable)]`.
/// - `#[ts(optional)]` or `#[ts(optional = false)]`: force `name?:` on or off.
/// - `#[ts(type = "Record<string, string>")]`: a verbatim TypeScript type.
#[proc_macro_derive(TypeScript, attributes(ts))]
pub fn derive_typescript(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    match expand(input) {
        Ok(tokens) => tokens.into(),
        Err(err) => err.into_compile_error().into(),
    }
}

/// A serde name that may differ between serializing and deserializing.
#[derive(Default, Clone)]
struct Renamed {
    serialize: Option<String>,
    deserialize: Option<String>,
}

impl Renamed {
    fn pick(&self, input: bool) -> Option<String> {
        if input {
            self.deserialize.clone()
        } else {
            self.serialize.clone()
        }
    }

    /// Parse `rename = "x"` or `rename(serialize = "x", deserialize = "y")`.
    fn parse(&mut self, meta: &syn::meta::ParseNestedMeta<'_>) -> syn::Result<()> {
        if meta.input.peek(Token![=]) {
            let name = meta.value()?.parse::<LitStr>()?.value();
            self.serialize = Some(name.clone());
            self.deserialize = Some(name);
            return Ok(());
        }
        meta.parse_nested_meta(|nested| {
            let name = nested.value()?.parse::<LitStr>()?.value();
            if nested.path.is_ident("serialize") {
                self.serialize = Some(name);
            } else if nested.path.is_ident("deserialize") {
                self.deserialize = Some(name);
            }
            Ok(())
        })
    }
}

#[derive(Default)]
struct ContainerAttrs {
    crate_path: Option<Path>,
    rename: Option<String>,
    namespace: Option<String>,
    no_register: bool,
    readonly: bool,
    source_override: Option<&'static str>,
    relations_emit: Option<&'static str>,
    serde_rename: Renamed,
    serde_rename_all: Renamed,
    serde_rename_all_fields: Renamed,
    serde_tag: Option<String>,
    serde_content: Option<String>,
    serde_untagged: bool,
    serde_transparent: bool,
    serde_default: bool,
    /// `#[serde(crate = "::laravel::validation::..")]`, which `#[laravel::input]` and
    /// `#[laravel::query]` leave behind once they have expanded.
    laravel_request_serde: bool,
    has_validate_attr: bool,
    has_fills_attr: bool,
    has_model_attr: bool,
    has_input_attr: bool,
    has_query_attr: bool,
    docs: Option<String>,
    deprecated: Option<String>,
}

#[derive(Default)]
struct FieldAttrs {
    ts_skip: bool,
    ts_rename: Option<String>,
    ts_type: Option<String>,
    ts_optional: Option<bool>,
    ts_nullable: bool,
    ts_readonly: bool,
    serde_skip: bool,
    serde_skip_serializing: bool,
    serde_skip_deserializing: bool,
    serde_rename: Renamed,
    serde_skip_serializing_if: bool,
    serde_default: bool,
    /// `#[serde(default = "Type::__laravel_default_field")]`, which `#[laravel::query]` writes.
    laravel_query_default: bool,
    serde_flatten: bool,
    docs: Option<String>,
    deprecated: Option<String>,
    validation_rules: Vec<String>,
}

impl FieldAttrs {
    fn skipped(&self, input: bool) -> bool {
        self.ts_skip
            || self.serde_skip
            || (input && self.serde_skip_deserializing)
            || (!input && self.serde_skip_serializing)
    }
}

#[derive(Default)]
struct VariantAttrs {
    ts_skip: bool,
    ts_rename: Option<String>,
    serde_skip: bool,
    serde_skip_serializing: bool,
    serde_skip_deserializing: bool,
    serde_rename: Renamed,
    serde_rename_all: Renamed,
    serde_untagged: bool,
    docs: Option<String>,
    deprecated: Option<String>,
}

/// What every field and variant needs to know about its container.
struct Context<'a> {
    crate_path: &'a Path,
    placeholders: &'a [(Ident, Ident)],
    /// The type is a request payload, so serde's deserializing names and defaults apply.
    input: bool,
    readonly: bool,
}

fn expand(input: DeriveInput) -> syn::Result<TokenStream2> {
    let container = parse_container_attrs(&input.attrs)?;
    let crate_path = container
        .crate_path
        .clone()
        .unwrap_or_else(|| syn::parse_quote!(::laravel_rust_typescript_bridge));

    let rust_ident = &input.ident;
    let rust_name = rust_ident.unraw().to_string();

    // Generic type parameters become placeholder types that describe themselves as `T`.
    let type_params: Vec<&Ident> = input
        .generics
        .params
        .iter()
        .filter_map(|param| match param {
            GenericParam::Type(param) => Some(&param.ident),
            _ => None,
        })
        .collect();
    let has_const_params = input
        .generics
        .params
        .iter()
        .any(|param| matches!(param, GenericParam::Const(_)));

    let placeholders: Vec<(Ident, Ident)> = type_params
        .iter()
        .enumerate()
        .map(|(index, ident)| ((*ident).clone(), format_ident!("__TsParam_{index}")))
        .collect();
    let placeholder_defs: Vec<TokenStream2> = placeholders
        .iter()
        .map(|(original, placeholder)| {
            let name = original.unraw().to_string();
            quote! {
                #[allow(non_camel_case_types)]
                struct #placeholder;
                impl #crate_path::TypeScript for #placeholder {
                    fn ts_ref() -> #crate_path::ir::TypeRef {
                        #crate_path::ir::TypeRef::type_param(#name)
                    }
                }
            }
        })
        .collect();
    let generic_names: Vec<String> = type_params.iter().map(|ident| ident.unraw().to_string()).collect();

    // What the type is: a model, a request's input, a query string, or plain data.
    let model_struct = matches!(&input.data, Data::Struct(data) if has_model_connection_field(data));
    let query_struct = matches!(&input.data, Data::Struct(data) if has_query_default_field(data)?);
    let source = if let Some(source) = container.source_override {
        source
    } else if container.has_model_attr || model_struct {
        "Model"
    } else if container.has_query_attr || query_struct {
        "Query"
    } else if container.has_input_attr
        || container.has_validate_attr
        || container.has_fills_attr
        || container.laravel_request_serde
    {
        "Input"
    } else {
        "Plain"
    };
    let source_variant = format_ident!("{source}");
    let is_input = matches!(source, "Input" | "Query");

    let ts_name = container
        .rename
        .clone()
        .or_else(|| container.serde_rename.pick(is_input))
        .unwrap_or_else(|| rust_ident.unraw().to_string());

    let rename_all = RenameRule::parse(container.serde_rename_all.pick(is_input).as_deref());
    // A model's relation aggregates, such as `posts_count`, follow the serializing rule.
    let rename_all_tokens = RenameRule::parse(container.serde_rename_all.pick(false).as_deref()).tokens(&crate_path);

    let relations_emit = match container.relations_emit {
        Some("with_aggregates") => format_ident!("WithAggregates"),
        Some("basic") => format_ident!("Basic"),
        Some("none") => format_ident!("None"),
        _ => format_ident!("Default"),
    };

    let context = Context {
        crate_path: &crate_path,
        placeholders: &placeholders,
        input: is_input,
        readonly: container.readonly,
    };
    let (kind, static_visits) = match &input.data {
        Data::Struct(data) => build_struct(data, &container, &context, rename_all)?,
        Data::Enum(data) => build_enum(data, &container, &context, rename_all)?,
        Data::Union(data) => {
            return Err(syn::Error::new_spanned(
                data.union_token,
                "`#[derive(TypeScript)]` supports structs and enums, not unions",
            ));
        }
    };

    let namespace = option_string_tokens(container.namespace.as_deref());
    let docs = option_string_tokens(docs_with_deprecation(&container.docs, &container.deprecated).as_deref());
    let readonly = container.readonly;

    let ts_ref_generics: Vec<TokenStream2> = type_params
        .iter()
        .map(|param| quote!(<#param as #crate_path::TypeScript>::ts_ref()))
        .collect();

    let mut bounded = input.generics.clone();
    for param in &mut bounded.params {
        if let GenericParam::Type(param) = param {
            param.bounds.push(syn::parse_quote!(#crate_path::TypeScript));
        }
    }
    let (impl_generics, ty_generics, where_clause) = bounded.split_for_impl();

    let key = quote! {
        ::core::concat!(::core::module_path!(), "::", #rust_name)
    };

    // Each instantiation of a generic type visits its own arguments, once.
    let param_visits = if type_params.is_empty() {
        TokenStream2::new()
    } else {
        quote! {
            if __ts_collector.enter(::core::any::type_name::<Self>()) {
                #(<#type_params as #crate_path::TypeScript>::visit_dependencies(__ts_collector);)*
            }
        }
    };

    // The registry holds the type with its parameters replaced by the placeholders. Discovery
    // registers it from there, and a handler's signature finds it there by its name.
    let discover = !container.no_register;
    let registration = if has_const_params {
        TokenStream2::new()
    } else {
        let arguments = input.generics.params.iter().map(|param| match param {
            GenericParam::Type(param) => {
                let placeholder = placeholders
                    .iter()
                    .find(|(original, _)| *original == param.ident)
                    .map(|(_, placeholder)| placeholder)
                    .expect("every type parameter has a placeholder");
                quote!(#placeholder)
            }
            GenericParam::Lifetime(_) => quote!('static),
            GenericParam::Const(_) => unreachable!("const parameters skip registration"),
        });
        let arguments = if input.generics.params.is_empty() {
            TokenStream2::new()
        } else {
            quote!(::<#(#arguments),*>)
        };
        quote! {
            #crate_path::__inventory::submit! {
                #crate_path::TypeRegistration {
                    crate_name: ::core::env!("CARGO_CRATE_NAME"),
                    module_path: ::core::module_path!(),
                    name: #ts_name,
                    discover: #discover,
                    rust_type: || {
                        #(#placeholder_defs)*
                        ::core::any::type_name::<#rust_ident #arguments>()
                    },
                    ts_ref: || {
                        #(#placeholder_defs)*
                        <#rust_ident #arguments as #crate_path::TypeScript>::ts_ref()
                    },
                    register: |__ts_collector: &mut #crate_path::TypeCollector| {
                        #(#placeholder_defs)*
                        <#rust_ident #arguments as #crate_path::TypeScript>::visit_dependencies(__ts_collector);
                    },
                }
            }
        }
    };

    Ok(quote! {
        impl #impl_generics #crate_path::TypeScript for #rust_ident #ty_generics #where_clause {
            fn ts_ref() -> #crate_path::ir::TypeRef {
                #crate_path::ir::TypeRef::named_in(#ts_name, #namespace, ::std::vec![#(#ts_ref_generics),*])
            }

            fn ts_def() -> ::core::option::Option<#crate_path::ir::TypeDef> {
                #(#placeholder_defs)*
                ::core::option::Option::Some(#crate_path::ir::TypeDef {
                    name: ::std::string::String::from(#ts_name),
                    rust_name: ::std::string::String::from(#rust_name),
                    crate_name: ::std::string::String::from(::core::env!("CARGO_CRATE_NAME")),
                    module_path: ::std::string::String::from(::core::module_path!()),
                    namespace: #namespace,
                    docs: #docs,
                    generics: ::std::vec![#(::std::string::String::from(#generic_names)),*],
                    kind: #kind,
                    source: #crate_path::ir::TypeSource::#source_variant,
                    readonly: #readonly,
                    rename_all: #rename_all_tokens,
                    relations_emit: #crate_path::ir::RelationsEmit::#relations_emit,
                })
            }

            fn visit_dependencies(__ts_collector: &mut #crate_path::TypeCollector) {
                if __ts_collector.enter(#key) {
                    if let ::core::option::Option::Some(__ts_def) = <Self as #crate_path::TypeScript>::ts_def() {
                        __ts_collector.insert(__ts_def);
                    }
                    #(#placeholder_defs)*
                    #(#static_visits)*
                }
                #param_visits
            }
        }

        #registration
    })
}

/// `#[model]` adds a hidden `__connection` field to the struct.
fn has_model_connection_field(data: &DataStruct) -> bool {
    match &data.fields {
        Fields::Named(named) => named
            .named
            .iter()
            .any(|field| field.ident.as_ref().is_some_and(|ident| ident == "__connection")),
        _ => false,
    }
}

/// `#[laravel::query]` turns `#[default = value]` into a serde default function on the struct.
fn has_query_default_field(data: &DataStruct) -> syn::Result<bool> {
    let Fields::Named(named) = &data.fields else {
        return Ok(false);
    };
    for field in &named.named {
        if parse_field_attrs(&field.attrs)?.laravel_query_default {
            return Ok(true);
        }
    }
    Ok(false)
}

fn build_struct(
    data: &DataStruct,
    container: &ContainerAttrs,
    context: &Context<'_>,
    rename_all: RenameRule,
) -> syn::Result<(TokenStream2, Vec<TokenStream2>)> {
    let crate_path = context.crate_path;
    let mut visits = Vec::new();

    match &data.fields {
        Fields::Named(named) => {
            if container.serde_transparent {
                let mut kept = Vec::new();
                for field in &named.named {
                    if !parse_field_attrs(&field.attrs)?.skipped(context.input) {
                        kept.push(field);
                    }
                }
                if let [field] = kept[..] {
                    let attrs = parse_field_attrs(&field.attrs)?;
                    let ty = substitute_type(&field.ty, context.placeholders);
                    let inner = field_type(&ty, &attrs, crate_path, &mut visits);
                    return Ok((quote!(#crate_path::ir::TypeDefKind::Newtype { inner: #inner }), visits));
                }
            }

            let mut fields = Vec::new();
            let mut flattened = Vec::new();
            for field in &named.named {
                let attrs = parse_field_attrs(&field.attrs)?;
                if attrs.skipped(context.input) || is_secret_type(&field.ty) {
                    continue;
                }

                let ident = field.ident.as_ref().expect("named fields have names");
                let raw_name = ident.unraw().to_string();
                let name = attrs
                    .ts_rename
                    .clone()
                    .or_else(|| attrs.serde_rename.pick(context.input))
                    .unwrap_or_else(|| rename_all.apply_field(&raw_name));
                let ty = substitute_type(&field.ty, context.placeholders);
                let docs = option_string_tokens(attrs.docs.as_deref());
                let deprecated = option_string_tokens(attrs.deprecated.as_deref());
                let readonly = attrs.ts_readonly || context.readonly;

                // A model's relation: present only when the query loaded it.
                if let Some(relation) = LaravelRelation::of(&ty) {
                    let (ty, kind) = relation.tokens(crate_path, &mut visits);
                    let optional = attrs.ts_optional.unwrap_or(true);
                    fields.push(quote! {
                        #crate_path::ir::FieldDef {
                            name: ::std::string::String::from(#name),
                            ty: #ty,
                            optional: #optional,
                            readonly: #readonly,
                            docs: #docs,
                            meta: #crate_path::ir::FieldMeta {
                                relation: ::core::option::Option::Some(#crate_path::ir::RelationKind::#kind),
                                raw_name: ::core::option::Option::Some(::std::string::String::from(#raw_name)),
                                is_sometimes: false,
                                deprecated: #deprecated,
                                validation_rules: ::std::vec![],
                            },
                        }
                    });
                    continue;
                }

                if attrs.serde_flatten {
                    flattened.push(field_type(&ty, &attrs, crate_path, &mut visits));
                    continue;
                }

                let (ty, is_sometimes) = match unwrap_single_generic(&ty, "Sometimes") {
                    Some(inner) => (inner, true),
                    None => (ty, false),
                };
                let is_option = unwrap_single_generic(&ty, "Option").is_some();
                let mut ty_tokens = field_type(&ty, &attrs, crate_path, &mut visits);
                if attrs.ts_nullable {
                    ty_tokens = quote!(#crate_path::ir::TypeRef::nullable(#ty_tokens));
                }

                // A request may leave out a field that has a default, and serde reads a missing
                // `Option` as `None`. A response leaves out only what `skip_serializing_if` skips.
                let optional = attrs.ts_optional.unwrap_or(
                    is_sometimes
                        || if context.input {
                            is_option || attrs.serde_default || container.serde_default
                        } else {
                            attrs.serde_skip_serializing_if
                        },
                );
                let rules = &attrs.validation_rules;

                fields.push(quote! {
                    #crate_path::ir::FieldDef {
                        name: ::std::string::String::from(#name),
                        ty: #ty_tokens,
                        optional: #optional,
                        readonly: #readonly,
                        docs: #docs,
                        meta: #crate_path::ir::FieldMeta {
                            relation: ::core::option::Option::None,
                            raw_name: ::core::option::Option::Some(::std::string::String::from(#raw_name)),
                            is_sometimes: #is_sometimes,
                            deprecated: #deprecated,
                            validation_rules: ::std::vec![#(::std::string::String::from(#rules)),*],
                        },
                    }
                });
            }

            Ok((
                quote! {
                    #crate_path::ir::TypeDefKind::Struct {
                        fields: ::std::vec![#(#fields),*],
                        flatten: ::std::vec![#(#flattened),*],
                    }
                },
                visits,
            ))
        }
        Fields::Unnamed(unnamed) => {
            let mut elements = Vec::new();
            for field in &unnamed.unnamed {
                let attrs = parse_field_attrs(&field.attrs)?;
                if attrs.skipped(context.input) {
                    continue;
                }
                let ty = substitute_type(&field.ty, context.placeholders);
                elements.push(field_type(&ty, &attrs, crate_path, &mut visits));
            }
            // serde writes a one-field tuple struct as the field itself.
            if let [inner] = &elements[..] {
                Ok((quote!(#crate_path::ir::TypeDefKind::Newtype { inner: #inner }), visits))
            } else {
                Ok((
                    quote!(#crate_path::ir::TypeDefKind::TupleStruct { elements: ::std::vec![#(#elements),*] }),
                    visits,
                ))
            }
        }
        Fields::Unit => Ok((
            quote!(#crate_path::ir::TypeDefKind::Alias { target: #crate_path::ir::TypeRef::null() }),
            visits,
        )),
    }
}

fn build_enum(
    data: &DataEnum,
    container: &ContainerAttrs,
    context: &Context<'_>,
    rename_all: RenameRule,
) -> syn::Result<(TokenStream2, Vec<TokenStream2>)> {
    let crate_path = context.crate_path;
    let mut visits = Vec::new();
    let mut variants = Vec::new();
    let rename_all_fields = RenameRule::parse(container.serde_rename_all_fields.pick(context.input).as_deref());

    for variant in &data.variants {
        let variant_attrs = parse_variant_attrs(&variant.attrs)?;
        if variant_attrs.ts_skip
            || variant_attrs.serde_skip
            || (context.input && variant_attrs.serde_skip_deserializing)
            || (!context.input && variant_attrs.serde_skip_serializing)
        {
            continue;
        }
        let raw_name = variant.ident.unraw().to_string();
        let name = variant_attrs
            .ts_rename
            .clone()
            .or_else(|| variant_attrs.serde_rename.pick(context.input))
            .unwrap_or_else(|| rename_all.apply_variant(&raw_name));
        let field_rename = match variant_attrs.serde_rename_all.pick(context.input) {
            Some(rule) => RenameRule::parse(Some(&rule)),
            None => rename_all_fields,
        };

        let kind = match &variant.fields {
            Fields::Unit => quote!(#crate_path::ir::EnumVariantKind::Unit),
            Fields::Unnamed(unnamed) => {
                let mut elements = Vec::new();
                for field in &unnamed.unnamed {
                    let attrs = parse_field_attrs(&field.attrs)?;
                    if attrs.skipped(context.input) {
                        continue;
                    }
                    let ty = substitute_type(&field.ty, context.placeholders);
                    elements.push(field_type(&ty, &attrs, crate_path, &mut visits));
                }
                if let [only] = &elements[..] {
                    quote!(#crate_path::ir::EnumVariantKind::Newtype { ty: #only })
                } else {
                    quote!(#crate_path::ir::EnumVariantKind::Tuple { elements: ::std::vec![#(#elements),*] })
                }
            }
            Fields::Named(named) => {
                let mut fields = Vec::new();
                for field in &named.named {
                    let attrs = parse_field_attrs(&field.attrs)?;
                    if attrs.skipped(context.input) {
                        continue;
                    }
                    let ident = field.ident.as_ref().expect("named fields have names");
                    let raw_field = ident.unraw().to_string();
                    let field_name = attrs
                        .ts_rename
                        .clone()
                        .or_else(|| attrs.serde_rename.pick(context.input))
                        .unwrap_or_else(|| field_rename.apply_field(&raw_field));
                    let ty = substitute_type(&field.ty, context.placeholders);
                    let (ty, is_sometimes) = match unwrap_single_generic(&ty, "Sometimes") {
                        Some(inner) => (inner, true),
                        None => (ty, false),
                    };
                    let is_option = unwrap_single_generic(&ty, "Option").is_some();
                    let mut ty_tokens = field_type(&ty, &attrs, crate_path, &mut visits);
                    if attrs.ts_nullable {
                        ty_tokens = quote!(#crate_path::ir::TypeRef::nullable(#ty_tokens));
                    }
                    let optional = attrs.ts_optional.unwrap_or(
                        is_sometimes
                            || if context.input {
                                is_option || attrs.serde_default
                            } else {
                                attrs.serde_skip_serializing_if
                            },
                    );
                    let readonly = attrs.ts_readonly || context.readonly;
                    let docs = option_string_tokens(attrs.docs.as_deref());
                    let deprecated = option_string_tokens(attrs.deprecated.as_deref());

                    fields.push(quote! {
                        #crate_path::ir::FieldDef {
                            name: ::std::string::String::from(#field_name),
                            ty: #ty_tokens,
                            optional: #optional,
                            readonly: #readonly,
                            docs: #docs,
                            meta: #crate_path::ir::FieldMeta {
                                relation: ::core::option::Option::None,
                                raw_name: ::core::option::Option::Some(::std::string::String::from(#raw_field)),
                                is_sometimes: #is_sometimes,
                                deprecated: #deprecated,
                                validation_rules: ::std::vec![],
                            },
                        }
                    });
                }
                quote!(#crate_path::ir::EnumVariantKind::Struct { fields: ::std::vec![#(#fields),*] })
            }
        };

        let docs =
            option_string_tokens(docs_with_deprecation(&variant_attrs.docs, &variant_attrs.deprecated).as_deref());
        let untagged = variant_attrs.serde_untagged;
        variants.push(quote! {
            #crate_path::ir::EnumVariant {
                name: ::std::string::String::from(#name),
                kind: #kind,
                docs: #docs,
                untagged: #untagged,
            }
        });
    }

    let repr = if container.serde_untagged {
        quote!(#crate_path::ir::EnumRepr::Untagged)
    } else if let (Some(tag), Some(content)) = (&container.serde_tag, &container.serde_content) {
        quote!(#crate_path::ir::EnumRepr::Adjacent {
            tag: ::std::string::String::from(#tag),
            content: ::std::string::String::from(#content),
        })
    } else if let Some(tag) = &container.serde_tag {
        quote!(#crate_path::ir::EnumRepr::Internal {
            tag: ::std::string::String::from(#tag),
        })
    } else {
        quote!(#crate_path::ir::EnumRepr::External)
    };

    Ok((
        quote! {
            #crate_path::ir::TypeDefKind::Enum {
                variants: ::std::vec![#(#variants),*],
                repr: #repr,
            }
        },
        visits,
    ))
}

/// A field's TypeScript type: the one `#[ts(type = "..")]` gives, or its Rust type's.
fn field_type(ty: &Type, attrs: &FieldAttrs, crate_path: &Path, visits: &mut Vec<TokenStream2>) -> TokenStream2 {
    match &attrs.ts_type {
        Some(raw) => quote!(#crate_path::ir::TypeRef::raw(#raw)),
        None => type_expr(ty, crate_path, visits),
    }
}

/// Convert a Rust type into the expression that builds its `TypeRef`, collecting the statements
/// that visit the types it depends on.
///
/// Laravel's database-only types (`CursorPaginator<T>`, `db::Json<T>`, `Joined<T, J>`, and
/// `MorphType<E>`) are matched by name, so the bridge itself needs no database driver feature.
fn type_expr(ty: &Type, crate_path: &Path, visits: &mut Vec<TokenStream2>) -> TokenStream2 {
    if let Some(inner) = unwrap_single_generic(ty, "Option") {
        let inner = type_expr(&inner, crate_path, visits);
        return quote!(#crate_path::ir::TypeRef::nullable(#inner));
    }
    if let Some(inner) = unwrap_single_generic(ty, "Vec") {
        let inner = type_expr(&inner, crate_path, visits);
        return quote!(#crate_path::ir::TypeRef::array(#inner));
    }
    if let Some(inner) = unwrap_single_generic(ty, "CursorPaginator") {
        let inner = type_expr(&inner, crate_path, visits);
        visits.push(quote!(__ts_collector.register_cursor_paginator();));
        return quote!(#crate_path::ir::TypeRef::named("CursorPaginator", ::std::vec![#inner]));
    }
    if let Some(inner) = unwrap_single_generic(ty, "Json") {
        // `db::Json<T>` and `http::Json<T>` both serialize as `T`.
        return type_expr(&inner, crate_path, visits);
    }
    if unwrap_single_generic(ty, "MorphType").is_some() {
        // The name of the model that a polymorphic relation points to.
        return quote!(#crate_path::ir::TypeRef::string());
    }
    if let Some((model, join)) = unwrap_two_generics(ty, "Joined") {
        let model = type_expr(&model, crate_path, visits);
        let join = type_expr(&join, crate_path, visits);
        return joined_tokens(crate_path, &model, &join);
    }

    visits.push(quote!(<#ty as #crate_path::TypeScript>::visit_dependencies(__ts_collector);));
    quote!(<#ty as #crate_path::TypeScript>::ts_ref())
}

/// A related model with its join row under `join`, as a `BelongsToMany<Role, Membership>` holds.
fn joined_tokens(crate_path: &Path, model: &TokenStream2, join: &TokenStream2) -> TokenStream2 {
    quote! {
        #crate_path::ir::TypeRef::intersection(::std::vec![
            #model,
            #crate_path::ir::TypeRef::object(::std::vec![
                #crate_path::ir::FieldDef::new("join", #join)
            ])
        ])
    }
}

enum LaravelRelation {
    Single(Type),
    List(Type),
    ManyToMany(Type, Option<Box<Type>>),
}

impl LaravelRelation {
    /// The relation a model field of type `ty` holds, such as `HasMany<Post>`.
    fn of(ty: &Type) -> Option<Self> {
        let Type::Path(TypePath { qself: None, path }) = ty else {
            return None;
        };
        let segment = path.segments.last()?;
        let PathArguments::AngleBracketed(arguments) = &segment.arguments else {
            return None;
        };
        let mut types = arguments.args.iter().filter_map(|argument| match argument {
            GenericArgument::Type(ty) => Some(ty),
            _ => None,
        });
        let first = types.next()?.clone();

        match segment.ident.to_string().as_str() {
            "BelongsTo" | "HasOne" | "MorphOne" | "HasOneThrough" | "MorphTo" => Some(Self::Single(first)),
            "HasMany" | "HasManyThrough" | "MorphMany" => Some(Self::List(first)),
            "BelongsToMany" | "MorphToMany" | "MorphedByMany" => {
                let join = types
                    .next()
                    .filter(|ty| !matches!(ty, Type::Tuple(tuple) if tuple.elems.is_empty()))
                    .cloned()
                    .map(Box::new);
                Some(Self::ManyToMany(first, join))
            }
            _ => None,
        }
    }

    fn tokens(&self, crate_path: &Path, visits: &mut Vec<TokenStream2>) -> (TokenStream2, Ident) {
        match self {
            Self::Single(related) => (type_expr(related, crate_path, visits), format_ident!("Single")),
            Self::List(related) => {
                let related = type_expr(related, crate_path, visits);
                (quote!(#crate_path::ir::TypeRef::array(#related)), format_ident!("List"))
            }
            Self::ManyToMany(related, join) => {
                let related = type_expr(related, crate_path, visits);
                let element = match join {
                    Some(join) => {
                        let join = type_expr(join, crate_path, visits);
                        joined_tokens(crate_path, &related, &join)
                    }
                    None => related,
                };
                (
                    quote!(#crate_path::ir::TypeRef::array(#element)),
                    format_ident!("ManyToMany"),
                )
            }
        }
    }
}

/// Types that never leave the server. `#[model]` requires `#[serde(skip)]` on them already.
fn is_secret_type(ty: &Type) -> bool {
    if let Some(inner) = unwrap_single_generic(ty, "Option") {
        return is_secret_type(&inner);
    }
    let Type::Path(TypePath { qself: None, path }) = ty else {
        return false;
    };
    path.segments.last().is_some_and(|segment| {
        matches!(
            segment.ident.to_string().as_str(),
            "PasswordHash" | "RememberToken" | "Encrypted" | "__Connection"
        )
    })
}

fn generic_types(ty: &Type, wrapper: &str) -> Option<Vec<Type>> {
    let Type::Path(TypePath { qself: None, path }) = ty else {
        return None;
    };
    let segment = path.segments.last()?;
    if segment.ident != wrapper {
        return None;
    }
    let PathArguments::AngleBracketed(arguments) = &segment.arguments else {
        return None;
    };
    Some(
        arguments
            .args
            .iter()
            .filter_map(|argument| match argument {
                GenericArgument::Type(inner) => Some(inner.clone()),
                _ => None,
            })
            .collect(),
    )
}

fn unwrap_single_generic(ty: &Type, wrapper: &str) -> Option<Type> {
    let mut types = generic_types(ty, wrapper)?.into_iter();
    let first = types.next()?;
    types.next().is_none().then_some(first)
}

fn unwrap_two_generics(ty: &Type, wrapper: &str) -> Option<(Type, Type)> {
    let mut types = generic_types(ty, wrapper)?.into_iter();
    Some((types.next()?, types.next()?))
}

/// Replace generic type parameters, such as `T`, with their placeholder types, and lifetimes with
/// `'static`, so that field types can be named outside the impl's generics.
fn substitute_type(ty: &Type, placeholders: &[(Ident, Ident)]) -> Type {
    match ty {
        Type::Path(path) => {
            if path.qself.is_none()
                && path.path.leading_colon.is_none()
                && path.path.segments.len() == 1
                && matches!(path.path.segments[0].arguments, PathArguments::None)
            {
                let ident = &path.path.segments[0].ident;
                if let Some((_, placeholder)) = placeholders.iter().find(|(original, _)| original == ident) {
                    return syn::parse_quote!(#placeholder);
                }
            }
            let mut path = path.clone();
            if let Some(qself) = &mut path.qself {
                *qself.ty = substitute_type(&qself.ty, placeholders);
            }
            for segment in &mut path.path.segments {
                if let PathArguments::AngleBracketed(arguments) = &mut segment.arguments {
                    for argument in &mut arguments.args {
                        match argument {
                            GenericArgument::Type(inner) => *inner = substitute_type(inner, placeholders),
                            GenericArgument::Lifetime(lifetime) => {
                                *lifetime = syn::Lifetime::new("'static", lifetime.span());
                            }
                            _ => {}
                        }
                    }
                }
            }
            Type::Path(path)
        }
        Type::Reference(reference) => {
            let mut reference = reference.clone();
            reference.lifetime = Some(syn::Lifetime::new("'static", reference.span()));
            *reference.elem = substitute_type(&reference.elem, placeholders);
            Type::Reference(reference)
        }
        Type::Slice(slice) => {
            let mut slice = slice.clone();
            *slice.elem = substitute_type(&slice.elem, placeholders);
            Type::Slice(slice)
        }
        Type::Array(array) => {
            let mut array = array.clone();
            *array.elem = substitute_type(&array.elem, placeholders);
            Type::Array(array)
        }
        Type::Tuple(tuple) => {
            let mut tuple = tuple.clone();
            for element in &mut tuple.elems {
                *element = substitute_type(element, placeholders);
            }
            Type::Tuple(tuple)
        }
        Type::Paren(paren) => {
            let mut paren = paren.clone();
            *paren.elem = substitute_type(&paren.elem, placeholders);
            Type::Paren(paren)
        }
        Type::Group(group) => {
            let mut group = group.clone();
            *group.elem = substitute_type(&group.elem, placeholders);
            Type::Group(group)
        }
        other => other.clone(),
    }
}

// ---------------------------------------------------------------------------
// Attributes
// ---------------------------------------------------------------------------

fn doc_line(attr: &Attribute) -> Option<String> {
    let Meta::NameValue(meta) = &attr.meta else {
        return None;
    };
    let Expr::Lit(literal) = &meta.value else {
        return None;
    };
    match &literal.lit {
        syn::Lit::Str(text) => Some(text.value()),
        _ => None,
    }
}

/// The note of `#[deprecated]`, `#[deprecated = "note"]`, or `#[deprecated(note = "note")]`.
fn deprecation(attr: &Attribute) -> String {
    match &attr.meta {
        Meta::Path(_) => String::new(),
        Meta::NameValue(_) => doc_line(attr).unwrap_or_default(),
        Meta::List(_) => {
            let mut note = String::new();
            let _ = attr.parse_nested_meta(|meta| {
                if meta.path.is_ident("note") {
                    note = meta.value()?.parse::<LitStr>()?.value();
                } else {
                    skip_meta(&meta)?;
                }
                Ok(())
            });
            note
        }
    }
}

/// Skip the value of a serde option the derive doesn't read, such as `with = "module"` or
/// `bound(serialize = "..")`.
fn skip_meta(meta: &syn::meta::ParseNestedMeta<'_>) -> syn::Result<()> {
    if meta.input.peek(Token![=]) {
        meta.value()?.parse::<Expr>()?;
    } else if meta.input.peek(syn::token::Paren) {
        let content;
        syn::parenthesized!(content in meta.input);
        content.parse::<TokenStream2>()?;
    }
    Ok(())
}

fn parse_container_attrs(attrs: &[Attribute]) -> syn::Result<ContainerAttrs> {
    let mut out = ContainerAttrs::default();
    let mut docs = Vec::new();

    for attr in attrs {
        let path = attr.path();
        if path.is_ident("doc") {
            docs.extend(doc_line(attr));
        } else if path.is_ident("deprecated") {
            out.deprecated = Some(deprecation(attr));
        } else if path.is_ident("validate") {
            out.has_validate_attr = true;
        } else if path.is_ident("fills") {
            out.has_fills_attr = true;
        } else if path.is_ident("serde") {
            // serde reports its own mistakes, so an attribute the derive can't read is left alone.
            let _ = attr.parse_nested_meta(|meta| {
                if meta.path.is_ident("rename") {
                    out.serde_rename.parse(&meta)?;
                } else if meta.path.is_ident("rename_all") {
                    out.serde_rename_all.parse(&meta)?;
                } else if meta.path.is_ident("rename_all_fields") {
                    out.serde_rename_all_fields.parse(&meta)?;
                } else if meta.path.is_ident("tag") {
                    out.serde_tag = Some(meta.value()?.parse::<LitStr>()?.value());
                } else if meta.path.is_ident("content") {
                    out.serde_content = Some(meta.value()?.parse::<LitStr>()?.value());
                } else if meta.path.is_ident("untagged") {
                    out.serde_untagged = true;
                } else if meta.path.is_ident("transparent") {
                    out.serde_transparent = true;
                } else if meta.path.is_ident("default") {
                    out.serde_default = true;
                    skip_meta(&meta)?;
                } else if meta.path.is_ident("crate") {
                    let path = meta.value()?.parse::<LitStr>()?.value();
                    out.laravel_request_serde = path.replace(' ', "").contains("laravel::validation::");
                } else {
                    skip_meta(&meta)?;
                }
                Ok(())
            });
        } else if path.is_ident("ts") {
            attr.parse_nested_meta(|meta| {
                if meta.path.is_ident("rename") {
                    out.rename = Some(meta.value()?.parse::<LitStr>()?.value());
                } else if meta.path.is_ident("namespace") {
                    let namespace = meta.value()?.parse::<LitStr>()?;
                    if !is_identifier(&namespace.value()) {
                        return Err(syn::Error::new(
                            namespace.span(),
                            "a TypeScript namespace is one identifier, such as `Admin`",
                        ));
                    }
                    out.namespace = Some(namespace.value());
                } else if meta.path.is_ident("crate") {
                    out.crate_path = Some(meta.value()?.parse::<LitStr>()?.parse()?);
                } else if meta.path.is_ident("no_register") {
                    out.no_register = true;
                } else if meta.path.is_ident("export") {
                    out.no_register = !meta.value()?.parse::<LitBool>()?.value;
                } else if meta.path.is_ident("readonly") {
                    out.readonly = true;
                } else if meta.path.is_ident("input") {
                    out.source_override = Some("Input");
                } else if meta.path.is_ident("query") {
                    out.source_override = Some("Query");
                } else if meta.path.is_ident("model") {
                    out.source_override = Some("Model");
                } else if meta.path.is_ident("output") {
                    out.source_override = Some("Plain");
                } else if meta.path.is_ident("relations") {
                    let mode = meta.value()?.parse::<LitStr>()?;
                    out.relations_emit = Some(match mode.value().as_str() {
                        "with_aggregates" => "with_aggregates",
                        "basic" => "basic",
                        "none" => "none",
                        _ => {
                            return Err(syn::Error::new(
                                mode.span(),
                                "expected `relations = \"with_aggregates\"`, `\"basic\"`, or `\"none\"`",
                            ));
                        }
                    });
                } else {
                    return Err(meta.error(
                        "unknown `#[ts(..)]` option on a type: expected `rename`, `namespace`, `readonly`, `input`, \
                         `query`, `model`, `output`, `relations`, `no_register`, `export`, or `crate`",
                    ));
                }
                Ok(())
            })?;
        } else {
            // Laravel's attributes are still on the item when the derive is written above them.
            match path.segments.last().map(|segment| segment.ident.to_string()).as_deref() {
                Some("model") => out.has_model_attr = true,
                Some("input") => out.has_input_attr = true,
                Some("query") => out.has_query_attr = true,
                Some("morph") => out.serde_untagged = true,
                _ => {}
            }
        }
    }

    out.docs = normalize_docs(&docs);
    Ok(out)
}

fn parse_field_attrs(attrs: &[Attribute]) -> syn::Result<FieldAttrs> {
    let mut out = FieldAttrs::default();
    let mut docs = Vec::new();

    for attr in attrs {
        let path = attr.path();
        if path.is_ident("doc") {
            docs.extend(doc_line(attr));
        } else if path.is_ident("deprecated") {
            out.deprecated = Some(deprecation(attr));
        } else if path.is_ident("default") {
            // `#[laravel::query]`'s own `#[default]`, when the derive is written above it.
            out.serde_default = true;
        } else if path.is_ident("validate") {
            if let Meta::List(list) = &attr.meta {
                out.validation_rules.extend(
                    split_top_level(&list.tokens.to_string())
                        .into_iter()
                        .map(|rule| tidy_rule(&rule))
                        .filter(|rule| !rule.is_empty()),
                );
            }
        } else if path.is_ident("serde") {
            let _ = attr.parse_nested_meta(|meta| {
                if meta.path.is_ident("skip") {
                    out.serde_skip = true;
                } else if meta.path.is_ident("skip_serializing") {
                    out.serde_skip_serializing = true;
                } else if meta.path.is_ident("skip_deserializing") {
                    out.serde_skip_deserializing = true;
                } else if meta.path.is_ident("rename") {
                    out.serde_rename.parse(&meta)?;
                } else if meta.path.is_ident("skip_serializing_if") {
                    out.serde_skip_serializing_if = true;
                    skip_meta(&meta)?;
                } else if meta.path.is_ident("default") {
                    out.serde_default = true;
                    if meta.input.peek(Token![=]) {
                        let function = meta.value()?.parse::<LitStr>()?.value();
                        out.laravel_query_default = function.contains("__laravel_default_");
                    }
                } else if meta.path.is_ident("flatten") {
                    out.serde_flatten = true;
                } else {
                    skip_meta(&meta)?;
                }
                Ok(())
            });
        } else if path.is_ident("ts") {
            attr.parse_nested_meta(|meta| {
                if meta.path.is_ident("skip") {
                    out.ts_skip = true;
                } else if meta.path.is_ident("rename") {
                    out.ts_rename = Some(meta.value()?.parse::<LitStr>()?.value());
                } else if meta.path.is_ident("type") {
                    out.ts_type = Some(meta.value()?.parse::<LitStr>()?.value());
                } else if meta.path.is_ident("optional") {
                    out.ts_optional = Some(if meta.input.peek(Token![=]) {
                        meta.value()?.parse::<LitBool>()?.value
                    } else {
                        true
                    });
                } else if meta.path.is_ident("nullable") {
                    out.ts_nullable = true;
                } else if meta.path.is_ident("readonly") {
                    out.ts_readonly = true;
                } else {
                    return Err(meta.error(
                        "unknown `#[ts(..)]` option on a field: expected `skip`, `rename`, `type`, `optional`, \
                         `nullable`, or `readonly`",
                    ));
                }
                Ok(())
            })?;
        }
    }

    out.docs = normalize_docs(&docs);
    Ok(out)
}

fn parse_variant_attrs(attrs: &[Attribute]) -> syn::Result<VariantAttrs> {
    let mut out = VariantAttrs::default();
    let mut docs = Vec::new();

    for attr in attrs {
        let path = attr.path();
        if path.is_ident("doc") {
            docs.extend(doc_line(attr));
        } else if path.is_ident("deprecated") {
            out.deprecated = Some(deprecation(attr));
        } else if path.is_ident("serde") {
            let _ = attr.parse_nested_meta(|meta| {
                if meta.path.is_ident("skip") {
                    out.serde_skip = true;
                } else if meta.path.is_ident("skip_serializing") {
                    out.serde_skip_serializing = true;
                } else if meta.path.is_ident("skip_deserializing") {
                    out.serde_skip_deserializing = true;
                } else if meta.path.is_ident("rename") {
                    out.serde_rename.parse(&meta)?;
                } else if meta.path.is_ident("rename_all") {
                    out.serde_rename_all.parse(&meta)?;
                } else if meta.path.is_ident("untagged") {
                    out.serde_untagged = true;
                } else {
                    skip_meta(&meta)?;
                }
                Ok(())
            });
        } else if path.is_ident("ts") {
            attr.parse_nested_meta(|meta| {
                if meta.path.is_ident("skip") {
                    out.ts_skip = true;
                } else if meta.path.is_ident("rename") {
                    out.ts_rename = Some(meta.value()?.parse::<LitStr>()?.value());
                } else {
                    return Err(meta.error("unknown `#[ts(..)]` option on a variant: expected `skip` or `rename`"));
                }
                Ok(())
            })?;
        }
    }

    out.docs = normalize_docs(&docs);
    Ok(out)
}

fn is_identifier(text: &str) -> bool {
    let mut characters = text.chars();
    characters
        .next()
        .is_some_and(|first| first.is_ascii_alphabetic() || first == '_' || first == '$')
        && characters.all(|character| character.is_ascii_alphanumeric() || character == '_' || character == '$')
}

/// Split `required, max_length(255), in_list(["a", "b"])` at the commas outside brackets and strings.
fn split_top_level(input: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut current = String::new();
    let mut depth = 0usize;
    let mut in_string = false;
    let mut escaped = false;
    for character in input.chars() {
        if in_string {
            current.push(character);
            if escaped {
                escaped = false;
            } else if character == '\\' {
                escaped = true;
            } else if character == '"' {
                in_string = false;
            }
            continue;
        }
        match character {
            '"' => {
                in_string = true;
                current.push(character);
            }
            '(' | '[' | '{' => {
                depth += 1;
                current.push(character);
            }
            ')' | ']' | '}' => {
                depth = depth.saturating_sub(1);
                current.push(character);
            }
            ',' if depth == 0 => parts.push(std::mem::take(&mut current)),
            _ => current.push(character),
        }
    }
    if !current.trim().is_empty() {
        parts.push(current);
    }
    parts
}

/// Remove the spaces that printing a token stream puts around punctuation, so a rule reads as it
/// was written: `max_length(255)`, not `max_length (255)`.
fn tidy_rule(rule: &str) -> String {
    let mut tidy = String::with_capacity(rule.len());
    let mut in_string = false;
    let mut escaped = false;
    let characters: Vec<char> = rule.trim().chars().collect();
    for (index, &character) in characters.iter().enumerate() {
        if in_string {
            tidy.push(character);
            if escaped {
                escaped = false;
            } else if character == '\\' {
                escaped = true;
            } else if character == '"' {
                in_string = false;
            }
            continue;
        }
        if character == '"' {
            in_string = true;
            tidy.push(character);
            continue;
        }
        if character == ' ' {
            let previous = tidy.chars().last();
            let next = characters.get(index + 1).copied();
            let glued =
                |neighbour: Option<char>| neighbour.is_some_and(|c| matches!(c, '(' | ')' | '[' | ']' | '.' | ','));
            if (glued(previous) && previous != Some(',')) || glued(next) {
                continue;
            }
        }
        tidy.push(character);
    }
    tidy
}

fn normalize_docs(lines: &[String]) -> Option<String> {
    let cleaned: Vec<&str> = lines
        .iter()
        .map(|line| line.strip_prefix(' ').unwrap_or(line).trim_end())
        .collect();
    let joined = cleaned.join("\n").trim().to_owned();
    (!joined.is_empty()).then_some(joined)
}

/// A type's or a variant's documentation, followed by a `@deprecated` tag when it's deprecated.
fn docs_with_deprecation(docs: &Option<String>, deprecated: &Option<String>) -> Option<String> {
    let Some(note) = deprecated else {
        return docs.clone();
    };
    let tag = if note.is_empty() {
        "@deprecated".to_owned()
    } else {
        format!("@deprecated {note}")
    };
    Some(match docs {
        Some(docs) => format!("{docs}\n{tag}"),
        None => tag,
    })
}

fn option_string_tokens(value: Option<&str>) -> TokenStream2 {
    match value {
        Some(text) => quote!(::core::option::Option::Some(::std::string::String::from(#text))),
        None => quote!(::core::option::Option::None),
    }
}

/// A serde `rename_all` rule.
#[derive(Clone, Copy)]
enum RenameRule {
    None,
    Lower,
    Upper,
    Pascal,
    Camel,
    Snake,
    ScreamingSnake,
    Kebab,
    ScreamingKebab,
}

impl RenameRule {
    fn parse(rule: Option<&str>) -> Self {
        match rule {
            Some("lowercase") => Self::Lower,
            Some("UPPERCASE") => Self::Upper,
            Some("PascalCase") => Self::Pascal,
            Some("camelCase") => Self::Camel,
            Some("snake_case") => Self::Snake,
            Some("SCREAMING_SNAKE_CASE") => Self::ScreamingSnake,
            Some("kebab-case") => Self::Kebab,
            Some("SCREAMING-KEBAB-CASE") => Self::ScreamingKebab,
            _ => Self::None,
        }
    }

    fn tokens(self, crate_path: &Path) -> TokenStream2 {
        let variant = match self {
            Self::None => format_ident!("None"),
            Self::Lower => format_ident!("Lower"),
            Self::Upper => format_ident!("Upper"),
            Self::Pascal => format_ident!("Pascal"),
            Self::Camel => format_ident!("Camel"),
            Self::Snake => format_ident!("Snake"),
            Self::ScreamingSnake => format_ident!("ScreamingSnake"),
            Self::Kebab => format_ident!("Kebab"),
            Self::ScreamingKebab => format_ident!("ScreamingKebab"),
        };
        quote!(#crate_path::ir::SerdeRenameRule::#variant)
    }

    /// Rename a snake_case field as serde does.
    fn apply_field(self, name: &str) -> String {
        match self {
            Self::None | Self::Lower | Self::Snake => name.to_owned(),
            Self::Upper | Self::ScreamingSnake => name.to_ascii_uppercase(),
            Self::Pascal => pascal_case(name),
            Self::Camel => {
                let pascal = pascal_case(name);
                let mut characters = pascal.chars();
                match characters.next() {
                    Some(first) => first.to_ascii_lowercase().to_string() + characters.as_str(),
                    None => pascal,
                }
            }
            Self::Kebab => name.replace('_', "-"),
            Self::ScreamingKebab => name.to_ascii_uppercase().replace('_', "-"),
        }
    }

    /// Rename a PascalCase variant as serde does.
    fn apply_variant(self, name: &str) -> String {
        match self {
            Self::None | Self::Pascal => name.to_owned(),
            Self::Lower => name.to_ascii_lowercase(),
            Self::Upper => name.to_ascii_uppercase(),
            Self::Camel => {
                let mut characters = name.chars();
                match characters.next() {
                    Some(first) => first.to_ascii_lowercase().to_string() + characters.as_str(),
                    None => String::new(),
                }
            }
            Self::Snake => snake_case(name),
            Self::ScreamingSnake => snake_case(name).to_ascii_uppercase(),
            Self::Kebab => snake_case(name).replace('_', "-"),
            Self::ScreamingKebab => snake_case(name).to_ascii_uppercase().replace('_', "-"),
        }
    }
}

fn pascal_case(snake: &str) -> String {
    let mut pascal = String::with_capacity(snake.len());
    let mut capitalize = true;
    for character in snake.chars() {
        if character == '_' {
            capitalize = true;
        } else if capitalize {
            pascal.push(character.to_ascii_uppercase());
            capitalize = false;
        } else {
            pascal.push(character);
        }
    }
    pascal
}

fn snake_case(pascal: &str) -> String {
    let mut snake = String::with_capacity(pascal.len() + 4);
    for (index, character) in pascal.char_indices() {
        if index > 0 && character.is_uppercase() {
            snake.push('_');
        }
        snake.push(character.to_ascii_lowercase());
    }
    snake
}
