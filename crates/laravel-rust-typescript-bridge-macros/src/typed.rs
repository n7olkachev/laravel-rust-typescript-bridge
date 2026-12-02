//! `#[typed]`: records the signature of each handler that a function registers.

use proc_macro2::TokenStream;
use quote::{quote, quote_spanned};
use syn::ext::IdentExt;
use syn::spanned::Spanned;
use syn::visit_mut::{self, VisitMut};
use syn::{Expr, ExprMethodCall, Ident, ItemFn, LitStr, Macro, Path, Stmt, UseTree};

/// The methods whose last argument is a handler: a router's, and those of a `Resource`.
const REGISTERING: [&str; 16] = [
    "get", "post", "put", "patch", "delete", "options", "any", "on", "fallback", "index", "create", "store", "show",
    "edit", "update", "destroy",
];

pub(crate) fn expand(arguments: TokenStream, item: TokenStream) -> syn::Result<TokenStream> {
    let mut bridge: Path = syn::parse_quote!(::laravel_rust_typescript_bridge);
    let parser = syn::meta::parser(|meta| {
        if meta.path.is_ident("crate") {
            bridge = meta.value()?.parse::<LitStr>()?.parse()?;
            Ok(())
        } else {
            Err(meta.error("the only option is `crate = \"path\"`, which names the bridge's crate"))
        }
    });
    syn::parse::Parser::parse2(parser, arguments)?;

    let mut function: ItemFn = syn::parse2(item).map_err(|error| {
        syn::Error::new(
            error.span(),
            "`#[typed]` goes on the function that registers routes, such as `pub fn routes(route: &mut Router)`",
        )
    })?;
    if let Some(asyncness) = &function.sig.asyncness {
        return Err(syn::Error::new_spanned(
            asyncness,
            "`#[typed]` goes on the function that registers routes, not on a handler; to type one handler, pass \
             it through `typed(..)` where its route is registered",
        ));
    }

    Typed { bridge }.visit_block_mut(&mut function.block);

    Ok(quote!(#function))
}

struct Typed {
    bridge: Path,
}

impl Typed {
    /// The statements that record the handlers a `resource!` registers, when the macro is one.
    fn resource_notes(&self, mac: &Macro) -> Option<TokenStream> {
        if !mac
            .path
            .segments
            .last()
            .is_some_and(|segment| segment.ident == "resource")
        {
            return None;
        }
        let bridge = &self.bridge;

        // `resource!(photos)` finds the module's actions, and `resource!(photos::{index, show})`
        // lists them.
        let mut module: Vec<&Ident> = Vec::new();
        let tree: UseTree = mac.parse_body().ok()?;
        let mut tree = &tree;
        loop {
            match tree {
                UseTree::Path(segment) => {
                    module.push(&segment.ident);
                    tree = &segment.tree;
                }
                UseTree::Name(name) => {
                    module.push(&name.ident);
                    return Some(quote_spanned!(mac.span()=> #bridge::__note_resource!(#(#module)::*);));
                }
                UseTree::Group(group) => {
                    let handlers = group.items.iter().map(|item| match item {
                        UseTree::Name(name) => Some(&name.ident),
                        _ => None,
                    });
                    let handlers: Vec<&Ident> = handlers.collect::<Option<_>>()?;
                    let module = quote!(#(#module::)*);
                    return Some(quote_spanned!(mac.span()=> #(#bridge::__note!(#module #handlers);)*));
                }
                _ => return None,
            }
        }
    }
}

impl VisitMut for Typed {
    fn visit_expr_method_call_mut(&mut self, call: &mut ExprMethodCall) {
        visit_mut::visit_expr_method_call_mut(self, call);

        if !REGISTERING.contains(&call.method.unraw().to_string().as_str()) {
            return;
        }
        // A handler that's named, rather than a closure written where it's registered.
        if let Some(handler @ Expr::Path(_)) = call.args.last_mut() {
            let bridge = &self.bridge;
            *handler = syn::parse_quote_spanned!(handler.span()=> #bridge::__typed!(#handler));
        }
    }

    fn visit_expr_mut(&mut self, expression: &mut Expr) {
        visit_mut::visit_expr_mut(self, expression);

        if let Expr::Macro(mac) = expression
            && let Some(notes) = self.resource_notes(&mac.mac)
        {
            *expression = syn::parse_quote_spanned!(expression.span()=> { #notes #expression });
        }
    }

    fn visit_stmt_mut(&mut self, statement: &mut Stmt) {
        visit_mut::visit_stmt_mut(self, statement);

        // A macro that is a statement of its own isn't an expression to `syn`.
        if let Stmt::Macro(mac) = statement
            && let Some(notes) = self.resource_notes(&mac.mac)
        {
            let semicolon = mac.semi_token;
            let mac = &mac.mac;
            *statement = Stmt::Expr(syn::parse_quote_spanned!(mac.span()=> { #notes #mac }), semicolon);
        }
    }
}
