//! Application configuration and bindings corresponding to PHP's service provider.

use std::{
    path::PathBuf,
    sync::{Arc, OnceLock},
};

use laravel::{
    config::{Config, Env},
    container::{Container, Registrar},
    foundation::ServiceProvider,
};
use oxblade_laravel::{BladeEngine, try_register_blade_extensions};

use crate::{CommonMarkDirective, Environment, MarkdownConfig, MarkdownConverter, blade};

type Configure = Arc<dyn Fn(&mut Environment) + Send + Sync>;

/// Rust equivalent of resolving custom PHP `markdown.extensions` through the application.
///
/// Set this section with `config.set(MarkdownExtensions::default().with(|env| { ... }))`.
#[derive(Clone, Default)]
pub struct MarkdownExtensions(Vec<Configure>);

impl MarkdownExtensions {
    /// Add a registration that receives the environment after its built-in configuration.
    pub fn with(mut self, configure: impl Fn(&mut Environment) + Send + Sync + 'static) -> Self {
        self.0.push(Arc::new(configure));
        self
    }
}

/// Configuration for the equivalent of PHP's `view.compiled` and Markdown source roots.
#[derive(Clone, Debug)]
pub struct MarkdownViewConfig {
    /// Source roots for direct compiler calls. Laravel's own view finder handles namespaces.
    pub view_roots: Vec<PathBuf>,
    /// Application-owned directory for the compiled HTML cache.
    pub compiled_directory: PathBuf,
}

impl MarkdownViewConfig {
    /// Derive view defaults from Laravel's application paths.
    pub fn from_config(config: &Config) -> Self {
        Self {
            view_roots: vec![config.app.resource_path("views")],
            compiled_directory: config.app.storage_path("framework/views/markdown"),
        }
    }
}

/// Application Blade factory for sharing one engine between ordinary and Markdown views.
///
/// Use this instead of a separate `BladeServiceProvider` when you need synchronous
/// rendering before application boot. The factory receives the final application
/// configuration. After boot, a stock provider that builds a `BladeEngine` also
/// shares it with compound Markdown views.
///
/// ```
/// use laravel_rust_markdown::laravel::MarkdownBlade;
/// use oxblade_laravel::BladeEngine;
/// let blade = MarkdownBlade::new(|_| BladeEngine::new());
/// ```
#[derive(Clone)]
pub struct MarkdownBlade(Arc<dyn Fn(&Config) -> BladeEngine + Send + Sync>);

impl MarkdownBlade {
    /// Build the application's Blade engine once and share it across view suffixes.
    pub fn new(build: impl Fn(&Config) -> BladeEngine + Send + Sync + 'static) -> Self {
        Self(Arc::new(build))
    }
}

/// PHP's `MarkdownServiceProvider`. Services stay injectable when views are disabled.
///
/// ```
/// use laravel::Application;
/// use laravel_rust_markdown::{MarkdownConfig, MarkdownServiceProvider};
/// let app = Application::configure()
///     .with_providers(|providers| { providers.add(MarkdownServiceProvider); })
///     .with_config(|config, _| {
///         config.set(MarkdownConfig { allow_unsafe_links: false, ..Default::default() });
///     });
/// ```
#[derive(Clone, Copy, Debug, Default)]
pub struct MarkdownServiceProvider;

#[derive(Default, Clone)]
struct Shared {
    converter: Arc<OnceLock<Arc<MarkdownConverter>>>,
    blade: Arc<OnceLock<Arc<BladeEngine>>>,
}

impl Shared {
    fn converter(&self, config: &Config) -> Arc<MarkdownConverter> {
        Arc::clone(self.converter.get_or_init(|| {
            let mut env = Environment::new(config.get::<MarkdownConfig>().cloned().unwrap_or_default());
            if let Some(extensions) = config.get::<MarkdownExtensions>() {
                for configure in &extensions.0 {
                    configure(&mut env);
                }
            }
            Arc::new(MarkdownConverter::new(env))
        }))
    }
}

impl ServiceProvider for MarkdownServiceProvider {
    fn config(&self, config: &mut Config, _: &Env) {
        if config.get::<MarkdownConfig>().is_none() {
            config.set(MarkdownConfig::default());
        }
        let shared = Shared::default();
        config.set(shared.clone());
        try_register_blade_extensions(config, move |builder, config| {
            let converter = shared.converter(config);
            if !converter.environment().config().views {
                return Ok(builder);
            }
            blade::register(builder, converter)
        });
    }

    fn register(&self, app: &mut Registrar) {
        let config = app.config();
        let shared = config.get::<Shared>().cloned().unwrap_or_default();
        let converter = shared.converter(config);
        let views = converter.environment().config().views;
        let view_config = config
            .get::<MarkdownViewConfig>()
            .cloned()
            .unwrap_or_else(|| MarkdownViewConfig::from_config(config));
        let compiler = Arc::new(blade::CommonMarkCompiler::new(
            Arc::clone(&converter),
            view_config.view_roots,
            view_config.compiled_directory,
        ));
        app.instance_as(converter.shared_environment());
        app.instance_as(Arc::clone(&converter));
        app.instance(CommonMarkDirective::new(Arc::clone(&converter)));
        app.instance_as(Arc::clone(&compiler));
        let blade = app.config().get::<MarkdownBlade>().map(|factory| {
            let engine = (factory.0)(app.config());
            if !views {
                return Arc::new(engine);
            }
            // Build our loader-independent registrations once, then add them to the
            // configured application engine without resetting its options or helpers.
            let registrations = match blade::register(
                oxblade::engine::Environment::builder(oxblade::loader::MemoryLoader::new()),
                Arc::clone(&converter),
            ) {
                Ok(registrations) => registrations,
                Err(error) => unreachable!("invalid fixed Markdown Blade registration: {error}"),
            };
            Arc::new(engine.extend(move |builder| builder.with_registrations_from(&registrations)))
        });
        if let Some(blade) = &blade {
            app.instance_as(Arc::clone(blade));
            app.views().engine("blade.html", Arc::clone(blade));
        }
        if views {
            // The configured factory also works for synchronous view rendering before boot.
            if let Some(blade) = blade {
                let _ = shared.blade.set(blade);
            }
            let engine = Arc::new(blade::BladeCommonMarkEngine::configured(shared.blade, converter));
            app.views()
                .engine("md", compiler)
                .engine("md.blade.php", Arc::clone(&engine))
                .engine("md.blade.html", engine);
        }
    }

    async fn boot(&self, app: &Container) -> laravel::Result<()> {
        if let Some(shared) = app.config().get::<Shared>()
            && shared.converter(app.config()).environment().config().views
            && let Ok(blade) = app.resolve::<BladeEngine>().await
        {
            // This also accepts an application binding without requiring our factory.
            // A plain Markdown or facade-only application doesn't need a Blade engine.
            let _ = shared.blade.set(blade);
        }
        Ok(())
    }
}
