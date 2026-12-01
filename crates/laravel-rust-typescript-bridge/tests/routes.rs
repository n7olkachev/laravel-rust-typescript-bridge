//! How an application's routes become route helpers: which routes are exported, what they're
//! named, and which files hold them.

mod support;

use laravel_rust_typescript_bridge::ir::{HttpMethod, RouteDef, RouteTargetKind};
use laravel_rust_typescript_bridge::{Bridge, GeneratedFiles, parse_placeholders, parse_route};

#[track_caller]
fn assert_has(ts: &str, expected: &str) {
    assert!(ts.contains(expected), "expected:\n{expected}\n\nin:\n{ts}");
}

#[track_caller]
fn file<'a>(files: &'a GeneratedFiles, path: &str) -> &'a str {
    files.get(path).unwrap_or_else(|| {
        let paths: Vec<_> = files.files().keys().collect();
        panic!("`{path}` wasn't generated: {paths:?}")
    })
}

fn paths(files: &GeneratedFiles) -> Vec<String> {
    files.files().keys().map(|path| path.display().to_string()).collect()
}

fn bridge() -> Bridge {
    Bridge::new()
        .routes_from_app(&support::app())
        .strip_handler_prefix(support::HANDLERS)
}

/// A route as `route:list` describes it.
fn route(methods: &[&str], uri: &str, handler: &str) -> RouteDef {
    let methods: Vec<String> = methods.iter().map(|method| (*method).to_owned()).collect();
    parse_route(&methods, uri, None, handler, &[])
}

#[test]
fn placeholders_are_read_as_laravel_writes_them() {
    let names = |pattern: &str| -> Vec<(String, Option<String>, bool, bool)> {
        parse_placeholders(pattern, false)
            .into_iter()
            .map(|param| (param.name, param.key_field, param.optional, param.wildcard))
            .collect()
    };
    let plain = |name: &str| (name.to_owned(), None, false, false);

    assert_eq!(names("/posts"), []);
    assert_eq!(names("/posts/{post}"), [plain("post")]);
    assert_eq!(
        names("/posts/{post}/comments/{comment}"),
        [plain("post"), plain("comment")]
    );
    assert_eq!(
        names("/posts/{post:slug}"),
        [("post".to_owned(), Some("slug".to_owned()), false, false)]
    );
    assert_eq!(names("/users/user-{id}"), [plain("id")]);
    assert_eq!(
        names("/archive/{year?}/{month?}"),
        [
            ("year".to_owned(), None, true, false),
            ("month".to_owned(), None, true, false)
        ]
    );
    assert_eq!(names("/files/{*path}"), [("path".to_owned(), None, false, true)]);
    // Doubled braces are literal braces.
    assert_eq!(names("/{{draft}}/{post}"), [plain("post")]);

    let domain = parse_placeholders("{account}.example.com", true);
    assert_eq!(domain.len(), 1);
    assert_eq!(domain[0].name, "account");
    assert!(domain[0].is_domain);
}

#[test]
fn a_route_is_what_its_handler_says_it_is() {
    let target = |handler: &str, uri: &str| route(&["GET", "HEAD"], uri, handler).target;

    assert_eq!(
        target("app::http::handlers::posts::show", "/posts/{post}"),
        RouteTargetKind::Handler {
            path: "app::http::handlers::posts::show".to_owned()
        }
    );
    assert_eq!(
        target("inertia Marketing/About", "/about"),
        RouteTargetKind::Inertia {
            component: "Marketing/About".to_owned()
        }
    );
    assert_eq!(
        target("view legal.terms", "/terms"),
        RouteTargetKind::View {
            name: "legal.terms".to_owned()
        }
    );
    assert_eq!(target("redirect 302 Found → /posts", "/old"), RouteTargetKind::Redirect);
    assert_eq!(
        target("app::routes::web::routes::{{closure}}", "/closure"),
        RouteTargetKind::Closure
    );
    assert_eq!(
        target("app::routes::web::routes::{{closure}}", "/{fallback}"),
        RouteTargetKind::Fallback
    );

    let parsed = parse_route(
        &["GET".to_owned(), "HEAD".to_owned()],
        "/users/{user}",
        Some("{account}.example.com"),
        "app::http::handlers::users::show",
        &["Authenticate".to_owned()],
    );
    assert_eq!(parsed.methods, [HttpMethod::Get, HttpMethod::Head]);
    assert_eq!(parsed.middleware, ["Authenticate"]);
    let params: Vec<(&str, bool)> = parsed
        .params
        .iter()
        .map(|param| (param.name.as_str(), param.is_domain))
        .collect();
    assert_eq!(params, [("account", true), ("user", false)]);
}

#[test]
fn routes_are_grouped_by_their_handlers_modules() {
    let files = bridge().generate().unwrap();

    assert_eq!(
        paths(&files),
        [
            "index.ts",
            "routes/admin/index.ts",
            "routes/admin/users.ts",
            "routes/archive.ts",
            "routes/comments.ts",
            "routes/dashboard.ts",
            "routes/files.ts",
            // A module named `index` is a directory, so its file isn't its parent's.
            "routes/index/index.ts",
            "routes/index.ts",
            "routes/posts.ts",
            "routes/settings/billing.ts",
            "routes/settings/index.ts",
            "routes/tags.ts",
            "routes/tenants.ts",
            "runtime.ts",
        ]
    );

    assert_eq!(
        file(&files, "index.ts"),
        "// This file is auto-generated by laravel-rust-typescript-bridge. Do not edit manually.

export * from './runtime';
export { default as routes } from './routes/index';
"
    );

    // A resource's `PUT` and `PATCH` routes are one handler's, so they're one helper.
    assert_has(
        file(&files, "routes/posts.ts"),
        "import { defineRoute } from '../runtime';
import type { RouteParam } from '../runtime';

/**
 * `GET|HEAD /posts/create`
 *
 * @see routes::support::handlers::posts::create
 */
const create = /* @__PURE__ */ defineRoute<never, ['get', 'head']>(['get', 'head'], '/posts/create', null, []);
",
    );
    assert_has(
        file(&files, "routes/posts.ts"),
        "type update$Args = { post: RouteParam } | [post: RouteParam] | RouteParam;
/**
 * `PUT|PATCH /posts/{post}`
 *
 * @see routes::support::handlers::posts::update
 */
const update = /* @__PURE__ */ defineRoute<update$Args, ['put', 'patch']>(
    ['put', 'patch'],
    '/posts/{post}',
    null,
    [['post', 'id']],
);
",
    );
    // A reserved word is exported under its own name, from a binding that isn't one.
    assert_has(
        file(&files, "routes/posts.ts"),
        "export { create, _delete as delete, destroy, edit, index, _new as new, show, store, update };

const __routes = {
    create,
    delete: _delete,
    destroy,
    edit,
    index,
    new: _new,
    show,
    store,
    update,
};

export default __routes;
",
    );

    // Each kind of parameter is described to the runtime.
    assert_has(
        file(&files, "routes/tags.ts"),
        "type show$Args = { tag: RouteParam<'slug'> } | [tag: RouteParam<'slug'>] | RouteParam<'slug'>;",
    );
    assert_has(
        file(&files, "routes/tags.ts"),
        "    '/tags/{tag:slug}',\n    null,\n    [['tag', 'slug']],\n",
    );
    assert_has(
        file(&files, "routes/archive.ts"),
        "type index$Args = { year?: RouteParam; month?: RouteParam } | [year?: RouteParam, month?: RouteParam];",
    );
    assert_has(
        file(&files, "routes/archive.ts"),
        "defineRoute<index$Args | undefined, ['get', 'head']>(",
    );
    assert_has(
        file(&files, "routes/files.ts"),
        "    '/files/{*path}',\n    null,\n    [['path', 'id', true]],\n",
    );
    assert_has(
        file(&files, "routes/comments.ts"),
        "type show$Args = { post: RouteParam; comment: RouteParam } | [post: RouteParam, comment: RouteParam];",
    );
    assert_has(
        file(&files, "routes/tenants.ts"),
        "type dashboard$Args = { account: RouteParam; tab: RouteParam } | [account: RouteParam, tab: RouteParam];
/**
 * `GET|HEAD /dashboard/{tab}`
 *
 * On the domain `{account}.example.com`.
 *
 * @see routes::support::handlers::tenants::dashboard
 */
const dashboard = /* @__PURE__ */ defineRoute<dashboard$Args, ['get', 'head']>(
    ['get', 'head'],
    '/dashboard/{tab}',
    '{account}.example.com',
    [['account', 'id'], ['tab', 'id']],
);
",
    );

    // A module can't export `default`, so the route gets an underscore.
    assert_has(
        file(&files, "routes/settings/index.ts"),
        "import __mod_billing from './billing';",
    );
    assert_has(
        file(&files, "routes/settings/index.ts"),
        "export { _default, __mod_billing as billing };",
    );

    // The root holds the pages' routes and each module. The `Dashboard` page and the `dashboard`
    // module share a name, so one export is both.
    let root = file(&files, "routes/index.ts");
    assert_has(
        root,
        "import { defineRoute, mergeRouteGroup } from '../runtime';
import __mod_admin from './admin/index';
import __mod_archive from './archive';
import __mod_comments from './comments';
import __mod_dashboard from './dashboard';
import __mod_files from './files';
import __mod_index from './index/index';
import __mod_posts from './posts';
import __mod_settings from './settings/index';
import __mod_tags from './tags';
import __mod_tenants from './tenants';
",
    );
    assert_has(
        root,
        "/**
 * `GET|HEAD /dashboard`
 *
 * @see inertia Dashboard
 */
const dashboard = /* @__PURE__ */ defineRoute<never, ['get', 'head']>(['get', 'head'], '/dashboard', null, []);
const dashboard$group = /* @__PURE__ */ mergeRouteGroup(dashboard, __mod_dashboard);
",
    );
    assert_has(
        root,
        "export {
    __mod_admin as admin,
    __mod_archive as archive,
    __mod_comments as comments,
    dashboard$group as dashboard,
    __mod_files as files,
    home,
    __mod_index as index,
    __mod_posts as posts,
    __mod_settings as settings,
    __mod_tags as tags,
    __mod_tenants as tenants,
};
",
    );
}

#[test]
fn only_an_applications_own_linkable_routes_are_exported() {
    let files = bridge().generate().unwrap();
    let everything: String = files.files().values().map(String::as_str).collect();

    // The health check, fallbacks, closures, views, and the framework's own routes are left out.
    for absent in ["'/up'", "fallback", "closure", "/terms", "_workflow", "laravel::"] {
        assert!(!everything.contains(absent), "`{absent}` was exported");
    }

    // Views and closures are exported when they're asked for, named after the view or the URI.
    let files = bridge()
        .include_view_routes(true)
        .include_closures(true)
        .generate()
        .unwrap();
    assert_has(
        file(&files, "routes/legal.ts"),
        "const terms = /* @__PURE__ */ defineRoute<never, ['get', 'head']>(['get', 'head'], '/terms', null, []);",
    );
    assert_has(file(&files, "routes/index.ts"), "'/closure', null, []);");

    // Pages registered without a handler can be left out, and the framework's routes let in.
    let files = bridge().include_inertia_routes(false).generate().unwrap();
    assert!(!file(&files, "routes/index.ts").contains("inertia Home"));
    let files = bridge().include_framework_routes(true).generate().unwrap();
    assert_has(file(&files, "routes/laravel/workflow/url.ts"), "'/_workflow/resume'");
}

#[test]
fn routes_are_chosen_by_their_uris() {
    let admin = bridge().include_route_prefix("/admin").generate().unwrap();
    assert_eq!(
        paths(&admin),
        [
            "index.ts",
            "routes/admin/index.ts",
            "routes/admin/users.ts",
            "routes/index.ts",
            "runtime.ts"
        ]
    );

    // A prefix is whole segments: `/post` isn't a prefix of `/posts`.
    assert!(bridge().include_route_prefix("/post").generate().unwrap().is_empty());
    let posts = bridge().include_route_prefix("/posts/").generate().unwrap();
    assert!(posts.get("routes/posts.ts").is_some());
    assert!(posts.get("routes/comments.ts").is_some());
    assert!(posts.get("routes/tags.ts").is_none());

    let without = bridge()
        .exclude_route_prefix("/admin")
        .exclude_route_prefix("/posts")
        .exclude_uri("/ping")
        .generate()
        .unwrap();
    for absent in [
        "routes/admin/users.ts",
        "routes/posts.ts",
        "routes/comments.ts",
        "routes/index/index.ts",
    ] {
        assert!(without.get(absent).is_none(), "`{absent}` was generated");
    }
    assert!(without.get("routes/tags.ts").is_some());

    // Without routes or types, nothing is written at all.
    assert!(bridge().include_routes(false).generate().unwrap().is_empty());
    assert!(Bridge::new().generate().unwrap().is_empty());
}

#[test]
fn a_package_exports_its_routes_from_wherever_it_is_mounted() {
    // A package's routes, as an application mounted them under a path of its choosing.
    let routes = [
        route(&["GET", "HEAD"], "/back-office", "admin_panel::http::handlers::shell"),
        route(
            &["GET", "HEAD"],
            "/back-office/api/panel",
            "admin_panel::http::handlers::panel",
        ),
        route(
            &["GET", "HEAD"],
            "/back-office/api/resources/{slug}/records/{id}",
            "admin_panel::http::handlers::records::show",
        ),
        route(
            &["PATCH"],
            "/back-office/api/resources/{slug}/records/{id}",
            "admin_panel::http::handlers::records::update",
        ),
        route(
            &["PUT"],
            "/back-office/api/resources/{slug}/records/{id}",
            "admin_panel::http::handlers::records::update",
        ),
        route(&["GET", "HEAD"], "/posts", "app::http::handlers::posts::index"),
    ];

    let files = Bridge::new()
        .routes(routes)
        .include_route_prefix("/back-office")
        .strip_uri_prefix("/back-office")
        .strip_handler_prefix("admin_panel::http::handlers::")
        .single_file()
        .generate()
        .unwrap();

    assert_eq!(paths(&files), ["index.ts"]);
    let ts = file(&files, "index.ts");
    // The helpers hold the URIs without the mount path, which the frontend sets as the base.
    assert_has(
        ts,
        "const route$shell = /* @__PURE__ */ defineRoute<never, ['get', 'head']>(['get', 'head'], '/', null, []);",
    );
    assert_has(
        ts,
        "const route$panel = /* @__PURE__ */ defineRoute<never, ['get', 'head']>(['get', 'head'], '/api/panel', null, []);",
    );
    assert_has(
        ts,
        "type route$records$update$Args = { slug: RouteParam; id: RouteParam } | [slug: RouteParam, id: RouteParam];
/**
 * `PATCH|PUT /api/resources/{slug}/records/{id}`
 *
 * @see admin_panel::http::handlers::records::update
 */
const route$records$update = /* @__PURE__ */ defineRoute<route$records$update$Args, ['patch', 'put']>(
    ['patch', 'put'],
    '/api/resources/{slug}/records/{id}',
    null,
    [['slug', 'id'], ['id', 'id']],
);
",
    );
    assert_has(
        ts,
        "export const routes = {
    panel: route$panel,
    records: {
        show: route$records$show,
        update: route$records$update,
    },
    shell: route$shell,
};
",
    );
    assert_has(ts, "export function setRouteBase(base: string): void {");
    assert!(
        !ts.contains("/posts"),
        "the application's own route was exported:\n{ts}"
    );
    assert!(!ts.contains("back-office"), "the mount path was exported:\n{ts}");
}

#[test]
fn routes_that_would_share_a_name_get_names_of_their_own() {
    // Two pages whose components end alike, and a handler registered for two different URIs.
    let routes = [
        route(&["GET", "HEAD"], "/reports", "app::http::handlers::reports::show"),
        route(&["POST"], "/reports", "app::http::handlers::reports::show"),
        route(
            &["GET", "HEAD"],
            "/reports/{report}",
            "app::http::handlers::reports::show",
        ),
        route(&["GET", "HEAD"], "/about-us", "inertia About"),
        route(&["GET", "HEAD"], "/about/team", "inertia about/Team"),
    ];

    let files = Bridge::new().routes(routes).single_file().generate().unwrap();
    let ts = file(&files, "index.ts");

    // One handler on one URI is one helper with both methods. The same handler on another URI is
    // another helper, named after its method.
    assert_has(
        ts,
        "const route$reports$show = /* @__PURE__ */ defineRoute<never, ['get', 'head', 'post']>(",
    );
    assert_has(
        ts,
        "const route$reports$show_get = /* @__PURE__ */ defineRoute<route$reports$show_get$Args, ['get', 'head']>(",
    );
    // A page and a directory of pages with one name share an export.
    assert_has(
        ts,
        "export const routes = {
    about: /* @__PURE__ */ mergeRouteGroup(route$about, {
        team: route$about$team,
    }),
    reports: {
        show: route$reports$show,
        show_get: route$reports$show_get,
    },
};
",
    );
}
