//! The generated TypeScript is type-checked by `tsc` and run by Node, in each layout.

mod support;

use std::path::Path;

use laravel::pagination::Paginator;
use laravel::time::Timestamp;
use laravel::validation::Sometimes;
use laravel_rust_typescript_bridge::{Bridge, TypeScript};
use serde::{Deserialize, Serialize};
use support::TypeScriptTools;

#[derive(Serialize, Deserialize, laravel::Enum, TypeScript)]
#[serde(rename_all = "snake_case")]
#[ts(no_register)]
enum PostStatus {
    Draft,
    Published,
}

#[derive(Serialize, TypeScript)]
#[ts(no_register)]
struct Post {
    id: i64,
    slug: String,
    title: String,
    status: PostStatus,
    published_at: Option<Timestamp>,
}

#[derive(Serialize, TypeScript)]
#[ts(no_register)]
struct PostsIndexProps {
    posts: Paginator<Post>,
    can_create: bool,
}

#[laravel::input]
#[validate(anyone)]
#[derive(TypeScript)]
#[ts(no_register)]
struct UpdatePost {
    #[validate(required, max_length(255))]
    title: Sometimes<String>,
    status: Sometimes<PostStatus>,
    published_at: Sometimes<Option<Timestamp>>,
}

/// A type in a namespace, which Node must be able to erase.
#[derive(Serialize, TypeScript)]
#[ts(no_register, namespace = "Admin")]
struct Widget {
    label: String,
    post: Post,
}

/// A type in a namespace that has the name of a type outside it, and refers to that type.
#[derive(Serialize, TypeScript)]
#[ts(no_register, namespace = "Admin", rename = "Post")]
struct AdminPost {
    post: Post,
    widgets: Vec<Widget>,
    by_status: std::collections::BTreeMap<PostStatus, Vec<Post>>,
}

fn bridge() -> Bridge {
    Bridge::new()
        .register::<PostsIndexProps>()
        .register::<UpdatePost>()
        .register::<Widget>()
        .register::<AdminPost>()
        .routes_from_app(&support::app())
        .strip_handler_prefix(support::HANDLERS)
}

/// Types that must hold, and mistakes that must not compile.
const TYPES: &str = r"
import { routes, setRouteBase } from './index.ts';
import type {
    Admin,
    Paginator,
    Post,
    PostsIndexProps,
    RouteDefinition,
    RouteFormDefinition,
    UpdatePost,
} from './index.ts';

declare const post: Post;

export const calls: [
    RouteDefinition<'get'>,
    RouteDefinition<'get'>,
    RouteDefinition<'head'>,
    RouteDefinition<'put'>,
    RouteDefinition<'patch'>,
    RouteDefinition<'delete'>,
    RouteFormDefinition<'post'>,
    RouteFormDefinition<'post'>,
    RouteFormDefinition<'get'>,
    string,
    readonly ['put', 'patch'],
] = [
    routes.posts.show(post),
    routes.posts.show({ post: 7 }, { query: { page: 2 } }),
    routes.posts.show.head([post]),
    routes.posts.update(post),
    routes.posts.update.patch(7),
    routes.posts.destroy('7'),
    routes.posts.update.form(post),
    routes.posts.update.form.patch(post),
    routes.posts.index.form(),
    routes.posts.show.url(post),
    routes.posts.update.definition.methods,
];

// Parameters may be optional, found by another key, or given in order.
routes.archive.index();
routes.archive.index({ year: 2026 });
routes.archive.index([2026, 12], { mergeQuery: { page: null } });
routes.tags.show({ slug: 'rust' });
routes.tags.show({ tag: 'rust' });
routes.comments.show({ post, comment: 2 });
routes.comments.show([post, { id: 2 }]);
routes.tenants.dashboard({ account: 'acme', tab: 'billing' });

// A reserved word is still the route's name, and a route may share its name with a module.
routes.posts.delete(post);
routes.posts.new();
routes.settings._default();
routes.settings.billing.show();
routes.dashboard();
routes.dashboard.stats();
routes.index.ping();
routes.admin.users.show(1);
setRouteBase('/app');

// @ts-expect-error a post is required
routes.posts.show();
// @ts-expect-error a tag is found by its slug, not its id
routes.tags.show({ id: 1 });
// @ts-expect-error the route doesn't answer POST
routes.posts.show.post(post);
// @ts-expect-error a form can't send HEAD
routes.posts.show.form.head(post);
// @ts-expect-error a route without parameters takes only its options
routes.posts.index(1);
// @ts-expect-error the route has no such parameter
routes.archive.index({ day: 1 });
// @ts-expect-error both parameters are required
routes.comments.show({ post });
// @ts-expect-error views aren't exported unless they're asked for
routes.legal;

export const update: UpdatePost = { status: 'published' };
export const cleared: UpdatePost = { published_at: null };
// @ts-expect-error not a status
export const invalid: UpdatePost = { status: 'deleted' };

declare const props: PostsIndexProps;
export const page: Paginator<Post> = props.posts;
export const first: string | undefined = props.posts.data[0]?.published_at ?? undefined;
export const widget: Admin.Widget = { label: 'Latest', post };
// Inside the namespace, `Post` is the namespace's own, and it still holds the one outside.
export const adminPost: Admin.Post = { post, widgets: [widget], by_status: { draft: [post] } };
export const title: string = adminPost.post.title;
";

/// What the routes return when they run. Node runs it as it is, without Node's own types, so
/// `tsc` leaves the `.mts` file alone.
const BEHAVIOR: &str = r"
import assert from 'node:assert/strict';
import { getRouteBase, mergeRouteGroup, queryParams, routes, setRouteBase } from './index.ts';

// A parameter is a value, an object that holds it, a named object, or a tuple.
assert.deepEqual(routes.posts.index(), { url: '/posts', method: 'get' });
assert.deepEqual(routes.posts.show(7), { url: '/posts/7', method: 'get' });
assert.deepEqual(routes.posts.show('7'), { url: '/posts/7', method: 'get' });
assert.deepEqual(routes.posts.show({ post: 7 }), { url: '/posts/7', method: 'get' });
assert.deepEqual(routes.posts.show([7]), { url: '/posts/7', method: 'get' });
assert.deepEqual(routes.posts.show({ id: 7 }), { url: '/posts/7', method: 'get' });
assert.deepEqual(routes.posts.show({ post: { id: 7 } }), { url: '/posts/7', method: 'get' });
assert.equal(routes.posts.show.url('a b/c?d'), '/posts/a%20b%2Fc%3Fd');
assert.equal(routes.comments.show.url({ post: 1, comment: 2 }), '/posts/1/comments/2');
assert.equal(routes.comments.show.url([{ id: 1 }, { id: 2 }]), '/posts/1/comments/2');
assert.equal(routes.admin.users.show.url(3), '/admin/users/3');
assert.equal(routes.home.url(), '/');

// A parameter with its own key reads that key.
assert.equal(routes.tags.show.url('rust'), '/tags/rust');
assert.equal(routes.tags.show.url({ slug: 'rust' }), '/tags/rust');
assert.equal(routes.tags.show.url({ tag: { slug: 'rust' } }), '/tags/rust');

// Each method has a helper, and the first is the route's own.
assert.deepEqual(routes.posts.show.head(7), { url: '/posts/7', method: 'head' });
assert.deepEqual(routes.posts.update(7), { url: '/posts/7', method: 'put' });
assert.deepEqual(routes.posts.update.patch(7), { url: '/posts/7', method: 'patch' });
assert.deepEqual(routes.posts.destroy(7), { url: '/posts/7', method: 'delete' });
assert.deepEqual(routes.posts.update.definition, { methods: ['put', 'patch'], url: '/posts/{post}' });

// A form sends GET or POST, and names any other method in `_method`.
assert.deepEqual(routes.posts.index.form({ query: { q: 'x' } }), { action: '/posts?q=x', method: 'get' });
assert.deepEqual(routes.posts.store.form(), { action: '/posts', method: 'post' });
assert.deepEqual(routes.posts.update.form(7), { action: '/posts/7?_method=PUT', method: 'post' });
assert.deepEqual(routes.posts.update.form.patch(7, { query: { draft: true } }), {
    action: '/posts/7?_method=PATCH&draft=1',
    method: 'post',
});
assert.deepEqual(routes.posts.destroy.form.delete(7), { action: '/posts/7?_method=DELETE', method: 'post' });
assert.equal('head' in routes.posts.show.form, false);

// Trailing optional parameters may be left out, but not skipped.
assert.equal(routes.archive.index.url(), '/archive');
assert.equal(routes.archive.index.url({ year: 2026 }), '/archive/2026');
assert.equal(routes.archive.index.url([2026, 12]), '/archive/2026/12');
assert.equal(routes.archive.index.url(undefined, { query: { page: 2 } }), '/archive?page=2');
assert.throws(() => routes.archive.index.url({ month: 12 }), /parameter .year. is missing, but a parameter after it/);

// A required parameter can't be missing or empty.
const show = routes.posts.show.url as (...args: unknown[]) => string;
assert.throws(() => show(), /parameter .post. is missing/);
assert.throws(() => show(''), /parameter .post. is missing/);
assert.throws(() => show({ post: null }), /parameter .post. is missing/);

// A wildcard keeps its slashes.
assert.equal(routes.files.show.url('docs/2026/a b.pdf'), '/files/docs/2026/a%20b.pdf');

// A route on a domain starts with its host.
assert.equal(routes.tenants.dashboard.url({ account: 'acme', tab: 'billing' }), '//acme.example.com/dashboard/billing');
assert.equal(routes.tenants.dashboard.url(['acme', 'billing']), '//acme.example.com/dashboard/billing');
assert.equal(routes.tenants.home.url('acme'), '//acme.example.com');

// Query values are written as Laravel reads them.
assert.equal(queryParams(), '');
assert.equal(queryParams({ query: {} }), '');
assert.equal(
    queryParams({ query: { page: 2, live: true, off: false, none: null, missing: undefined, q: 'a b&c' } }),
    '?page=2&live=1&off=0&q=a%20b%26c',
);
assert.equal(
    queryParams({ query: { tags: ['a', 'b'], filter: { status: 'open', owner: { id: 1 } } } }),
    '?tags%5B%5D=a&tags%5B%5D=b&filter%5Bstatus%5D=open&filter%5Bowner%5D%5Bid%5D=1',
);

// `mergeQuery` starts from the page's query string, replacing and removing parameters.
(globalThis as { location?: { search: string } }).location = { search: '?page=3&sort=name&tags%5B%5D=a&q=old+value' };
assert.equal(
    routes.posts.index.url({ mergeQuery: { page: 4, sort: null, tags: ['b'] } }),
    '/posts?q=old%20value&page=4&tags%5B%5D=b',
);
assert.equal(routes.posts.index.url({ query: { page: 9 } }), '/posts?page=9');
delete (globalThis as { location?: unknown }).location;
assert.equal(routes.posts.index.url({ mergeQuery: { page: 4 } }), '/posts?page=4');

// A route may share its name with a module of routes.
assert.deepEqual(routes.dashboard(), { url: '/dashboard', method: 'get' });
assert.deepEqual(routes.dashboard.stats(), { url: '/dashboard/stats', method: 'get' });
assert.equal(routes.dashboard.url(), '/dashboard');
const merged = mergeRouteGroup(
    Object.assign(() => 'route', { url: () => 'own' }),
    { url: () => 'group', name: 'a group member', length: 7 },
);
assert.equal(merged(), 'route');
assert.equal(merged.url(), 'own');
assert.equal(merged.name, 'a group member');
assert.equal(merged.length, 7);

// Names that JavaScript reserves are still the routes' names.
assert.equal(routes.posts.delete.url(7), '/posts/7/force');
assert.equal(routes.posts.new.url(), '/posts/new');
assert.equal(routes.settings._default.url(), '/settings');
assert.equal(routes.settings.billing.show.url(), '/settings/billing');
assert.equal(routes.index.ping.url(), '/ping');

// A base is a path that everything is mounted under, or another origin.
setRouteBase('/app/');
assert.equal(getRouteBase(), '/app');
assert.equal(routes.posts.show.url(7, { query: { page: 2 } }), '/app/posts/7?page=2');
assert.equal(routes.home.url(), '/app');
assert.equal(routes.tenants.home.url('acme'), '//acme.example.com/app');
setRouteBase('app');
assert.equal(routes.posts.index.url(), '/app/posts');
setRouteBase('https://api.example.com/v1/');
assert.equal(routes.posts.index.url(), 'https://api.example.com/v1/posts');
assert.equal(routes.home.url(), 'https://api.example.com/v1');
assert.equal(routes.tenants.dashboard.url(['acme', 'billing']), '//acme.example.com/v1/dashboard/billing');
setRouteBase('/');
assert.equal(routes.home.url(), '/');
assert.equal(routes.posts.index.url(), '/posts');

console.log('ok');
";

fn write_checks(dir: &Path) {
    std::fs::write(dir.join("types.check.ts"), TYPES).unwrap();
    std::fs::write(dir.join("behavior.check.mts"), BEHAVIOR).unwrap();
}

#[test]
fn modular_output_type_checks_and_runs() {
    let Some(tools) = TypeScriptTools::find() else {
        return;
    };
    let dir = tempfile::tempdir().unwrap();

    // Node resolves a relative import only with its extension.
    bridge().import_extension(".ts").write_to(dir.path()).unwrap();
    write_checks(dir.path());

    tools.typecheck(dir.path());
    assert_eq!(tools.run(dir.path(), "behavior.check.mts").trim(), "ok");
}

#[test]
fn single_file_output_type_checks_and_runs() {
    let Some(tools) = TypeScriptTools::find() else {
        return;
    };
    let dir = tempfile::tempdir().unwrap();

    bridge().single_file().write_to(dir.path()).unwrap();
    write_checks(dir.path());

    tools.typecheck(dir.path());
    assert_eq!(tools.run(dir.path(), "behavior.check.mts").trim(), "ok");
}

#[test]
fn output_for_a_bundler_type_checks_with_the_dom_and_with_older_settings() {
    let Some(tools) = TypeScriptTools::find() else {
        return;
    };
    let dir = tempfile::tempdir().unwrap();

    // The default output imports without extensions, as Vite resolves them.
    bridge().write_to(dir.path()).unwrap();
    std::fs::write(
        dir.path().join("types.check.ts"),
        TYPES.replace("./index.ts", "./index"),
    )
    .unwrap();

    tools.typecheck(dir.path());
    tools.typecheck_with(
        dir.path(),
        r#""lib": ["ES2020", "DOM", "DOM.Iterable"], "skipLibCheck": false,"#,
    );
}

#[test]
fn route_helpers_are_what_inertia_takes() {
    let Some(tools) = TypeScriptTools::find() else { return };
    let Some(inertia) = tools.package("@inertiajs/core") else {
        return;
    };
    let dir = tempfile::tempdir().unwrap();

    bridge().write_to(dir.path()).unwrap();
    std::fs::write(
        dir.path().join("inertia.check.ts"),
        r"
import type { FormComponentProps, LinkComponentBaseProps, UrlMethodPair } from '@inertiajs/core';
import { routes } from './index';

declare const post: { id: number };

// What `router.visit(..)` and `form.submit(..)` take.
export const pairs: UrlMethodPair[] = [
    routes.posts.show(post),
    routes.posts.store(),
    routes.posts.update(post),
    routes.posts.update.patch(post),
    routes.posts.destroy(post),
];
// `<Link href={..}>`, `<Form action={..}>`, and `<Form {...route.form(..)}>`.
export const href: LinkComponentBaseProps['href'] = routes.posts.show(post);
export const action: FormComponentProps['action'] = routes.posts.update(post);
export const form: Pick<FormComponentProps, 'action' | 'method'> = routes.posts.update.form(post);

// Inertia's own types are in force: it has no HEAD visits.
// @ts-expect-error
export const head: UrlMethodPair = routes.posts.show.head(post);
",
    )
    .unwrap();

    let paths = serde_json::json!({ "@inertiajs/core": [inertia] });
    tools.typecheck_with(
        dir.path(),
        &format!(r#""lib": ["ES2022", "DOM"], "skipLibCheck": true, "paths": {paths},"#),
    );
}

#[test]
fn every_int64_mode_and_readonly_output_type_checks() {
    use laravel_rust_typescript_bridge::Int64Mode;

    let Some(tools) = TypeScriptTools::find() else {
        return;
    };
    for mode in [Int64Mode::Number, Int64Mode::BigInt, Int64Mode::String] {
        let dir = tempfile::tempdir().unwrap();
        bridge()
            .int64_mode(mode)
            .readonly(true)
            .single_file()
            .write_to(dir.path())
            .unwrap();
        tools.typecheck(dir.path());
    }
}
