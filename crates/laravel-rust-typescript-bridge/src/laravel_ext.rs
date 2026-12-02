//! The bridge as a Laravel package: its configuration, its service provider, the `ts:generate`
//! command, and the hook that lets other packages contribute their own types and routes.

use std::path::PathBuf;

use laravel::Application;
use laravel::config::{Config, Env, Section};
use laravel::console::{Console, clap};
use laravel::container::Registrar;
use laravel::foundation::ServiceProvider;

use crate::bridge::{Bridge, BridgeError, OutputLayout, WriteReport};
use crate::emit_types::Int64Mode;
use crate::routes::RouteFilter;

/// What a package adds to an application's generated TypeScript: its own types, and how its
/// routes are named.
///
/// A package registers one with [`contribute!`](crate::contribute). An application opts in by
/// naming the package in [`TypeScriptBridgeConfig::packages`].
#[derive(Debug)]
pub struct BridgeContribution {
    /// The package's crate name, as Rust spells it, such as `laravel_rust_admin`.
    pub package: &'static str,
    /// Adds the package's types and route conventions to a bridge.
    pub configure: fn(Bridge) -> Bridge,
}

inventory::collect!(BridgeContribution);

/// Apply the contributions of the named packages to a bridge, or of every package for `None`.
pub fn apply_contributions(mut bridge: Bridge, packages: Option<&[String]>) -> Bridge {
    let mut contributions: Vec<&BridgeContribution> = inventory::iter::<BridgeContribution>.into_iter().collect();
    contributions.sort_unstable_by_key(|contribution| contribution.package);
    for contribution in contributions {
        if packages.is_none_or(|packages| packages.iter().any(|name| name == contribution.package)) {
            bridge = (contribution.configure)(bridge);
        }
    }
    bridge
}

/// The bridge's configuration, which `ts:generate` reads.
///
/// Set it from the environment, or in `src/app.rs`:
///
/// ```no_run
/// use laravel::Application;
/// use laravel_rust_typescript_bridge::{TypeScriptBridgeConfig, TypeScriptBridgeServiceProvider};
///
/// Application::configure()
///     .with_providers(|providers| {
///         providers.add(TypeScriptBridgeServiceProvider);
///     })
///     .with_config(|config, _| {
///         let bridge = config.section_mut::<TypeScriptBridgeConfig>();
///         bridge.out = "resources/js/api".to_owned();
///         bridge.packages.push("laravel_rust_admin".to_owned());
///     });
/// ```
#[derive(Debug, Clone, Section)]
pub struct TypeScriptBridgeConfig {
    /// The directory the TypeScript is written to. A relative path starts at the application's
    /// base path.
    #[env("TS_BRIDGE_OUT", default = "resources/js/generated")]
    pub out: String,
    /// `modular` for a file per route module, or `single` for one `index.ts`.
    #[env("TS_BRIDGE_LAYOUT", default = "modular")]
    pub layout: String,
    /// The crates whose `#[derive(TypeScript)]` types are exported. Defaults to `app`.
    #[env("TS_BRIDGE_CRATES", separator = ",")]
    pub crates: Vec<String>,
    /// Whether to write the types.
    #[env("TS_BRIDGE_TYPES", default = true)]
    pub include_types: bool,
    /// Whether to write the route helpers.
    #[env("TS_BRIDGE_ROUTES", default = true)]
    pub include_routes: bool,
    /// Whether a route's helper carries the types of what the route's handler takes and answers
    /// with, when the handler's signature was read.
    #[env("TS_BRIDGE_ROUTE_TYPES", default = true)]
    pub route_types: bool,
    /// Export only the routes under these URI prefixes. Defaults to every route.
    #[env("TS_BRIDGE_INCLUDE_PREFIXES", separator = ",")]
    pub include_prefixes: Vec<String>,
    /// Leave out the routes under these URI prefixes. Defaults to `/vendor`.
    #[env("TS_BRIDGE_EXCLUDE_PREFIXES", separator = ",")]
    pub exclude_prefixes: Vec<String>,
    /// Leave out the routes with exactly these URIs. Defaults to `/up`.
    #[env("TS_BRIDGE_EXCLUDE_URIS", separator = ",")]
    pub exclude_uris: Vec<String>,
    /// Handler paths that route modules leave off, besides `app::http::handlers::`.
    #[env("TS_BRIDGE_STRIP_HANDLER_PREFIXES", separator = ",")]
    pub strip_handler_prefixes: Vec<String>,
    /// The packages whose contributions are included, such as `laravel_rust_admin`.
    #[env("TS_BRIDGE_PACKAGES", separator = ",")]
    pub packages: Vec<String>,
    /// Whether to include the contributions of every package in the binary.
    #[env("TS_BRIDGE_ALL_PACKAGES", default = false)]
    pub all_packages: bool,
    /// Whether a model's relations also get `posts_count` and `posts_exists`.
    #[env("TS_BRIDGE_RELATION_AGGREGATES", default = true)]
    pub relation_aggregates: bool,
    /// What a 64-bit integer becomes: `number`, `bigint`, or `string`.
    #[env("TS_BRIDGE_INT64", default = "number")]
    pub int64_mode: String,
    /// Whether every property is `readonly`.
    #[env("TS_BRIDGE_READONLY", default = false)]
    pub readonly: bool,
    /// Whether to remove generated files that are no longer generated.
    #[env("TS_BRIDGE_CLEAN", default = true)]
    pub clean_stale: bool,
    /// Whether to also write `bridge-manifest.json`, the types and routes as data.
    #[env("TS_BRIDGE_MANIFEST", default = false)]
    pub manifest: bool,
    /// Whether [`generate_in_local`] writes the TypeScript when the application starts locally.
    #[env("TS_BRIDGE_AUTO", default = true)]
    pub auto: bool,
}

impl TypeScriptBridgeConfig {
    /// The bridge that this configuration describes, with the application's routes.
    pub fn build_bridge(&self, app: &Application) -> Bridge {
        let mut filter = RouteFilter::default();
        if !self.include_prefixes.is_empty() {
            filter.include_prefixes.clone_from(&self.include_prefixes);
        }
        if !self.exclude_prefixes.is_empty() {
            filter.exclude_prefixes.clone_from(&self.exclude_prefixes);
        }
        if !self.exclude_uris.is_empty() {
            filter.exclude_uris.clone_from(&self.exclude_uris);
        }
        filter
            .strip_handler_prefixes
            .extend(self.strip_handler_prefixes.iter().cloned());

        let crates: Vec<&str> = if self.crates.is_empty() {
            vec!["app"]
        } else {
            self.crates.iter().map(String::as_str).collect()
        };

        let bridge = Bridge::new()
            .discover_crates(crates)
            .routes_from_app(app)
            .route_filter(filter)
            .layout(OutputLayout::parse(&self.layout).unwrap_or_default())
            .include_types(self.include_types)
            .include_routes(self.include_routes)
            .route_types(self.route_types)
            .relation_aggregates(self.relation_aggregates)
            .int64_mode(Int64Mode::parse(&self.int64_mode).unwrap_or_default())
            .readonly(self.readonly)
            .clean_stale(self.clean_stale)
            .emit_manifest(self.manifest);

        if self.all_packages {
            bridge.apply_package_contributions(None)
        } else if self.packages.is_empty() {
            bridge
        } else {
            bridge.apply_package_contributions(Some(&self.packages))
        }
    }

    /// The directory the TypeScript is written to, under the application's base path.
    pub fn out_dir(&self, app: &Application) -> PathBuf {
        resolve_out_dir(app, &self.out)
    }
}

fn resolve_out_dir(app: &Application, out: &str) -> PathBuf {
    let out = PathBuf::from(out);
    if out.is_absolute() {
        out
    } else {
        app.config().app.base_path.join(out)
    }
}

/// Write the application's TypeScript when it runs locally, so the types follow every restart of
/// the development server. Elsewhere, such as in production, it does nothing.
///
/// Call it from `src/main.rs`, between building the application and running it:
///
/// ```ignore
/// fn main() -> ExitCode {
///     let app = match app::configure().try_create() {
///         Ok(app) => app,
///         Err(error) => {
///             eprintln!("{error}");
///             return ExitCode::FAILURE;
///         }
///     };
///     if let Err(error) = laravel_rust_typescript_bridge::generate_in_local(&app) {
///         eprintln!("{error}");
///     }
///
///     app.run()
/// }
/// ```
///
/// It writes only the files whose contents changed, so Vite reloads only when something did.
/// Set `TS_BRIDGE_AUTO=false` to turn it off.
///
/// # Errors
///
/// Fails when a file can't be written, or when two types share a TypeScript name.
pub fn generate_in_local(app: &Application) -> Result<Option<WriteReport>, BridgeError> {
    let config = app.config().section::<TypeScriptBridgeConfig>();
    if !config.auto || !app.config().app.env.is_local() {
        return Ok(None);
    }

    config.build_bridge(app).write_to(config.out_dir(app)).map(Some)
}

/// Registers the bridge's configuration and the `ts:generate` command.
#[derive(Debug, Default, Clone, Copy)]
pub struct TypeScriptBridgeServiceProvider;

impl ServiceProvider for TypeScriptBridgeServiceProvider {
    fn config(&self, config: &mut Config, env: &Env) {
        config.discover(env!("CARGO_CRATE_NAME"), env);
    }

    fn register(&self, app: &mut Registrar) {
        app.commands().add::<GenerateTypeScriptCommand>();
    }
}

/// Generate TypeScript types and route helpers from the application.
#[derive(Debug, clap::Parser)]
#[command(name = "ts:generate")]
pub struct GenerateTypeScriptCommand {
    /// The directory to write to, instead of the configured one.
    #[arg(long, value_name = "DIR")]
    pub out: Option<String>,
    /// Check that the files are up to date, without writing them. Exits with 1 when they aren't.
    #[arg(long)]
    pub check: bool,
    /// Write everything to one `index.ts`.
    #[arg(long, conflicts_with = "modular")]
    pub single_file: bool,
    /// Write `types.ts`, `runtime.ts`, and a file per route module.
    #[arg(long)]
    pub modular: bool,
    /// Write only the types.
    #[arg(long, conflicts_with = "routes_only")]
    pub types_only: bool,
    /// Write only the route helpers.
    #[arg(long)]
    pub routes_only: bool,
    /// Also export the types of this crate. May be given more than once.
    #[arg(long = "crate", value_name = "CRATE")]
    pub crates: Vec<String>,
    /// Export the types of every crate in the binary.
    #[arg(long)]
    pub all_crates: bool,
    /// Export only the routes under this URI prefix. May be given more than once.
    #[arg(long = "prefix", value_name = "URI")]
    pub prefixes: Vec<String>,
    /// Include the contributions of every package in the binary.
    #[arg(long)]
    pub all_packages: bool,
    /// Also write `bridge-manifest.json`.
    #[arg(long)]
    pub manifest: bool,
}

#[laravel::console::command]
impl GenerateTypeScriptCommand {
    async fn handle(self, app: &Application, console: &mut Console) -> laravel::Result<u8> {
        let config = app.config().section::<TypeScriptBridgeConfig>();
        let out = resolve_out_dir(app, self.out.as_deref().unwrap_or(&config.out));
        let shown = out.display();

        let mut bridge = config.build_bridge(app);
        if self.all_crates {
            bridge = bridge.discover_all();
        }
        bridge = bridge.discover_crates(&self.crates);
        if self.single_file {
            bridge = bridge.single_file();
        } else if self.modular {
            bridge = bridge.modular();
        }
        if self.types_only {
            bridge = bridge.include_types(true).include_routes(false);
        } else if self.routes_only {
            bridge = bridge.include_types(false).include_routes(true);
        }
        for prefix in &self.prefixes {
            bridge = bridge.include_route_prefix(prefix);
        }
        if self.all_packages {
            bridge = bridge.apply_package_contributions(None);
        }
        if self.manifest {
            bridge = bridge.emit_manifest(true);
        }

        if self.check {
            let report = bridge.check(&out)?;
            if report.is_up_to_date() {
                console.success(format!("The TypeScript in `{shown}` is up to date."));
                return Ok(0);
            }
            console.error(format!(
                "The TypeScript in `{shown}` is out of date. Run `ts:generate` to update it."
            ));
            for (problem, files) in [
                ("missing", &report.missing),
                ("outdated", &report.outdated),
                ("stale", &report.extra),
            ] {
                for file in files {
                    console.line(format!("  {problem}: {}", file.display()));
                }
            }
            return Ok(1);
        }

        let report = bridge.write_to(&out)?;
        if report.total_files() == 0 {
            console.info("There are no types or routes to export. Derive `TypeScript` on a type, or add a route.");
            return Ok(0);
        }

        console.success(format!(
            "Wrote the TypeScript to `{shown}`: {} written, {} unchanged, {} removed.",
            report.written.len(),
            report.unchanged.len(),
            report.removed.len()
        ));
        for file in &report.written {
            console.line(format!("  + {}", file.display()));
        }
        for file in &report.removed {
            console.line(format!("  - {}", file.display()));
        }

        let untyped = bridge.untyped();
        if !untyped.is_empty() {
            console.info(
                "Some types that the routes' handlers take or return have no TypeScript, so they're `unknown` in \
                 the routes' types. Derive `TypeScript` on the ones that are yours:",
            );
            for ty in &untyped {
                console.line(format!("  ? {ty}"));
            }
        }

        Ok(0)
    }
}

/// Contribute a package's types and route conventions to the applications that install it.
///
/// A package whose types or routes an application's frontend uses calls this once. The first
/// argument is the package's crate name, and the closure adds to a [`Bridge`] and returns it:
///
/// ```ignore
/// laravel_rust_typescript_bridge::contribute!(env!("CARGO_CRATE_NAME"), |bridge| {
///     bridge
///         .discover_crate(env!("CARGO_CRATE_NAME"))
///         .strip_handler_prefix("billing::http::handlers::")
/// });
/// ```
///
/// An application includes the contribution by naming the package in
/// [`TypeScriptBridgeConfig::packages`], or with `ts:generate --all-packages`.
#[macro_export]
macro_rules! contribute {
    ($package:expr, |$bridge:ident| $body:expr $(,)?) => {
        $crate::__inventory::submit! {
            $crate::BridgeContribution {
                package: $package,
                configure: |$bridge: $crate::Bridge| -> $crate::Bridge { $body },
            }
        }
    };
}
