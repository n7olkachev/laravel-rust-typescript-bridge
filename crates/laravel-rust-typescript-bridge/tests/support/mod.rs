//! What the test files share: an application with routes of every shape, and the TypeScript
//! compiler and Node, which check and run the code the bridge generates.

#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::process::Command;

use laravel::Application;
use laravel::config::Env;
use laravel::routing::{Resource, Router};

/// Handlers that only need to exist: a route is identified by its handler's path.
pub mod handlers {
    pub mod posts {
        pub async fn index() {}
        pub async fn create() {}
        pub async fn store() {}
        pub async fn show() {}
        pub async fn edit() {}
        pub async fn update() {}
        pub async fn destroy() {}
        /// A reserved word in JavaScript.
        pub async fn delete() {}
        /// Another reserved word, and a common handler name.
        pub async fn new() {}
    }

    pub mod comments {
        pub async fn show() {}
    }

    pub mod tags {
        pub async fn show() {}
    }

    pub mod archive {
        pub async fn index() {}
    }

    pub mod files {
        pub async fn show() {}
    }

    pub mod tenants {
        pub async fn home() {}
        pub async fn dashboard() {}
    }

    /// A module that shares its name with the `Dashboard` page's route.
    pub mod dashboard {
        pub async fn stats() {}
    }

    /// A module whose file would be mistaken for its parent's `index.ts`.
    pub mod index {
        pub async fn ping() {}
    }

    pub mod settings {
        /// A module can't export a route as `default`.
        pub async fn default() {}

        pub mod billing {
            pub async fn show() {}
        }
    }

    pub mod admin {
        pub mod users {
            pub async fn index() {}
            pub async fn show() {}
        }
    }
}

/// The path that every handler above starts with.
pub const HANDLERS: &str = concat!(module_path!(), "::handlers::");

pub fn routes(route: &mut Router) {
    use handlers::{admin, archive, comments, dashboard, files, index, posts, settings, tags, tenants};

    route.inertia("/", "Home");
    route.inertia("/dashboard", "Dashboard");
    route.get("/dashboard/stats", dashboard::stats);
    route.view("/terms", "legal.terms");
    route.get("/closure", async || "a closure");

    route.resource(
        "posts",
        Resource::new()
            .index(posts::index)
            .create(posts::create)
            .store(posts::store)
            .show(posts::show)
            .edit(posts::edit)
            .update(posts::update)
            .destroy(posts::destroy),
    );
    route.delete("/posts/{post}/force", posts::delete);
    route.get("/posts/new", posts::new);
    route.get("/posts/{post}/comments/{comment}", comments::show);
    route.get("/tags/{tag:slug}", tags::show);
    route.get("/archive/{year?}/{month?}", archive::index);
    route.get("/files/{*path}", files::show);
    route.get("/ping", index::ping);
    route.get("/settings", settings::default);
    route.get("/settings/billing", settings::billing::show);

    route.domain("{account}.example.com").group(|route| {
        route.get("/", tenants::home);
        route.get("/dashboard/{tab}", tenants::dashboard);
    });

    route.prefix("/admin").group(|route| {
        route.get("/users", admin::users::index);
        route.get("/users/{user}", admin::users::show);
    });

    route.fallback(async || "not found");
}

/// An application with the routes above and a health check.
pub fn app() -> Application {
    app_with(Env::default(), |builder| builder)
}

/// An application with the routes above, the given environment, and anything else `configure` adds.
pub fn app_with(
    env: Env,
    configure: impl FnOnce(laravel::foundation::ApplicationBuilder) -> laravel::foundation::ApplicationBuilder,
) -> Application {
    configure(Application::configure().replace_env(env).with_routing(|routing, _| {
        routing.web(routes).health("/up");
    }))
    .create()
}

/// The TypeScript compiler and a Node that runs TypeScript.
pub struct TypeScriptTools {
    tsc: PathBuf,
}

impl TypeScriptTools {
    /// Find the tools, or return `None` after saying why the test is skipped. With
    /// `TS_BRIDGE_REQUIRE_TS` set, as it is in CI, missing tools fail the test instead.
    pub fn find() -> Option<Self> {
        let tools = find_tsc().filter(|_| node_runs_typescript()).map(|tsc| Self { tsc });
        if tools.is_none() {
            let message = "the generated TypeScript wasn't checked: run `npm install` in the workspace root for \
                           `tsc`, and use Node 22.18 or later";
            assert!(std::env::var_os("TS_BRIDGE_REQUIRE_TS").is_none(), "{message}");
            eprintln!("skipped: {message}");
        }
        tools
    }

    /// Type-check every `.ts` file in `dir` with the strictest settings an application might use,
    /// and without the DOM's types.
    #[track_caller]
    pub fn typecheck(&self, dir: &Path) {
        self.typecheck_with(dir, r#""lib": ["ES2022"], "skipLibCheck": false,"#);
    }

    /// A package of the workspace's `node_modules`, when `npm install` has installed it.
    pub fn package(&self, name: &str) -> Option<PathBuf> {
        let package = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../node_modules")
            .join(name);
        let package = package.canonicalize().ok();
        if package.is_none() {
            let message = format!("`{name}` isn't installed: run `npm install` in the workspace root");
            assert!(std::env::var_os("TS_BRIDGE_REQUIRE_TS").is_none(), "{message}");
            eprintln!("skipped: {message}");
        }
        package
    }

    /// Type-check `dir` with extra compiler options, written as JSON members.
    #[track_caller]
    pub fn typecheck_with(&self, dir: &Path, options: &str) {
        let tsconfig = format!(
            r#"{{
    "compilerOptions": {{
        {options}
        "target": "ES2022",
        "module": "ESNext",
        "moduleResolution": "bundler",
        "allowImportingTsExtensions": true,
        "strict": true,
        "noUnusedLocals": true,
        "noUnusedParameters": true,
        "noUncheckedIndexedAccess": true,
        "exactOptionalPropertyTypes": true,
        "noPropertyAccessFromIndexSignature": true,
        "noImplicitOverride": true,
        "noFallthroughCasesInSwitch": true,
        "verbatimModuleSyntax": true,
        "isolatedModules": true,
        "erasableSyntaxOnly": true,
        "noEmit": true
    }},
    "include": ["**/*.ts"]
}}"#
        );
        std::fs::write(dir.join("tsconfig.json"), tsconfig).unwrap();

        let output = Command::new(&self.tsc)
            .arg("--project")
            .arg(dir.join("tsconfig.json"))
            .arg("--pretty")
            .arg("false")
            .output()
            .expect("tsc runs");
        assert!(
            output.status.success(),
            "the generated TypeScript doesn't type-check:\n{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr),
        );
    }

    /// Run `dir/file` with Node, returning what it printed.
    #[track_caller]
    pub fn run(&self, dir: &Path, file: &str) -> String {
        let output = Command::new("node")
            .arg(file)
            .current_dir(dir)
            .output()
            .expect("node runs");
        assert!(
            output.status.success(),
            "`node {file}` failed:\n{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr),
        );
        String::from_utf8_lossy(&output.stdout).into_owned()
    }
}

fn find_tsc() -> Option<PathBuf> {
    let workspace = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../node_modules/.bin/tsc");
    let candidates = [
        std::env::var_os("TS_BRIDGE_TSC").map(PathBuf::from),
        Some(workspace),
        Some(PathBuf::from("tsc")),
    ];
    candidates.into_iter().flatten().find(|tsc| {
        Command::new(tsc)
            .arg("--version")
            .output()
            .is_ok_and(|output| output.status.success())
    })
}

/// Whether `node` runs a `.ts` file as it is, which Node 22.18 and later do.
fn node_runs_typescript() -> bool {
    let directory = tempfile::tempdir().unwrap();
    std::fs::write(
        directory.path().join("probe.ts"),
        "const probe: number = 1;\nconsole.log(probe);\n",
    )
    .unwrap();
    Command::new("node")
        .arg("probe.ts")
        .current_dir(directory.path())
        .output()
        .is_ok_and(|output| output.status.success())
}
