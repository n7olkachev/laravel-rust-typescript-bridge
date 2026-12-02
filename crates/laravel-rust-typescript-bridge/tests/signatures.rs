//! What a handler takes and answers with is read from its signature, for the routes that a
//! `#[typed]` function registers.

mod support;

// The bridge under another name, as a dependency that was renamed has.
extern crate laravel_rust_typescript_bridge as renamed_bridge;

use laravel::Application;
use laravel::config::Env;
use laravel::http::{Created, IntoResponse, Method, NoContent};
use laravel::inertia::{self, Page, props};
use laravel::model::model;
use laravel::pagination::Paginator;
use laravel::prelude::*;
use laravel::routing::{Resource, resource};
use laravel::testing::MakesConsoleRequests;
use laravel::time::Timestamp;
use laravel::validation::{Sometimes, ValidRequest};
use laravel_rust_typescript_bridge::ir::{FieldDef, RouteDef, RouteResponse, RouteSignature, TypeDef, TypeRef};
use laravel_rust_typescript_bridge::{
    Bridge, HandlerSignature, TypeScript, TypeScriptBridgeConfig, TypeScriptBridgeServiceProvider, parse_route, typed,
};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, laravel::Enum, TypeScript)]
#[serde(rename_all = "snake_case")]
pub enum PostStatus {
    Draft,
    Published,
}

#[model]
#[derive(TypeScript)]
pub struct Post {
    pub id: i64,
    pub title: String,
    pub status: PostStatus,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[laravel::input(fills = Post)]
#[validate(anyone)]
#[derive(TypeScript)]
pub struct StorePost {
    #[validate(required)]
    pub title: String,
    pub status: PostStatus,
}

#[laravel::input(fills = Post)]
#[validate(anyone)]
#[derive(TypeScript)]
pub struct UpdatePost {
    pub title: Sometimes<String>,
    pub status: Sometimes<PostStatus>,
}

#[laravel::query]
#[derive(TypeScript)]
pub struct PostFilters {
    #[default]
    pub search: String,
    pub status: Option<PostStatus>,
}

/// A response of the application's own, with a parameter.
#[derive(Serialize, TypeScript)]
pub struct Envelope<T> {
    pub data: T,
    pub took_ms: u32,
}

/// An input that the bridge has no TypeScript for.
#[laravel::input]
#[validate(anyone)]
pub struct Untyped {
    pub note: String,
}

pub mod handlers {
    use super::*;

    pub mod posts {
        use super::*;

        pub async fn index(Query(_filters): Query<PostFilters>) -> laravel::Result<Json<Paginator<Post>>> {
            unimplemented!()
        }

        pub async fn store(Valid(_input): Valid<StorePost>) -> laravel::Result<Created<Post>> {
            unimplemented!()
        }

        pub async fn show(post: Post) -> Json<Post> {
            Json(post)
        }

        pub async fn update(_post: Post, _input: ValidRequest<UpdatePost>) -> laravel::Result<Json<Post>> {
            unimplemented!()
        }

        pub async fn destroy(_post: Post) -> laravel::Result<NoContent> {
            Ok(NoContent)
        }
    }

    /// A module with only some of a resource's actions.
    pub mod comments {
        use super::*;

        pub async fn index(_post: Post) -> Json<Vec<String>> {
            Json(Vec::new())
        }

        pub async fn store(_post: Post, Json(_body): Json<Vec<String>>) -> StatusCode {
            StatusCode::ACCEPTED
        }

        /// Not an action, so `resource!` leaves it alone.
        pub async fn export() -> &'static str {
            "id,body"
        }
    }

    pub mod pages {
        use super::*;

        pub async fn show(post: Post) -> Page {
            inertia::render("Posts/Show", props! { post })
        }

        pub async fn publish(_post: Post, _request: Request) -> laravel::Result<Redirect> {
            Ok(Redirect::back())
        }

        /// What it returns is in its body alone.
        pub async fn opaque(post: Post) -> impl IntoResponse {
            Json(Envelope {
                data: vec![post],
                took_ms: 3,
            })
        }

        pub async fn accepted(post: Post) -> (StatusCode, Json<Option<Post>>) {
            (StatusCode::ACCEPTED, Json(Some(post)))
        }

        pub async fn raw() -> Response {
            "raw".into_response()
        }

        pub async fn untyped(Valid(_input): Valid<Untyped>) -> Json<serde_json::Value> {
            Json(serde_json::Value::Null)
        }
    }

    pub mod elsewhere {
        /// Registered outside the `#[typed]` function, and passed through `typed` there.
        pub async fn wrapped() -> String {
            String::new()
        }

        /// Registered outside the `#[typed]` function.
        pub async fn plain() -> String {
            String::new()
        }

        /// A handler with a parameter of its own, which its route names.
        pub async fn defaults<T: Default + serde::Serialize>() -> laravel::http::Json<Vec<T>> {
            laravel::http::Json(vec![T::default()])
        }
    }
}

pub const HANDLERS: &str = concat!(module_path!(), "::handlers::");

#[typed]
fn routes(route: &mut Router) {
    use handlers::{comments, pages, posts};

    // Handlers by name, a closure, and a page without a handler.
    route.get("/posts", posts::index);
    route.post("/posts", posts::store).without_middleware::<Middleware>();
    route.get("/health", async || "ok");
    route.inertia("/", "Home");

    // A resource that lists its handlers, and one built by hand.
    resource!(posts::{show, update, destroy});
    route.resource("pages", Resource::new().show(pages::show));

    // A group, and a resource whose module has some of the actions.
    route.prefix("/posts/{post}").group(|route| {
        resource!(comments).shallow();
        route.get("/comments/export", comments::export);
        route.post("/publish", pages::publish);
        route.get("/opaque", pages::opaque);
        route.get("/accepted", pages::accepted);
    });
    route.on(&[Method::GET, Method::POST], "/raw", pages::raw);
    route.post("/untyped", pages::untyped);

    // Not handlers, though each is passed by name to a method that could register one. None is
    // recorded, and each is passed on as it was.
    let mut registry = Registry::default();
    let position = 1;
    let label = String::from("a label");
    assert_eq!([10, 20].get(position), Some(&20));
    registry.store(label);
    registry.store(Middleware);
    registry.update(double);
    assert_eq!(registry.stored, 2);
    assert_eq!(registry.total, 4);
}

struct Middleware;

/// Has methods with the names of a router's and a resource's, which take anything.
#[derive(Default)]
struct Registry {
    stored: usize,
    total: u8,
}

impl Registry {
    fn store<T>(&mut self, _value: T) {
        self.stored += 1;
    }

    fn update(&mut self, change: fn(u8) -> u8) {
        self.total = change(2);
    }
}

fn double(number: u8) -> u8 {
    number * 2
}

fn other_routes(route: &mut Router) {
    route.get("/wrapped", typed(handlers::elsewhere::wrapped));
    route.get("/plain", handlers::elsewhere::plain);
    renamed_routes(route);
}

/// The attribute is told where the bridge is, when it isn't under its own name.
#[typed(crate = "::renamed_bridge")]
fn renamed_routes(route: &mut Router) {
    route.get("/defaults", handlers::elsewhere::defaults::<u8>);
}

fn app() -> Application {
    Application::configure()
        .replace_env(Env::default())
        .with_routing(|routing, _| {
            routing.web(routes).api(other_routes);
        })
        .create()
}

fn bridge() -> Bridge {
    Bridge::new()
        .discover_crate(env!("CARGO_CRATE_NAME"))
        .routes_from_app(&app())
        .strip_handler_prefix(HANDLERS)
}

fn route(name: &str) -> RouteDef {
    let handler = format!("{HANDLERS}{name}");
    bridge()
        .manifest()
        .routes
        .into_iter()
        .find(|route| route.handler == handler)
        .unwrap_or_else(|| panic!("no route is handled by `{handler}`"))
}

fn signature(name: &str) -> RouteSignature {
    route(name)
        .signature
        .unwrap_or_else(|| panic!("the signature of `{name}` wasn't read"))
}

fn named(name: &str) -> TypeRef {
    TypeRef::named(name, vec![])
}

fn json(ty: TypeRef) -> RouteResponse {
    RouteResponse::Json { ty }
}

#[test]
fn a_signature_is_the_names_of_its_types() {
    let signature = HandlerSignature::of(&handlers::posts::update);

    assert_eq!(signature.handler, format!("{HANDLERS}posts::update"));
    assert_eq!(signature.arguments.len(), 2);
    assert!(signature.arguments[0].ends_with("::Post"), "{:?}", signature.arguments);
    assert!(
        signature.arguments[1].contains("ValidRequest<"),
        "{:?}",
        signature.arguments
    );
    assert!(
        signature.output.starts_with("core::result::Result<"),
        "{}",
        signature.output
    );
}

#[test]
fn a_handler_takes_its_input_and_its_query_and_answers_with_json() {
    assert_eq!(
        signature("posts::index"),
        RouteSignature {
            input: None,
            query: Some(named("PostFilters")),
            response: json(TypeRef::named("Paginator", vec![named("Post")])),
        },
    );
    assert_eq!(
        signature("posts::store"),
        RouteSignature {
            input: Some(named("StorePost")),
            query: None,
            response: json(named("Post")),
        },
    );
    assert_eq!(
        signature("posts::show"),
        RouteSignature {
            input: None,
            query: None,
            response: json(named("Post")),
        },
    );
    // A `ValidRequest<T>` is an input too.
    assert_eq!(signature("posts::update").input, Some(named("UpdatePost")));
    // A `Json<T>` argument is the request's body.
    assert_eq!(
        signature("comments::store").input,
        Some(TypeRef::array(TypeRef::string()))
    );
}

#[test]
fn a_response_is_what_the_handler_returns() {
    assert_eq!(signature("posts::destroy").response, RouteResponse::Empty);
    assert_eq!(signature("comments::store").response, RouteResponse::Empty);
    assert_eq!(signature("comments::export").response, RouteResponse::Text);
    assert_eq!(signature("pages::show").response, RouteResponse::Page);
    assert_eq!(signature("pages::publish").response, RouteResponse::Redirect);
    assert_eq!(signature("pages::raw").response, RouteResponse::Unknown);
    // The body comes after the status.
    assert_eq!(
        signature("pages::accepted").response,
        json(TypeRef::nullable(named("Post")))
    );
    // `impl IntoResponse` is the type that the handler really returns.
    assert_eq!(
        signature("pages::opaque").response,
        json(TypeRef::named("Envelope", vec![TypeRef::array(named("Post"))])),
    );
    // A type without TypeScript is `unknown`, and the route still says that it takes input.
    assert_eq!(
        signature("pages::untyped"),
        RouteSignature {
            input: Some(TypeRef::unknown()),
            query: None,
            response: json(TypeRef::unknown()),
        },
    );
}

#[test]
fn only_the_handlers_that_are_typed_have_signatures() {
    assert_eq!(signature("elsewhere::wrapped").response, RouteResponse::Text);
    assert_eq!(route("elsewhere::plain").signature, None);
    // A handler with a parameter is the handler that its route names.
    assert_eq!(
        signature("elsewhere::defaults<u8>").response,
        json(TypeRef::array(TypeRef::number()))
    );

    // A resource's routes are typed for the actions that its module has.
    assert_eq!(
        signature("comments::index").response,
        json(TypeRef::array(TypeRef::string()))
    );
    let manifest = bridge().manifest();
    let comments: Vec<&str> = manifest
        .routes
        .iter()
        .filter(|route| route.handler.contains("::comments::"))
        .map(|route| route.uri.as_str())
        .collect();
    assert_eq!(
        comments,
        [
            "/posts/{post}/comments/export",
            "/posts/{post}/comments",
            "/posts/{post}/comments"
        ],
    );
}

/// The types that the routes' helpers carry, and the mistakes that they catch.
const TYPES: &str = r"
import { routes, send } from './index.ts';
import type {
    Envelope,
    Paginator,
    Post,
    PostFilters,
    QueryParams,
    RouteDefinition,
    RouteInput,
    RouteOutput,
    RouteQuery,
    StorePost,
    UpdatePost,
} from './index.ts';

type Same<A, B> = (<T>() => T extends A ? 1 : 2) extends <T>() => T extends B ? 1 : 2 ? true : false;

const { comments, elsewhere, pages, posts } = routes;

export const types: [
    // What a route takes and answers with is what its handler does.
    Same<RouteInput<typeof posts.store>, StorePost>,
    Same<RouteOutput<typeof posts.store>, Post>,
    Same<RouteInput<typeof posts.update>, UpdatePost>,
    Same<RouteQuery<typeof posts.index>, PostFilters>,
    Same<RouteOutput<typeof posts.index>, Paginator<Post>>,
    Same<RouteOutput<typeof posts.show>, Post>,
    Same<RouteOutput<typeof posts.destroy>, void>,
    Same<RouteInput<typeof comments.store>, string[]>,
    Same<RouteOutput<typeof comments.index>, string[]>,
    Same<RouteOutput<typeof comments.export>, string>,
    Same<RouteOutput<typeof pages.accepted>, Post | null>,
    Same<RouteOutput<typeof pages.opaque>, Envelope<Post[]>>,
    Same<RouteOutput<typeof elsewhere.wrapped>, string>,
    // What a helper returns carries the same types.
    Same<RouteOutput<ReturnType<typeof posts.show>>, Post>,
    Same<RouteInput<ReturnType<typeof posts.update.patch>>, UpdatePost>,
    // A route that doesn't say takes and answers with anything.
    Same<RouteInput<typeof posts.show>, unknown>,
    Same<RouteOutput<typeof pages.show>, unknown>,
    Same<RouteOutput<typeof pages.untyped>, unknown>,
    Same<RouteOutput<typeof elsewhere.plain>, unknown>,
    Same<RouteQuery<typeof elsewhere.plain>, QueryParams>,
] = [
    true, true, true, true, true, true, true, true, true, true,
    true, true, true, true, true, true, true, true, true, true,
];

// The query string that a handler reads is typed, and other parameters may ride along.
declare const filters: PostFilters;
posts.index({ query: { search: 'rust', status: 'draft' } });
posts.index({ query: filters });
posts.index({ query: { ...filters, page: 2 } });
posts.index.head({ mergeQuery: { status: null, page: 3 } });
posts.index.form({ query: { status: 'published' } });
posts.index.url({ query: { search: 'rust' } });
// @ts-expect-error not a status
posts.index({ query: { status: 'deleted' } });
// @ts-expect-error a search is a string
posts.index.url({ mergeQuery: { search: 1 } });
// A route whose handler reads no query string takes any.
posts.show(1, { query: { anything: [1, 2] } });

// A helper still returns a URL and a method.
export const definition: RouteDefinition<'post'> = posts.store();
export const loose: RouteDefinition = posts.update(1);

export async function calls(post: Post): Promise<void> {
    const page: Paginator<Post> = await send(posts.index({ query: { status: 'draft' } }));
    const shown: Post = await send(posts.show(post));
    const created: Post = await send(posts.store(), { title: 'Hello', status: 'draft' });
    const updated: Post = await send(posts.update.patch(post), { title: 'Renamed' }, { headers: { 'X-Trace': '1' } });
    const nothing: void = await send(posts.destroy(post));
    const text: string = await send(comments.export(post));
    const anything: unknown = await send(elsewhere.plain(), { whatever: true }, { signal: null });
    // @ts-expect-error the route takes an input
    await send(posts.store());
    // @ts-expect-error the input has no status
    await send(posts.store(), { title: 'Hello' });
    // @ts-expect-error not what the route answers with
    const wrong: Paginator<Post> = await send(posts.show(post));
    void [page, shown, created, updated, nothing, text, anything, wrong];
}
";

/// What `send` sends and returns, against a server. Node runs it as it is, so `tsc` leaves the
/// `.mts` file alone.
const BEHAVIOR: &str = r"
import assert from 'node:assert/strict';
import { createServer } from 'node:http';
import { RouteError, routes, send, setRouteBase } from './index.ts';

const { comments, pages, posts } = routes;

// A server that answers as the application's handlers would, and keeps what it was sent.
let last;
const server = createServer((request, response) => {
    const chunks = [];
    request.on('data', (chunk) => chunks.push(chunk));
    request.on('end', () => {
        const body = Buffer.concat(chunks).toString();
        const path = request.url.split('?')[0];
        last = { method: request.method, url: request.url, headers: request.headers, body };

        if (request.method === 'DELETE') {
            response.writeHead(204).end();
        } else if (path.endsWith('/export')) {
            response.writeHead(200, { 'Content-Type': 'text/plain; charset=utf-8' }).end('id,body');
        } else if (path === '/untyped') {
            const errors = { note: ['The note field is required.'] };
            response
                .writeHead(422, { 'Content-Type': 'application/json' })
                .end(JSON.stringify({ message: 'The note field is required.', errors }));
        } else if (path === '/raw') {
            response.writeHead(503, { 'Content-Type': 'text/plain' }).end('Unavailable');
        } else {
            response
                .writeHead(request.method === 'POST' ? 201 : 200, { 'Content-Type': 'application/json' })
                .end(JSON.stringify({ id: 7, title: 'Hello' }));
        }
    });
});
await new Promise((resolve) => server.listen(0, '127.0.0.1', resolve));
setRouteBase(`http://127.0.0.1:${server.address().port}`);

try {
    // JSON comes back parsed, and the request asks for it.
    assert.deepEqual(await send(posts.show(7)), { id: 7, title: 'Hello' });
    assert.equal(last.method, 'GET');
    assert.equal(last.url, '/posts/7');
    assert.equal(last.headers.accept, 'application/json');
    assert.equal(last.headers['x-requested-with'], 'XMLHttpRequest');
    assert.equal(last.body, '');

    // An input is sent as JSON.
    assert.deepEqual(await send(posts.store(), { title: 'Hello', status: 'draft' }), { id: 7, title: 'Hello' });
    assert.equal(last.method, 'POST');
    assert.equal(last.headers['content-type'], 'application/json');
    assert.deepEqual(JSON.parse(last.body), { title: 'Hello', status: 'draft' });
    await send(posts.update.patch(7), { title: 'Renamed' }, { headers: { 'X-Trace': 'abc', Accept: 'text/json' } });
    assert.equal(last.method, 'PATCH');
    assert.equal(last.headers['x-trace'], 'abc');
    assert.equal(last.headers.accept, 'text/json');

    // An input that holds a file is sent as form data, as an HTML form would send it.
    await send(posts.store(), {
        title: 'With a cover',
        featured: true,
        cover: new Blob(['an image']),
        tags: ['a', 'b'],
        meta: { draft: null, since: new Date(Date.UTC(2026, 11, 1)), views: 3 },
    });
    assert.match(last.headers['content-type'], /^multipart\/form-data; boundary=/);
    assert.match(last.body, /name=.title.\r\n\r\nWith a cover\r\n/);
    assert.match(last.body, /name=.featured.\r\n\r\n1\r\n/);
    assert.match(last.body, /name=.cover.; filename=.blob.\r\n[^\r]+\r\n\r\nan image\r\n/);
    assert.match(last.body, /name=.tags\[0\].\r\n\r\na\r\n/);
    assert.match(last.body, /name=.tags\[1\].\r\n\r\nb\r\n/);
    assert.match(last.body, /name=.meta\[draft\].\r\n\r\n\r\n/);
    assert.match(last.body, /name=.meta\[since\].\r\n\r\n2026-12-01T00:00:00.000Z\r\n/);
    assert.match(last.body, /name=.meta\[views\].\r\n\r\n3\r\n/);

    // A GET request's input goes in its query string, after the route's own.
    await send(posts.index({ query: { status: 'draft' } }), { search: 'a b' });
    assert.equal(last.url, '/posts?status=draft&search=a%20b');
    assert.equal(last.body, '');
    await send(posts.index(), { search: 'rust' });
    assert.equal(last.url, '/posts?search=rust');

    // No content is `undefined`, and text is a string.
    assert.equal(await send(posts.destroy(7)), undefined);
    assert.equal(last.method, 'DELETE');
    assert.equal(await send(comments.export(7)), 'id,body');

    // A response that isn't successful is thrown, with its status and its body.
    const invalid = await send(pages.untyped(), {}).catch((error) => error);
    assert.ok(invalid instanceof RouteError);
    assert.equal(invalid.status, 422);
    assert.equal(invalid.message, 'The request failed with the status 422.');
    assert.deepEqual(invalid.errors, { note: ['The note field is required.'] });
    assert.equal(invalid.data.message, 'The note field is required.');
    const unavailable = await send(pages.raw.post()).catch((error) => error);
    assert.equal(unavailable.status, 503);
    assert.equal(unavailable.data, 'Unavailable');
    assert.deepEqual(unavailable.errors, {});
} finally {
    server.close();
}

// With another `fetch`, `send` passes the rest of its options on.
setRouteBase('');
const sent = [];
const fake = async (url, init) => {
    sent.push({ url, init });
    return new Response('', { status: 200 });
};
const signal = new AbortController().signal;
assert.equal(await send(posts.show(7), undefined, { fetch: fake, signal, credentials: 'include' }), undefined);
assert.equal(sent[0].url, '/posts/7');
assert.equal(sent[0].init.method, 'GET');
assert.equal(sent[0].init.signal, signal);
assert.equal(sent[0].init.credentials, 'include');
assert.equal('body' in sent[0].init, false);
assert.equal('fetch' in sent[0].init, false);

// The application's own requests carry the token of Laravel's cookie, and others don't.
globalThis.document = { cookie: 'theme=dark; XSRF-TOKEN=abc%3D%3D; other=1' };
await send(posts.store(), { title: 'Hello', status: 'draft' }, { fetch: fake });
assert.equal(sent[1].init.headers['X-XSRF-TOKEN'], 'abc==');
setRouteBase('https://api.example.com');
await send(posts.store(), { title: 'Hello', status: 'draft' }, { fetch: fake });
assert.equal(sent[2].url, 'https://api.example.com/posts');
assert.equal('X-XSRF-TOKEN' in sent[2].init.headers, false);

console.log('ok');
";

fn write_checks(dir: &std::path::Path) {
    std::fs::write(dir.join("types.check.ts"), TYPES).unwrap();
    std::fs::write(dir.join("behavior.check.mts"), BEHAVIOR).unwrap();
}

#[test]
fn modular_output_carries_the_types_and_sends_requests() {
    let Some(tools) = support::TypeScriptTools::find() else {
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
fn single_file_output_carries_the_types_and_sends_requests() {
    let Some(tools) = support::TypeScriptTools::find() else {
        return;
    };
    let dir = tempfile::tempdir().unwrap();

    bridge().single_file().write_to(dir.path()).unwrap();
    write_checks(dir.path());

    tools.typecheck(dir.path());
    assert_eq!(tools.run(dir.path(), "behavior.check.mts").trim(), "ok");
}

#[test]
fn route_types_can_be_left_out_and_go_with_the_types() {
    let typed = bridge().generate().unwrap();
    assert!(
        typed
            .get("routes/posts.ts")
            .unwrap()
            .contains("defineRoute<never, ['post'], { input: StorePost; output: Post }>("),
    );
    // `Paginator` is declared for the route that answers with it.
    assert!(
        typed
            .get("types.ts")
            .unwrap()
            .contains("export interface Paginator<T> {")
    );

    for bridge in [bridge().route_types(false), bridge().include_types(false)] {
        assert!(bridge.manifest().routes.iter().all(|route| route.signature.is_none()));
        let files = bridge.generate().unwrap();
        let posts = files.get("routes/posts.ts").unwrap();
        assert!(
            posts.contains("defineRoute<never, ['post']>(['post'], '/posts', null, []);"),
            "{posts}"
        );
        assert!(
            !posts.contains("'../types'") && !posts.contains("Answers with"),
            "{posts}"
        );
        assert!(files.get("types.ts").is_none_or(|types| !types.contains("Paginator")));
    }
}

#[test]
fn a_signature_is_data_in_the_manifest() {
    let store = serde_json::to_value(route("posts::store")).unwrap();
    assert_eq!(
        store["signature"],
        serde_json::json!({
            "input": { "kind": "named", "name": "StorePost" },
            "response": { "kind": "json", "ty": { "kind": "named", "name": "Post" } },
        }),
    );
    let destroy = serde_json::to_value(route("posts::destroy")).unwrap();
    assert_eq!(
        destroy["signature"],
        serde_json::json!({ "response": { "kind": "empty" } })
    );
    assert_eq!(
        serde_json::to_value(route("elsewhere::plain"))
            .unwrap()
            .get("signature"),
        None
    );
}

/// A signature may also be given as data, with types that are declared anywhere.
#[test]
fn a_route_imports_the_types_it_names() {
    let mut widget = TypeDef::interface("Widget", vec![FieldDef::new("label", TypeRef::string())]);
    widget.namespace = Some("Admin".to_owned());
    // A type with the name of the route's own helper.
    let receipt = TypeDef::interface("store", vec![FieldDef::new("id", TypeRef::number())]);
    let long = TypeDef::interface(
        "AVeryLongNameForTheFiltersOfTheWidgetsThatTheStoreSells",
        vec![FieldDef::new("search", TypeRef::string()).optional(true)],
    );

    let mut store = parse_route(
        &["POST".to_owned()],
        "/widgets",
        None,
        "app::http::handlers::widgets::store",
        &[],
    );
    store.signature = Some(RouteSignature {
        input: Some(TypeRef::named_in("Widget", Some("Admin".to_owned()), vec![])),
        query: Some(TypeRef::named(long.name.clone(), vec![])),
        response: RouteResponse::Json {
            ty: TypeRef::array(TypeRef::named("store", vec![])),
        },
    });

    let bridge = Bridge::new()
        .register_def(widget)
        .register_def(receipt)
        .register_def(long)
        .routes([store]);
    let files = bridge.generate().unwrap();
    let widgets = files.get("routes/widgets.ts").unwrap();

    let expected = "import { defineRoute } from '../runtime';
import type { AVeryLongNameForTheFiltersOfTheWidgetsThatTheStoreSells, Admin, store as store$type } from '../types';

/**
 * `POST /widgets`
 *
 * Takes `Admin.Widget`.
 * Reads `AVeryLongNameForTheFiltersOfTheWidgetsThatTheStoreSells` from the query string.
 * Answers with `store$type[]`.
 *
 * @see app::http::handlers::widgets::store
 */
const store = /* @__PURE__ */ defineRoute<
    never,
    ['post'],
    { input: Admin.Widget; query: AVeryLongNameForTheFiltersOfTheWidgetsThatTheStoreSells; output: store$type[] }
>(
    ['post'],
    '/widgets',
    null,
    [],
);
";
    assert!(widgets.contains(expected), "{widgets}");

    // In one file, the types are beside the routes, and nothing is imported.
    let single = bridge.single_file().generate().unwrap();
    let index = single.get("index.ts").unwrap();
    assert!(index.contains(
        "    { input: Admin.Widget; query: AVeryLongNameForTheFiltersOfTheWidgetsThatTheStoreSells; output: store[] }\n"
    ));

    if let Some(tools) = support::TypeScriptTools::find() {
        for files in [files, single] {
            let dir = tempfile::tempdir().unwrap();
            for (path, contents) in files.files() {
                std::fs::create_dir_all(dir.path().join(path).parent().unwrap()).unwrap();
                std::fs::write(dir.path().join(path), contents).unwrap();
            }
            tools.typecheck(dir.path());
        }
    }
}

/// An application with the bridge's provider and the routes above.
fn configured(env: &[(&str, &str)]) -> Application {
    let env = Env::from_iter(env.iter().map(|(key, value)| ((*key).to_owned(), (*value).to_owned())));
    Application::configure()
        .replace_env(env)
        .with_providers(|providers| {
            providers.add(TypeScriptBridgeServiceProvider);
        })
        .with_config(|config, _| {
            let bridge = config.section_mut::<TypeScriptBridgeConfig>();
            bridge.crates = vec![env!("CARGO_CRATE_NAME").to_owned()];
            bridge.strip_handler_prefixes.push(HANDLERS.to_owned());
        })
        .with_routing(|routing, _| {
            routing.web(routes).api(other_routes);
        })
        .create()
}

#[tokio::test]
async fn the_command_writes_the_routes_types_and_says_which_types_have_none() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().to_str().unwrap();

    let written = configured(&[("TS_BRIDGE_OUT", out)]).command("ts:generate").await;
    written
        .assert_successful()
        .assert_error_output_contains("have no TypeScript")
        .assert_output_contains("  ? signatures::Untyped");
    let posts = std::fs::read_to_string(dir.path().join("routes/posts.ts")).unwrap();
    assert!(
        posts.contains("{ query: PostFilters; output: Paginator<Post> }"),
        "{posts}"
    );

    // The environment turns the routes' types off.
    let plain = configured(&[("TS_BRIDGE_OUT", out), ("TS_BRIDGE_ROUTE_TYPES", "false")])
        .command("ts:generate")
        .await;
    plain.assert_successful().assert_output_contains("+ routes/posts.ts");
    assert!(!plain.error_output().contains("have no TypeScript"));
    let posts = std::fs::read_to_string(dir.path().join("routes/posts.ts")).unwrap();
    assert!(!posts.contains("PostFilters"), "{posts}");
}

#[test]
fn a_helper_that_carries_types_is_still_what_inertia_takes() {
    let Some(tools) = support::TypeScriptTools::find() else {
        return;
    };
    let Some(inertia) = tools.package("@inertiajs/core") else {
        return;
    };
    let dir = tempfile::tempdir().unwrap();

    bridge().write_to(dir.path()).unwrap();
    std::fs::write(
        dir.path().join("inertia.check.ts"),
        r"
import type {
    FormComponentProps,
    FormDataType,
    LinkComponentBaseProps,
    UrlMethodPair,
    UseHttpSubmitArguments,
} from '@inertiajs/core';
import { routes } from './index';
import type { Post, RouteInput, RouteOutput, StorePost, UpdatePost } from './index';

const { posts } = routes;
declare const post: Post;

// What `router.visit(..)` and `form.submit(..)` take.
export const pairs: UrlMethodPair[] = [
    posts.index({ query: { status: 'draft' } }),
    posts.store(),
    posts.update.patch(post),
    posts.destroy(post),
];
export const href: LinkComponentBaseProps['href'] = posts.show(post);
export const action: FormComponentProps['action'] = posts.update(post);

// A route's types are the ones that Inertia's `useForm` and `useHttp` are given: a form's
// data, as `useForm<TForm extends FormDataType<TForm>>` takes it, and a response.
declare function useForm<TForm extends FormDataType<TForm>>(data: TForm): TForm;
type Store = typeof posts.store;
export const form: StorePost = useForm<RouteInput<Store>>({ title: 'Hello', status: 'draft' });
export const edit: UpdatePost = useForm<RouteInput<typeof posts.update>>({ title: post.title });
// @ts-expect-error the form has no status
useForm<RouteInput<Store>>({ title: 'Hello' });
export const submit: UseHttpSubmitArguments<RouteOutput<Store>, RouteInput<Store>> = [
    posts.store(),
    { onSuccess: (created) => created.title.toUpperCase() },
];
",
    )
    .unwrap();

    let paths = serde_json::json!({ "@inertiajs/core": [inertia] });
    tools.typecheck_with(
        dir.path(),
        &format!(r#""lib": ["ES2022", "DOM"], "skipLibCheck": true, "paths": {paths},"#),
    );
}
