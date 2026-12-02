//! A running application answers the generated client as the generated types say: the bridge
//! reads the handlers' signatures, Node sends real requests through the generated helpers, and
//! what comes back is compared with the generated declarations.

mod support;

use std::net::{TcpListener, TcpStream};
use std::time::{Duration, Instant};

use laravel::Application;
use laravel::config::Env;
use laravel::http::{Created, NoContent};
use laravel::model::{create, model, update};
use laravel::pagination::Paginator;
use laravel::prelude::*;
use laravel::routing::resource;
use laravel::testing::MakesConsoleRequests;
use laravel::time::Timestamp;
use laravel::validation::Sometimes;
use laravel_rust_typescript_bridge::{Bridge, TypeScript, typed};
use serde::{Deserialize, Serialize};
use support::TypeScriptTools;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, laravel::Enum, TypeScript)]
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
    pub body: String,
    pub status: PostStatus,
    pub published_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[laravel::input(fills = Post)]
#[validate(anyone)]
#[derive(TypeScript)]
pub struct StorePost {
    #[validate(required, max_length(255))]
    pub title: String,
    #[validate(required)]
    pub body: String,
    pub status: PostStatus,
}

#[laravel::input(fills = Post)]
#[validate(anyone)]
#[derive(TypeScript)]
pub struct UpdatePost {
    #[validate(max_length(255))]
    pub title: Sometimes<String>,
    pub status: Sometimes<PostStatus>,
    pub published_at: Sometimes<Option<Timestamp>>,
}

#[laravel::query]
#[derive(TypeScript)]
pub struct PostFilters {
    #[default]
    pub search: String,
    pub status: Option<PostStatus>,
}

/// What a page of the application posts, with its session.
#[laravel::input]
#[validate(anyone)]
#[derive(TypeScript)]
pub struct ContactMessage {
    #[validate(required, email)]
    pub email: String,
    #[validate(required)]
    pub message: String,
}

#[derive(Serialize, TypeScript)]
pub struct Receipt {
    pub received: bool,
    pub from: String,
}

pub mod handlers {
    use super::*;

    pub mod posts {
        use super::*;

        pub async fn index(Query(filters): Query<PostFilters>) -> laravel::Result<Json<Paginator<Post>>> {
            let mut posts = Post::query().filter(Post::title.contains(&filters.search));
            if let Some(status) = filters.status {
                posts = posts.filter(Post::status.eq(status));
            }

            Ok(Json(posts.order_by(Post::id).paginate(2).await?))
        }

        pub async fn show(post: Post) -> Json<Post> {
            Json(post)
        }

        pub async fn store(Valid(input): Valid<StorePost>) -> laravel::Result<Created<Post>> {
            let post = create!(Post { ..input }).await?;

            Ok(Created(post))
        }

        pub async fn update(mut post: Post, Valid(input): Valid<UpdatePost>) -> laravel::Result<Json<Post>> {
            update!(post { ..input }).await?;

            Ok(Json(post))
        }

        pub async fn destroy(post: Post) -> laravel::Result<NoContent> {
            post.delete().await?;

            Ok(NoContent)
        }
    }

    pub mod contact {
        use super::*;

        pub async fn show() -> &'static str {
            "Write to us."
        }

        pub async fn store(Valid(input): Valid<ContactMessage>) -> Json<Receipt> {
            Json(Receipt {
                received: true,
                from: input.email,
            })
        }
    }
}

const HANDLERS: &str = concat!(module_path!(), "::handlers::");

/// Routes with a session, where a request must carry the CSRF token.
#[typed]
fn web(route: &mut Router) {
    use handlers::contact;

    route.get("/contact", contact::show);
    route.post("/contact", contact::store);
}

#[typed]
fn api(route: &mut Router) {
    use handlers::posts;

    resource!(posts::{index, show, store, update, destroy});
}

/// What Node runs against the application. `ORIGIN` is where the application listens.
const CLIENT: &str = r"
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { RouteError, routes, send, setRouteBase } from './index.ts';

const origin = 'ORIGIN';
const { contact, posts } = routes;
const generated = readFileSync(new URL('./index.ts', import.meta.url), 'utf8');

/** The keys that a generated interface declares, and whether each may be absent. */
function declared(name) {
    const body = new RegExp(`export interface ${name}(?:<[^>]+>)? \\{\\n([^}]*)\\}`).exec(generated);
    assert.ok(body, `the interface ${name} is generated`);
    const keys = {};
    for (const line of body[1].split('\n')) {
        const field = /^\s+(\w+)(\??): /.exec(line);
        if (field) {
            keys[field[1]] = field[2] === '?';
        }
    }
    return keys;
}

/** The JSON has every key that the interface requires, and none that the interface lacks. */
function assertShape(value, name) {
    const keys = declared(name);
    for (const key of Object.keys(value)) {
        assert.ok(key in keys, `${name} declares the key ${key}, which the application sent`);
    }
    for (const [key, optional] of Object.entries(keys)) {
        assert.ok(optional || key in value, `the application sent the key ${key}, which ${name} requires`);
    }
}

setRouteBase(origin);

// Create: the input is validated into `StorePost`, and the answer is the `Post`.
const created = await send(posts.store(), { title: 'Hello, Rust', body: 'A first post.', status: 'draft' });
assertShape(created, 'Post');
assert.equal(created.title, 'Hello, Rust');
assert.equal(created.status, 'draft');
assert.equal(created.published_at, null);
assert.equal(typeof created.id, 'number');
assert.match(created.created_at, /^\d{4}-\d{2}-\d{2}T/);
await send(posts.store(), { title: 'Second', body: 'More.', status: 'published' });
await send(posts.store(), { title: 'Third, in Rust', body: 'Even more.', status: 'published' });

// An input that isn't valid is a 422, with each field's messages.
const invalid = await send(posts.store(), { title: '', body: '', status: 'draft' }).catch((error) => error);
assert.ok(invalid instanceof RouteError, String(invalid));
assert.equal(invalid.status, 422);
assert.deepEqual(Object.keys(invalid.errors).sort(), ['body', 'title']);
assert.equal(typeof invalid.errors.title[0], 'string');
// The application takes the statuses that the generated type lists, and no other.
const wrong = await send(posts.store(), { title: 'x', body: 'y', status: 'deleted' }).catch((error) => error);
assert.equal(wrong.status, 422);
assert.deepEqual(Object.keys(wrong.errors), ['status']);

// Read: one post, and a page of them, which is the `Paginator` that the types declare.
assert.deepEqual(await send(posts.show(created)), created);
const page = await send(posts.index());
assertShape(page, 'Paginator');
assertShape(page.links[0], 'PaginationLink');
assertShape(page.data[0], 'Post');
assert.equal(page.total, 3);
assert.equal(page.per_page, 2);
assert.equal(page.data.length, 2);
const second = await send(posts.index({ query: { page: 2 } }));
assert.equal(second.current_page, 2);
assert.equal(second.data.length, 1);

// The query string that a helper writes is the one that `Query<PostFilters>` reads.
const titles = async (query) => (await send(posts.index({ query }))).data.map((post) => post.title);
assert.deepEqual(await titles({ status: 'published' }), ['Second', 'Third, in Rust']);
assert.deepEqual(await titles({ search: 'Rust', status: null }), ['Hello, Rust', 'Third, in Rust']);
assert.deepEqual(await titles({ search: 'Rust', status: 'draft' }), ['Hello, Rust']);

// Update: only what's sent changes, and `null` clears a column.
const renamed = await send(posts.update.patch(created), { title: 'Renamed' });
assert.equal(renamed.title, 'Renamed');
assert.equal(renamed.body, 'A first post.');
const published = await send(posts.update(created), { status: 'published', published_at: '2026-12-01T12:00:00Z' });
assert.equal(published.status, 'published');
assert.equal(new Date(published.published_at).getTime(), Date.UTC(2026, 11, 1, 12));
const cleared = await send(posts.update.patch(created), { published_at: null });
assert.equal(cleared.published_at, null);
assert.equal(cleared.title, 'Renamed');

// Delete: no content is `undefined`, and the post is gone.
assert.equal(await send(posts.destroy(created)), undefined);
const missing = await send(posts.show(created)).catch((error) => error);
assert.equal(missing.status, 404);

// A page's own request carries the session's CSRF token, as Laravel's cookie gives it. This
// `fetch` keeps cookies as a browser does, and the URLs stay the application's own.
setRouteBase('');
const jar = {};
const browser = async (url, init) => {
    const cookies = Object.entries(jar).map(([name, value]) => `${name}=${value}`);
    const response = await fetch(origin + url, { ...init, headers: { ...init.headers, Cookie: cookies.join('; ') } });
    for (const cookie of response.headers.getSetCookie()) {
        const [pair] = cookie.split(';');
        jar[pair.slice(0, pair.indexOf('='))] = pair.slice(pair.indexOf('=') + 1);
    }
    return response;
};
const message = { email: 'taylor@laravel.com', message: 'Hello!' };
// Without the token, the application refuses a request that a page of its own didn't send.
const refused = await send(contact.store(), message, { fetch: browser }).catch((error) => error);
assert.equal(refused.status, 419);
// A page's response sets the cookie, which `send` reads as `document.cookie` has it.
assert.equal(await send(contact.show(), undefined, { fetch: browser }), 'Write to us.');
assert.ok(jar['XSRF-TOKEN'], 'the application set the XSRF-TOKEN cookie');
globalThis.document = { cookie: `XSRF-TOKEN=${jar['XSRF-TOKEN']}` };
const receipt = await send(contact.store(), message, { fetch: browser });
assertShape(receipt, 'Receipt');
assert.deepEqual(receipt, { received: true, from: 'taylor@laravel.com' });

console.log('ok');
";

/// A port that nothing listens on.
fn free_port() -> u16 {
    TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_running_application_answers_as_the_generated_types_say() {
    let Some(tools) = TypeScriptTools::find() else {
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let port = free_port();
    let origin = format!("http://127.0.0.1:{port}");

    let env = Env::from_iter(
        [
            ("APP_ENV", "testing".to_owned()),
            (
                "APP_KEY",
                "base64:AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=".to_owned(),
            ),
            ("APP_URL", origin.clone()),
            ("DB_CONNECTION", "sqlite".to_owned()),
            (
                "DATABASE_URL",
                format!("sqlite://{}?mode=rwc", dir.path().join("database.sqlite").display()),
            ),
            ("SESSION_DRIVER", "cookie".to_owned()),
        ]
        .map(|(key, value)| (key.to_owned(), value)),
    );
    let app = Application::configure()
        .replace_env(env)
        .with_migrations(laravel::db::migrations!("tests/support/migrations"))
        .with_routing(|routing, _| {
            routing.web(web).api(api);
        })
        .create();
    app.command("migrate").await.assert_successful();

    // The client is the code that the bridge generates for the application's own routes.
    Bridge::new()
        .discover_crate(env!("CARGO_CRATE_NAME"))
        .routes_from_app(&app)
        .strip_handler_prefix(HANDLERS)
        .single_file()
        .write_to(dir.path())
        .unwrap();
    std::fs::write(dir.path().join("client.mts"), CLIENT.replace("ORIGIN", &origin)).unwrap();

    let server = tokio::spawn(app.serve(("127.0.0.1", port)));
    let started = Instant::now();
    while TcpStream::connect(("127.0.0.1", port)).is_err() {
        assert!(!server.is_finished(), "the application stopped: {:?}", server.await);
        assert!(
            started.elapsed() < Duration::from_secs(20),
            "the application didn't start"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }

    let client = dir.path().to_path_buf();
    let output = tokio::task::spawn_blocking(move || tools.run(&client, "client.mts"))
        .await
        .unwrap();
    server.abort();

    assert_eq!(output.trim(), "ok");
}
