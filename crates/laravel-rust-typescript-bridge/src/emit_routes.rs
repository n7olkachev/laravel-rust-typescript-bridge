//! Emits Wayfinder-style route helpers: the `runtime.ts` they share, and either a module per
//! handler module (`routes/posts.ts`) or one nested `routes` object.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::PathBuf;

use crate::emit_types::{
    DEFAULT_HEADER, PRINT_WIDTH, TypeImports, TypePrinter, format_property_key, is_valid_ts_identifier, quote_ts_string,
};
use crate::ir::{HttpMethod, RouteDef, RouteParamDef, RouteResponse, RouteSignature, TypeRef};
use crate::routes::{ResolvedRoute, RouteTree, is_js_reserved};
use crate::signature::is_unknown;

/// Configuration for emitting route helpers.
#[derive(Debug, Clone)]
pub struct RoutesEmitConfig {
    /// The comment at the top of each emitted file.
    pub header: String,
    /// One level of indentation.
    pub indent: String,
    /// The extension of relative imports in modular output, such as `".js"` or `".ts"`.
    /// Leave it empty for a bundler such as Vite.
    pub import_extension: String,
}

impl Default for RoutesEmitConfig {
    fn default() -> Self {
        Self {
            header: DEFAULT_HEADER.to_owned(),
            indent: "    ".to_owned(),
            import_extension: String::new(),
        }
    }
}

/// The `runtime.ts` that every route helper calls, with its header.
pub fn emit_runtime_file(config: &RoutesEmitConfig) -> String {
    let mut out = String::new();
    if !config.header.is_empty() {
        out.push_str(&config.header);
        out.push_str("\n\n");
    }
    out.push_str(RUNTIME);
    out
}

/// The runtime alone, for single-file output.
pub fn emit_runtime_body() -> &'static str {
    RUNTIME
}

/// The runtime needs no DOM types, so it also type-checks for Node, workers, and server-side
/// rendering.
const RUNTIME: &str = include_str!("runtime.ts");

/// The names of the runtime that a route file imports.
#[derive(Default)]
struct Imports {
    values: Vec<&'static str>,
    types: Vec<&'static str>,
}

impl Imports {
    fn value(&mut self, name: &'static str) {
        if !self.values.contains(&name) {
            self.values.push(name);
        }
    }

    fn ty(&mut self, name: &'static str) {
        if !self.types.contains(&name) {
            self.types.push(name);
        }
    }

    fn write(mut self, out: &mut String, from: &str) {
        self.values.sort_unstable();
        self.types.sort_unstable();
        if !self.values.is_empty() {
            let _ = writeln!(out, "import {{ {} }} from '{from}';", self.values.join(", "));
        }
        if !self.types.is_empty() {
            let _ = writeln!(out, "import type {{ {} }} from '{from}';", self.types.join(", "));
        }
    }
}

/// Emit a file per route module: `routes/index.ts`, `routes/posts.ts`, `routes/admin/users.ts`.
/// A file imports the types that its routes take and answer with from `types.ts`.
///
/// Returns each file's contents by its path under the output directory.
pub(crate) fn emit_modular_routes(
    tree: &RouteTree,
    config: &RoutesEmitConfig,
    types: &TypePrinter<'_>,
) -> BTreeMap<PathBuf, String> {
    let mut files = BTreeMap::new();
    if !tree.is_empty() {
        emit_modular_node(tree, &[], config, types, &mut files);
    }
    files
}

/// A module is a directory when it has modules of its own. A module named `index` is one too, so
/// that its file can't be mistaken for its parent's.
fn is_directory(name: &str, node: &RouteTree) -> bool {
    !node.children.is_empty() || name == "index"
}

fn emit_modular_node(
    node: &RouteTree,
    path: &[String],
    config: &RoutesEmitConfig,
    types: &TypePrinter<'_>,
    files: &mut BTreeMap<PathBuf, String>,
) {
    let mut file = PathBuf::from("routes");
    match path.split_last() {
        None => file.push("index.ts"),
        Some((name, parents)) => {
            file.extend(parents);
            if is_directory(name, node) {
                file.push(name);
                file.push("index.ts");
            } else {
                file.push(format!("{name}.ts"));
            }
        }
    }

    let extension = &config.import_extension;
    let depth = file.components().count() - 1;
    let above = "../".repeat(depth);

    let mut out = String::new();
    if !config.header.is_empty() {
        out.push_str(&config.header);
        out.push_str("\n\n");
    }

    let mut imports = Imports::default();
    if !node.routes.is_empty() {
        imports.value("defineRoute");
    }
    if node.routes.values().any(|resolved| !resolved.route.params.is_empty()) {
        imports.ty("RouteParam");
    }
    if node.routes.keys().any(|name| node.children.contains_key(name)) {
        imports.value("mergeRouteGroup");
    }
    imports.write(&mut out, &format!("{above}runtime{extension}"));

    // The routes are written first, to learn which types they name. A type that has the name of
    // something else in the file is imported under another name.
    let mut reserved: BTreeSet<String> = ["defineRoute", "mergeRouteGroup", "RouteParam", "__routes"]
        .map(str::to_owned)
        .into();
    for name in node.routes.keys() {
        let local = local_ident(name);
        reserved.extend([format!("{local}$Args"), format!("{local}$group")]);
        reserved.insert(local);
    }
    reserved.extend(node.children.keys().map(|name| format!("__mod_{name}")));
    let mut type_imports = TypeImports::new(reserved);

    let mut routes = String::new();
    // What the module exports: each name, and the local binding that holds it.
    let mut exports: Vec<(String, String)> = Vec::new();
    for (name, resolved) in &node.routes {
        routes.push('\n');
        let mut local = local_ident(name);
        emit_route(&mut routes, resolved, &local, config, &mut |ty| {
            types.print_importing(ty, &mut type_imports)
        });
        if node.children.contains_key(name) {
            // The route shares its name with a module, so one export holds both.
            let merged = format!("{local}$group");
            let _ = writeln!(
                routes,
                "const {merged} = /* @__PURE__ */ mergeRouteGroup({local}, __mod_{name});"
            );
            local = merged;
        }
        exports.push((name.clone(), local));
    }
    type_imports.write(&mut out, &format!("{above}types{extension}"), &config.indent);

    // Each module of this module is a file of its own, imported as an object of its routes.
    let mut modules: Vec<(&String, String)> = Vec::new();
    for (name, child) in &node.children {
        let mut child_path = path.to_vec();
        child_path.push(name.clone());
        emit_modular_node(child, &child_path, config, types, files);

        let local = format!("__mod_{name}");
        let from = if is_directory(name, child) {
            format!("./{name}/index{extension}")
        } else {
            format!("./{name}{extension}")
        };
        let _ = writeln!(out, "import {local} from '{from}';");
        modules.push((name, local));
    }
    out.push_str(&routes);

    for (name, local) in modules {
        if !node.routes.contains_key(name) {
            exports.push((name.clone(), local));
        }
    }
    exports.sort();

    if !exports.is_empty() {
        out.push('\n');
        let named: Vec<String> = exports
            .iter()
            .map(|(name, local)| {
                if name == local {
                    name.clone()
                } else {
                    format!("{local} as {name}")
                }
            })
            .collect();
        let one_line = format!("export {{ {} }};", named.join(", "));
        if one_line.len() <= PRINT_WIDTH {
            let _ = writeln!(out, "{one_line}");
        } else {
            let _ = writeln!(out, "export {{");
            for export in &named {
                let _ = writeln!(out, "{}{export},", config.indent);
            }
            let _ = writeln!(out, "}};");
        }

        let _ = writeln!(out, "\nconst __routes = {{");
        for (name, local) in &exports {
            if name == local {
                let _ = writeln!(out, "{}{name},", config.indent);
            } else {
                let _ = writeln!(out, "{}{}: {local},", config.indent, format_property_key(name));
            }
        }
        let _ = writeln!(out, "}};\n\nexport default __routes;");
    }

    files.insert(file, out);
}

/// Emit every route as one nested object, `export const routes = { posts: { show, .. } }`, for a
/// file that also holds the runtime and the types.
pub(crate) fn emit_single_file_routes_body(
    tree: &RouteTree,
    config: &RoutesEmitConfig,
    types: &TypePrinter<'_>,
) -> String {
    let mut out = String::new();
    if tree.is_empty() {
        return out;
    }

    emit_flat_routes(&mut out, tree, &[], config, types);
    out.push_str("export const routes = ");
    emit_nested_object(&mut out, tree, &[], config, 0);
    out.push_str(";\n");
    out
}

fn emit_flat_routes(
    out: &mut String,
    node: &RouteTree,
    path: &[String],
    config: &RoutesEmitConfig,
    types: &TypePrinter<'_>,
) {
    for (name, resolved) in &node.routes {
        emit_route(out, resolved, &flat_ident(path, name), config, &mut |ty| {
            types.print(ty)
        });
        out.push('\n');
    }
    for (name, child) in &node.children {
        let mut child_path = path.to_vec();
        child_path.push(name.clone());
        emit_flat_routes(out, child, &child_path, config, types);
    }
}

/// The binding of a route in single-file output. `$` separates the modules, because a module's
/// own name may hold an underscore.
fn flat_ident(path: &[String], name: &str) -> String {
    let mut ident = String::from("route");
    for segment in path {
        ident.push('$');
        ident.push_str(segment);
    }
    ident.push('$');
    ident.push_str(name);
    ident
}

fn emit_nested_object(out: &mut String, node: &RouteTree, path: &[String], config: &RoutesEmitConfig, depth: usize) {
    let pad = config.indent.repeat(depth);
    let inner = config.indent.repeat(depth + 1);
    out.push_str("{\n");

    let mut names: Vec<&String> = node.routes.keys().chain(node.children.keys()).collect();
    names.sort();
    names.dedup();
    for name in names {
        let _ = write!(out, "{inner}{}: ", format_property_key(name));
        let route = node.routes.contains_key(name).then(|| flat_ident(path, name));
        match (route, node.children.get(name)) {
            (Some(route), None) => out.push_str(&route),
            (route, Some(child)) => {
                let mut child_path = path.to_vec();
                child_path.push(name.clone());
                if let Some(route) = &route {
                    let _ = write!(out, "/* @__PURE__ */ mergeRouteGroup({route}, ");
                }
                emit_nested_object(out, child, &child_path, config, depth + 1);
                if route.is_some() {
                    out.push(')');
                }
            }
            (None, None) => unreachable!("every name is a route or a module"),
        }
        out.push_str(",\n");
    }

    let _ = write!(out, "{pad}}}");
}

/// What a route takes and answers with, as TypeScript: the members of the type that the route's
/// helper carries, and what the helper's documentation says of them.
#[derive(Default)]
struct SignatureText {
    members: Vec<String>,
    sentences: Vec<String>,
}

impl SignatureText {
    fn of(signature: &RouteSignature, print: &mut dyn FnMut(&TypeRef) -> String) -> Self {
        let mut text = Self::default();
        // A type that is `unknown` says nothing, so the helper doesn't carry it.
        let mut known = |ty: &TypeRef| (!is_unknown(ty)).then(|| print(ty));

        if let Some(input) = signature.input.as_ref().and_then(&mut known) {
            text.sentences.push(format!("Takes `{input}`."));
            text.members.push(format!("input: {input}"));
        }
        if let Some(query) = signature.query.as_ref().and_then(&mut known) {
            text.sentences.push(format!("Reads `{query}` from the query string."));
            text.members.push(format!("query: {query}"));
        }
        match &signature.response {
            RouteResponse::Json { ty } => match known(ty) {
                Some(output) => {
                    text.sentences.push(format!("Answers with `{output}`."));
                    text.members.push(format!("output: {output}"));
                }
                None => text.sentences.push("Answers with JSON.".to_owned()),
            },
            RouteResponse::Empty => {
                text.sentences.push("Answers with no content.".to_owned());
                text.members.push("output: void".to_owned());
            }
            RouteResponse::Text => {
                text.sentences.push("Answers with text.".to_owned());
                text.members.push("output: string".to_owned());
            }
            RouteResponse::Page => text.sentences.push("Renders an Inertia page.".to_owned()),
            RouteResponse::Redirect => text.sentences.push("Redirects.".to_owned()),
            RouteResponse::Html => text.sentences.push("Answers with HTML.".to_owned()),
            RouteResponse::Unknown => {}
        }

        text
    }
}

/// Emit one route helper as the binding `local`: a function that returns the route's URL and
/// method, with `.url()`, a function per method, `.form`, and the route's `definition`. The
/// helper carries the types of what the route takes and answers with, which `print` writes.
fn emit_route(
    out: &mut String,
    resolved: &ResolvedRoute,
    local: &str,
    config: &RoutesEmitConfig,
    print: &mut dyn FnMut(&TypeRef) -> String,
) {
    let route = &resolved.route;
    let indent = &config.indent;
    let signature = route
        .signature
        .as_ref()
        .map(|signature| SignatureText::of(signature, print))
        .unwrap_or_default();

    // The type of the route's parameters, which the helper takes before its options.
    let params_type = if route.params.is_empty() {
        "never".to_owned()
    } else {
        let alias = format!("{local}$Args");
        let forms = args_union(&route.params);
        let one_line = format!("type {alias} = {};", forms.join(" | "));
        if one_line.len() <= PRINT_WIDTH {
            let _ = writeln!(out, "{one_line}");
        } else {
            let _ = writeln!(out, "type {alias} =");
            let last = forms.len() - 1;
            for (index, form) in forms.iter().enumerate() {
                let end = if index == last { ";" } else { "" };
                let _ = writeln!(out, "{indent}| {form}{end}");
            }
        }
        if route.params.iter().all(|param| param.optional) {
            format!("{alias} | undefined")
        } else {
            alias
        }
    };

    let verbs: Vec<&str> = route.methods.iter().map(|method| method.as_upper()).collect();
    let _ = writeln!(out, "/**");
    let _ = writeln!(out, " * `{} {}`", verbs.join("|"), route.uri.replace("*/", "*\\/"));
    if let Some(domain) = &route.domain {
        let _ = writeln!(out, " *");
        let _ = writeln!(out, " * On the domain `{}`.", domain.replace("*/", "*\\/"));
    }
    if !signature.sentences.is_empty() {
        let _ = writeln!(out, " *");
        let paragraph = signature.sentences.join(" ").replace("*/", "*\\/");
        if paragraph.len() + " * ".len() <= PRINT_WIDTH {
            let _ = writeln!(out, " * {paragraph}");
        } else {
            for sentence in &signature.sentences {
                let _ = writeln!(out, " * {}", sentence.replace("*/", "*\\/"));
            }
        }
    }
    let _ = writeln!(out, " *");
    let _ = writeln!(out, " * @see {}", route.handler.replace("*/", "*\\/"));
    let _ = writeln!(out, " */");

    let methods: Vec<String> = effective_methods(route)
        .iter()
        .map(|method| format!("'{}'", method.as_lower()))
        .collect();
    let methods = format!("[{}]", methods.join(", "));
    let specs: Vec<String> = route
        .params
        .iter()
        .map(|param| {
            let name = quote_ts_string(&param.name);
            let key = quote_ts_string(param.key_field.as_deref().unwrap_or("id"));
            if param.wildcard {
                format!("[{name}, {key}, true]")
            } else {
                format!("[{name}, {key}]")
            }
        })
        .collect();
    let arguments = [
        methods.clone(),
        quote_ts_string(&route.uri),
        route
            .domain
            .as_deref()
            .map_or_else(|| "null".to_owned(), quote_ts_string),
        format!("[{}]", specs.join(", ")),
    ];

    let mut generics = vec![params_type, methods];
    if !signature.members.is_empty() {
        generics.push(format!("{{ {} }}", signature.members.join("; ")));
    }

    let define = format!("const {local} = /* @__PURE__ */ defineRoute<");
    let call = format!("{define}{}>(", generics.join(", "));
    let one_line = format!("{call}{});", arguments.join(", "));
    if one_line.len() <= PRINT_WIDTH {
        let _ = writeln!(out, "{one_line}");
        return;
    }
    if call.len() <= PRINT_WIDTH {
        let _ = writeln!(out, "{call}");
    } else {
        // TypeScript takes no comma after the last of a call's type arguments.
        let _ = writeln!(out, "{define}");
        let _ = writeln!(out, "{indent}{}", generics.join(&format!(",\n{indent}")));
        let _ = writeln!(out, ">(");
    }
    for argument in &arguments {
        let _ = writeln!(out, "{indent}{argument},");
    }
    let _ = writeln!(out, ");");
}

/// The methods a route's helper offers. A route for any method offers them all.
fn effective_methods(route: &RouteDef) -> Vec<HttpMethod> {
    if route.methods.is_empty() {
        return vec![HttpMethod::Get];
    }
    if route.methods.contains(&HttpMethod::Any) {
        return vec![
            HttpMethod::Get,
            HttpMethod::Head,
            HttpMethod::Post,
            HttpMethod::Put,
            HttpMethod::Patch,
            HttpMethod::Delete,
            HttpMethod::Options,
        ];
    }
    route.methods.clone()
}

/// The forms a route's parameters may take: an object by name, a tuple in order, or, for a
/// route's only parameter, the value itself.
fn args_union(params: &[RouteParamDef]) -> Vec<String> {
    let param_type = |param: &RouteParamDef| match param.key_field.as_deref() {
        None | Some("id") => "RouteParam".to_owned(),
        Some(key) => format!("RouteParam<{}>", quote_ts_string(key)),
    };
    let optional = |param: &RouteParamDef| if param.optional { "?" } else { "" };

    let object: Vec<String> = params
        .iter()
        .map(|param| {
            format!(
                "{}{}: {}",
                format_property_key(&param.name),
                optional(param),
                param_type(param)
            )
        })
        .collect();
    let tuple: Vec<String> = params
        .iter()
        .map(|param| format!("{}{}: {}", tuple_label(&param.name), optional(param), param_type(param)))
        .collect();

    let mut forms = vec![
        format!("{{ {} }}", object.join("; ")),
        format!("[{}]", tuple.join(", ")),
    ];
    if let [only] = params {
        forms.push(param_type(only));
    }
    forms
}

/// A tuple element's label, which must be an identifier.
fn tuple_label(name: &str) -> String {
    if is_valid_ts_identifier(name) {
        return name.to_owned();
    }
    let mut label: String = name
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() || character == '_' {
                character
            } else {
                '_'
            }
        })
        .collect();
    if !label.starts_with(|first: char| first.is_ascii_alphabetic() || first == '_') {
        label.insert(0, '_');
    }
    label
}

/// The local binding of an exported route. A reserved word, such as `delete`, gets an underscore,
/// and is exported under its own name.
fn local_ident(name: &str) -> String {
    if is_js_reserved(name) {
        format!("_{name}")
    } else {
        name.to_owned()
    }
}
