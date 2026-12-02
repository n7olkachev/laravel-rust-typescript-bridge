//! Reading an application's routes, choosing the ones to export, and naming them: each route by
//! its handler, grouped into modules by the handler's path.

use std::collections::BTreeMap;

use crate::ir::{HttpMethod, RouteDef, RouteParamDef, RouteTargetKind};

/// The path that the handlers of the framework's own routes start with. Every crate of the
/// framework is the library `laravel`.
pub(crate) const FRAMEWORK_HANDLERS: &str = "laravel::";

/// Which routes are exported, and how their helpers are named.
///
/// [`Bridge`](crate::Bridge) has a method for each field, so an application rarely builds one.
#[derive(Debug, Clone)]
pub struct RouteFilter {
    /// Export only the routes under these URI prefixes, such as `/admin`. Empty for every route.
    pub include_prefixes: Vec<String>,
    /// Leave out the routes under these URI prefixes. `/vendor` by default, where packages serve
    /// their assets.
    pub exclude_prefixes: Vec<String>,
    /// Leave out the routes with exactly these URIs. `/up` by default, the health check.
    pub exclude_uris: Vec<String>,
    /// Leave out the routes whose handlers' paths start with these prefixes. The framework's own
    /// routes by default, such as `/_workflow/resume`.
    pub exclude_handler_prefixes: Vec<String>,
    /// The starts of handlers' paths that route modules leave off, so `app::http::handlers::posts::show`
    /// is `posts.show`. Of the prefixes that match a handler, the longest is left off.
    pub strip_handler_prefixes: Vec<String>,
    /// A URI prefix that the exported routes leave off, such as the path a package is mounted at.
    pub strip_uri_prefix: Option<String>,
    /// Export the pages registered with `route.inertia(..)`. On by default.
    pub include_inertia_routes: bool,
    /// Export the views registered with `route.view(..)`. Off by default.
    pub include_view_routes: bool,
    /// Export the routes that closures handle. Off by default.
    pub include_closures: bool,
}

impl Default for RouteFilter {
    fn default() -> Self {
        Self {
            include_prefixes: Vec::new(),
            exclude_prefixes: vec!["/vendor".to_owned()],
            exclude_uris: vec!["/up".to_owned()],
            exclude_handler_prefixes: vec![FRAMEWORK_HANDLERS.to_owned()],
            strip_handler_prefixes: vec![
                "app::http::handlers::".to_owned(),
                "app::handlers::".to_owned(),
                "app::".to_owned(),
            ],
            strip_uri_prefix: None,
            include_inertia_routes: true,
            include_view_routes: false,
            include_closures: false,
        }
    }
}

/// Describe a route from what `route:list` shows of it: its methods, its URI and domain patterns,
/// its handler, and its middleware.
///
/// ```
/// use laravel_rust_typescript_bridge::parse_route;
///
/// let methods = ["GET".to_owned(), "HEAD".to_owned()];
/// let route = parse_route(&methods, "/posts/{post:slug}", None, "app::http::handlers::posts::show", &[]);
///
/// assert_eq!(route.params[0].name, "post");
/// assert_eq!(route.params[0].key_field.as_deref(), Some("slug"));
/// ```
pub fn parse_route(
    methods: &[String],
    uri: &str,
    domain: Option<&str>,
    handler: &str,
    middleware: &[String],
) -> RouteDef {
    let mut params = Vec::new();
    if let Some(domain) = domain {
        params.extend(parse_placeholders(domain, true));
    }
    params.extend(parse_placeholders(uri, false));

    RouteDef {
        methods: methods.iter().filter_map(|method| HttpMethod::parse(method)).collect(),
        uri: uri.to_owned(),
        domain: domain.map(str::to_owned),
        handler: handler.to_owned(),
        target: target_of(handler, uri),
        middleware: middleware.to_vec(),
        params,
        signature: None,
    }
}

#[cfg(feature = "laravel")]
impl From<&laravel::routing::RouteInfo> for RouteDef {
    fn from(route: &laravel::routing::RouteInfo) -> Self {
        parse_route(
            &route.methods,
            &route.uri,
            route.domain.as_deref(),
            &route.handler,
            &route.middleware,
        )
    }
}

/// Every route of a route table.
#[cfg(feature = "laravel")]
pub(crate) fn routes_from_table(table: &laravel::routing::RouteTable) -> Vec<RouteDef> {
    table.iter().map(RouteDef::from).collect()
}

/// What handles a route, read from how the route table describes its handler.
fn target_of(handler: &str, uri: &str) -> RouteTargetKind {
    if uri.contains("{fallback}") {
        RouteTargetKind::Fallback
    } else if handler.contains("{{closure}}") {
        RouteTargetKind::Closure
    } else if let Some(component) = handler.strip_prefix("inertia ") {
        RouteTargetKind::Inertia {
            component: component.to_owned(),
        }
    } else if let Some(name) = handler.strip_prefix("view ") {
        RouteTargetKind::View { name: name.to_owned() }
    } else if handler.starts_with("redirect ") {
        RouteTargetKind::Redirect
    } else {
        RouteTargetKind::Handler {
            path: handler.to_owned(),
        }
    }
}

/// The parameters of a URI pattern, or of a domain pattern when `is_domain` is set.
///
/// A parameter is `{user}`, `{post:slug}` with the field that finds its model, `{page?}` when
/// it's optional, or `{*path}` when it spans segments. Text may come before it, as in
/// `user-{id}`, and `{{` and `}}` are literal braces.
pub fn parse_placeholders(pattern: &str, is_domain: bool) -> Vec<RouteParamDef> {
    let delimiter = if is_domain { '.' } else { '/' };
    let mut params = Vec::new();

    for segment in pattern.split(delimiter) {
        let mut characters = segment.char_indices().peekable();
        while let Some((index, character)) = characters.next() {
            match character {
                '{' | '}' if characters.next_if(|(_, next)| *next == character).is_some() => {}
                '{' => {
                    // A parameter ends its segment.
                    if let Some(placeholder) = segment[index + 1..].strip_suffix('}')
                        && placeholder != "fallback"
                    {
                        params.push(placeholder_of(placeholder, is_domain));
                    }
                    break;
                }
                _ => {}
            }
        }
    }

    params
}

fn placeholder_of(placeholder: &str, is_domain: bool) -> RouteParamDef {
    let (rest, optional) = match placeholder.strip_suffix('?') {
        Some(rest) => (rest, true),
        None => (placeholder, false),
    };
    let (rest, wildcard) = match rest.strip_prefix('*') {
        Some(rest) => (rest, true),
        None => (rest, false),
    };
    let (name, key_field) = match rest.split_once(':') {
        Some((name, field)) => (name, Some(field.to_owned())),
        None => (rest, None),
    };

    RouteParamDef {
        name: name.to_owned(),
        key_field,
        optional,
        wildcard,
        is_domain,
    }
}

/// A route with the name of its helper.
#[derive(Debug, Clone)]
pub(crate) struct ResolvedRoute {
    /// The route, with the URI that's exported.
    pub(crate) route: RouteDef,
}

/// The exported routes, as modules of helpers: `posts.show` is the route `show` of the module
/// `posts`.
#[derive(Debug, Default)]
pub(crate) struct RouteTree {
    /// The module's own routes, by their helpers' names.
    pub(crate) routes: BTreeMap<String, ResolvedRoute>,
    /// The modules inside the module, by name.
    pub(crate) children: BTreeMap<String, RouteTree>,
}

impl RouteTree {
    pub(crate) fn is_empty(&self) -> bool {
        self.routes.is_empty() && self.children.is_empty()
    }

    /// Visit every route of the module and of the modules inside it, in order.
    pub(crate) fn for_each_mut(&mut self, visit: &mut impl FnMut(&mut RouteDef)) {
        for resolved in self.routes.values_mut() {
            visit(&mut resolved.route);
        }
        for child in self.children.values_mut() {
            child.for_each_mut(visit);
        }
    }

    fn insert(&mut self, modules: &[String], name: String, route: RouteDef) {
        let mut module = self;
        for segment in modules {
            module = module.children.entry(segment.clone()).or_default();
        }

        // A handler registered on one URI for several methods, as a resource's `update` is for
        // `PUT` and `PATCH`, is one helper with each method.
        if let Some(existing) = module.routes.get_mut(&name)
            && existing.route.handler == route.handler
            && existing.route.uri == route.uri
            && existing.route.domain == route.domain
        {
            for method in route.methods {
                if !existing.route.methods.contains(&method) {
                    existing.route.methods.push(method);
                }
            }
            return;
        }

        // Another route that would have the same name is named after its method too.
        let mut unique = name.clone();
        if module.routes.contains_key(&unique) {
            let method = route.methods.first().map_or("route", |method| method.as_lower());
            unique = format!("{name}_{method}");
            let mut count = 2;
            while module.routes.contains_key(&unique) {
                unique = format!("{name}_{method}_{count}");
                count += 1;
            }
        }
        module.routes.insert(unique, ResolvedRoute { route });
    }
}

/// Choose the routes to export, and place each in the module that its handler names.
pub(crate) fn build_route_tree(routes: &[RouteDef], filter: &RouteFilter) -> RouteTree {
    let mut tree = RouteTree::default();

    for route in routes.iter().filter(|route| is_exported(route, filter)) {
        let Some((name, modules)) = helper_path(route, filter)
            .split_last()
            .map(|(name, modules)| (name.clone(), modules.to_vec()))
        else {
            continue;
        };
        let mut route = route.clone();
        if let Some(prefix) = &filter.strip_uri_prefix {
            route.uri = without_uri_prefix(&route.uri, prefix);
        }
        tree.insert(&modules, name, route);
    }

    tree
}

fn is_exported(route: &RouteDef, filter: &RouteFilter) -> bool {
    let under = |prefixes: &[String]| prefixes.iter().any(|prefix| is_under(&route.uri, prefix));

    // Nothing links to a fallback or a redirect.
    let linkable = match &route.target {
        RouteTargetKind::Fallback | RouteTargetKind::Redirect => false,
        RouteTargetKind::Closure => filter.include_closures,
        RouteTargetKind::Inertia { .. } => filter.include_inertia_routes,
        RouteTargetKind::View { .. } => filter.include_view_routes,
        RouteTargetKind::Handler { path } => !filter
            .exclude_handler_prefixes
            .iter()
            .any(|prefix| path.starts_with(prefix.as_str())),
    };

    linkable
        && !filter.exclude_uris.contains(&route.uri)
        && !under(&filter.exclude_prefixes)
        && (filter.include_prefixes.is_empty() || under(&filter.include_prefixes))
}

/// Whether a URI is the prefix or under it. A prefix is whole segments, so `/admin` isn't a
/// prefix of `/administrators`.
fn is_under(uri: &str, prefix: &str) -> bool {
    let prefix = prefix.trim_end_matches('/');
    uri.strip_prefix(prefix)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
}

fn without_uri_prefix(uri: &str, prefix: &str) -> String {
    let prefix = prefix.trim_end_matches('/');
    match uri.strip_prefix(prefix) {
        Some("") => "/".to_owned(),
        Some(rest) if rest.starts_with('/') => rest.to_owned(),
        _ => uri.to_owned(),
    }
}

/// The modules and the name of a route's helper, in order: `["posts", "show"]`.
fn helper_path(route: &RouteDef, filter: &RouteFilter) -> Vec<String> {
    match &route.target {
        // A handler's own path, without the prefix that every handler shares.
        RouteTargetKind::Handler { path } => {
            let path = handler_path(path);
            let path = filter
                .strip_handler_prefixes
                .iter()
                .filter_map(|prefix| path.strip_prefix(prefix.as_str()))
                .min_by_key(|rest| rest.len())
                .unwrap_or(&path);
            path.split("::")
                .filter(|segment| !segment.is_empty())
                .map(|segment| exportable(identifier(segment)))
                .collect()
        }
        // A page's component: `Marketing/About` is `marketing.about`.
        RouteTargetKind::Inertia { component } => component
            .split(['/', '.'])
            .filter(|segment| !segment.is_empty())
            .map(|segment| exportable(camel_case(segment)))
            .collect(),
        // A view's name: `legal.terms` is `legal.terms`.
        RouteTargetKind::View { name } => name
            .split(['.', '/', ':'])
            .filter(|segment| !segment.is_empty())
            .map(|segment| exportable(camel_case(segment)))
            .collect(),
        // A closure has no name, so its URI's static segments name it.
        RouteTargetKind::Closure => {
            let segments: Vec<String> = route
                .uri
                .split('/')
                .filter(|segment| !segment.is_empty() && !segment.contains('{'))
                .map(|segment| exportable(camel_case(segment)))
                .collect();
            if segments.is_empty() {
                vec!["home".to_owned()]
            } else {
                segments
            }
        }
        RouteTargetKind::Fallback | RouteTargetKind::Redirect => Vec::new(),
    }
}

/// A handler's path without its generic arguments. A trait's method, which Rust writes as
/// `<app::Posts as app::Resource>::show`, is the method of its type: `app::Posts::show`.
fn handler_path(path: &str) -> String {
    if let Some(rest) = path.strip_prefix('<')
        && let Some((implementor, method)) = rest.rsplit_once(">::")
    {
        let implementor = implementor.split(" as ").next().unwrap_or(implementor);
        let implementor = implementor.split('<').next().unwrap_or(implementor);
        return format!("{implementor}::{method}");
    }

    path.split('<').next().unwrap_or(path).trim_end_matches(':').to_owned()
}

/// A segment of a Rust path as a JavaScript identifier.
fn identifier(segment: &str) -> String {
    let mut identifier = String::with_capacity(segment.len());
    for character in segment.chars() {
        if identifier.is_empty() && character.is_ascii_digit() {
            identifier.push('_');
        }
        identifier.push(if character.is_ascii_alphanumeric() || character == '_' {
            character
        } else {
            '_'
        });
    }
    identifier
}

/// A name such as `UserProfile`, `user-profile`, or `user_profile` as `userProfile`.
fn camel_case(name: &str) -> String {
    let mut camel = String::with_capacity(name.len());
    let mut capitalize = false;
    for character in name.chars() {
        if !character.is_ascii_alphanumeric() {
            capitalize = !camel.is_empty();
        } else if camel.is_empty() {
            if character.is_ascii_digit() {
                camel.push('_');
            }
            camel.push(character.to_ascii_lowercase());
        } else if capitalize {
            camel.push(character.to_ascii_uppercase());
            capitalize = false;
        } else {
            camel.push(character);
        }
    }
    camel
}

/// A name that a module can export. `default` would be the module's default export, which holds
/// all of its routes.
fn exportable(name: String) -> String {
    match name.as_str() {
        "" => "_".to_owned(),
        "default" => "_default".to_owned(),
        _ => name,
    }
}

/// Whether a name can't be a binding in JavaScript, though it can be the name of an export or a
/// property.
pub(crate) fn is_js_reserved(name: &str) -> bool {
    const RESERVED: &[&str] = &[
        "arguments",
        "await",
        "break",
        "case",
        "catch",
        "class",
        "const",
        "continue",
        "debugger",
        "default",
        "delete",
        "do",
        "else",
        "enum",
        "eval",
        "export",
        "exports",
        "extends",
        "false",
        "finally",
        "for",
        "function",
        "if",
        "implements",
        "import",
        "in",
        "instanceof",
        "interface",
        "let",
        "module",
        "new",
        "null",
        "package",
        "private",
        "protected",
        "public",
        "require",
        "return",
        "static",
        "super",
        "switch",
        "this",
        "throw",
        "true",
        "try",
        "typeof",
        "undefined",
        "var",
        "void",
        "while",
        "with",
        "yield",
        "Infinity",
        "NaN",
    ];

    RESERVED.contains(&name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_handlers_path_loses_its_generics_and_its_trait() {
        for (path, expected) in [
            ("app::http::handlers::posts::show", "app::http::handlers::posts::show"),
            (
                "app::http::handlers::posts::show<app::models::Post>",
                "app::http::handlers::posts::show",
            ),
            (
                "app::http::handlers::list::<app::models::Post>",
                "app::http::handlers::list",
            ),
            (
                "<app::http::Posts as app::http::Resource>::show",
                "app::http::Posts::show",
            ),
            (
                "<app::http::Crud<app::Post> as app::http::Resource>::show",
                "app::http::Crud::show",
            ),
        ] {
            assert_eq!(handler_path(path), expected, "{path}");
        }
    }

    #[test]
    fn names_become_identifiers() {
        assert_eq!(camel_case("UserProfile"), "userProfile");
        assert_eq!(camel_case("user-profile"), "userProfile");
        assert_eq!(camel_case("user_profile page"), "userProfilePage");
        assert_eq!(camel_case("404"), "_404");
        assert_eq!(identifier("show"), "show");
        assert_eq!(identifier("2fa"), "_2fa");
        assert_eq!(identifier("r#type"), "r_type");
        assert_eq!(exportable("default".to_owned()), "_default");
    }

    #[test]
    fn a_prefix_is_whole_segments() {
        assert!(is_under("/admin", "/admin"));
        assert!(is_under("/admin/users", "/admin/"));
        assert!(is_under("/anything", "/"));
        assert!(!is_under("/administrators", "/admin"));
        assert_eq!(without_uri_prefix("/admin", "/admin"), "/");
        assert_eq!(without_uri_prefix("/admin/users/{user}", "/admin/"), "/users/{user}");
        assert_eq!(without_uri_prefix("/administrators", "/admin"), "/administrators");
    }
}
