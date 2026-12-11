//! Application, Blade, and compiled view coverage.

use std::{
    fs,
    path::PathBuf,
    sync::Arc,
    time::{Duration, SystemTime},
};

use laravel::Application;
use laravel_rust_markdown::{
    CommonMarkDirective, Environment, Extension, Markdown, MarkdownConfig, MarkdownConverter, MarkdownError,
    MarkdownServiceProvider,
    blade::{self, CommonMarkCompiler},
    laravel::{MarkdownBlade, MarkdownExtensions, MarkdownViewConfig},
};
use oxblade::{engine::Environment as Blade, loader::MemoryLoader, value::Value};
use oxblade_laravel::{BladeEngine, BladeServiceProvider};
use serde_json::json;

type TestResult = Result<(), Box<dyn std::error::Error>>;

#[tokio::test]
async fn facade_uses_application_overrides_and_custom_extensions() -> TestResult {
    let app = Application::configure()
        .with_providers(|providers| {
            providers.add(MarkdownServiceProvider);
            providers.add(BladeServiceProvider::new(|_| BladeEngine::new()));
        })
        .with_config(|config, _| {
            config.set(MarkdownConfig {
                allow_unsafe_links: false,
                ..Default::default()
            });
            config.set(MarkdownExtensions::default().with(|env| {
                env.add_extension(Extension::SmartPunct);
            }));
        })
        .create();
    let result = Markdown::convert(
        &app,
        "'A', 'B', and 'C' are letters.\n\n[Click me](javascript:alert('XSS'))",
    )
    .await?;
    assert_eq!(
        result.content(),
        "<p>‘A’, ‘B’, and ‘C’ are letters.</p>\n<p><a>Click me</a></p>\n"
    );
    let stored: Arc<Environment> = app.resolve::<Environment>().await.into();
    assert!(Arc::ptr_eq(
        &stored,
        &Markdown::from_app(&app).await?.shared_environment()
    ));
    assert_eq!(Markdown::convert_default("foo")?.content(), "<p>foo</p>\n");
    let unregistered = Application::configure().create();
    assert!(matches!(
        Markdown::from_app(&unregistered).await,
        Err(MarkdownError::Configuration(_))
    ));
    Ok(())
}

#[tokio::test]
async fn views_disabled_keeps_all_bindings() -> TestResult {
    let app = Application::configure()
        .with_providers(|providers| {
            providers.add(MarkdownServiceProvider);
            providers.add(BladeServiceProvider::new(|_| BladeEngine::new()));
        })
        .with_config(|config, _| {
            config.set(MarkdownConfig {
                views: false,
                ..Default::default()
            });
        })
        .create();
    assert!(!app.resolve::<Environment>().await.config().views);
    assert_eq!(
        app.resolve::<MarkdownConverter>().await.convert("foo")?.content(),
        "<p>foo</p>\n"
    );
    assert_eq!(
        app.resolve::<CommonMarkDirective>().await.render("foo")?,
        "<p>foo</p>\n"
    );
    assert!(
        app.resolve::<CommonMarkCompiler>()
            .await
            .compiled_directory()
            .ends_with("markdown")
    );
    Ok(())
}

#[test]
fn directive_indentation_and_inline_helper() -> TestResult {
    let loader = MemoryLoader::new()
        .view(
            "dir",
            "<div>\n    @markdown\n    foo\n    bar\n\n        baz\n\n    bat\n    @endmarkdown\n</div>\n",
        )
        .view(
            "bad",
            "<div>\n    @markdown\n    foo\n\n  baz\n    @endmarkdown\n</div>\n",
        )
        .view("qux", "@markdown\n# {{ title }}\n@endmarkdown")
        .view("inline", "{{ markdown(text) }}");
    let env = blade::register(Blade::builder(loader), Arc::new(MarkdownConverter::default()))?.build();
    assert_eq!(
        env.render_json("dir", &json!({}))?,
        "<div>\n    <p>foo\nbar</p>\n<pre><code>baz\n</code></pre>\n<p>bat</p>\n</div>\n"
    );
    assert_eq!(
        env.render_json("bad", &json!({}))?,
        "<div>\n    <pre><code>foo\n</code></pre>\n<p>baz</p>\n</div>\n"
    );
    assert_eq!(
        env.render_json("qux", &json!({"title": "Qux"}))?,
        "<h1>Qux</h1>\n"
    );
    assert_eq!(
        env.render_json("inline", &json!({"text": "# Baz"}))?,
        "<h1>Baz</h1>\n"
    );
    Ok(())
}

#[test]
fn rejects_bare_deferred_parent() -> TestResult {
    let loader = MemoryLoader::new()
        .view("parent", "@section('body') Parent @show")
        .view(
            "child",
            "@extends('parent') @section('body') @markdown @parent @endmarkdown @endsection",
        );
    let env = blade::register(Blade::builder(loader), Arc::new(MarkdownConverter::default()))?.build();
    let err = env
        .render_json("child", &json!({}))
        .err()
        .ok_or("expected bare @parent rejection")?;
    assert!(err.to_string().contains("@parent is not supported"), "{err}");
    Ok(())
}

#[test]
fn compiler_cache_and_invalidation() -> TestResult {
    let tmp = tempfile::tempdir()?;
    let views = tmp.path().join("views");
    fs::create_dir(&views)?;
    let source = views.join("test.md");
    let cache = tmp.path().join("compiled");
    fs::write(&source, "# Test")?;
    let compiler = CommonMarkCompiler::new(Arc::new(MarkdownConverter::default()), [views], &cache);
    assert_eq!(compiler.compile("test.md")?, "<h1>Test</h1>\n");
    let original = compiler.compiled_path("test.md")?;
    assert_eq!(original.parent(), Some(cache.as_path()));
    assert_eq!(fs::read_to_string(&original)?, "<h1>Test</h1>\n");
    assert_eq!(compiler.compile(&source)?, "<h1>Test</h1>\n");
    let same_time = fs::metadata(&source)?.modified()?;
    fs::write(&source, "# Next")?;
    fs::File::options()
        .write(true)
        .open(&source)?
        .set_modified(same_time)?;
    assert_eq!(compiler.compile("test.md")?, "<h1>Next</h1>\n");
    let content_changed = compiler.compiled_path("test.md")?;
    assert_ne!(original, content_changed);
    fs::File::options()
        .write(true)
        .open(&source)?
        .set_modified(SystemTime::now() + Duration::from_secs(3))?;
    assert_ne!(content_changed, compiler.compiled_path("test.md")?);
    Ok(())
}

#[cfg(unix)]
#[test]
fn compiler_refuses_path_and_symlink_escape() -> TestResult {
    use std::os::unix::fs::symlink;
    let tmp = tempfile::tempdir()?;
    let views = tmp.path().join("views");
    let outside = tmp.path().join("outside.md");
    let cache = tmp.path().join("compiled");
    fs::create_dir(&views)?;
    fs::create_dir(&cache)?;
    fs::write(&outside, "outside")?;
    fs::write(views.join("inside.md"), "inside")?;
    symlink(&outside, views.join("link.md"))?;
    let compiler = CommonMarkCompiler::new(Arc::new(MarkdownConverter::default()), [views], &cache);
    for path in [
        &outside,
        &PathBuf::from("../outside.md"),
        &PathBuf::from("link.md"),
    ] {
        assert!(matches!(
            compiler.compile(path),
            Err(MarkdownError::ViewNotFound(_))
        ));
    }
    symlink(&outside, compiler.compiled_path("inside.md")?)?;
    assert!(matches!(compiler.compile("inside.md"), Err(MarkdownError::Io(_))));
    assert_eq!(fs::read_to_string(outside)?, "outside");
    Ok(())
}

#[tokio::test]
async fn laravel_finds_markdown_views_and_passes_data() -> TestResult {
    let tmp = tempfile::tempdir()?;
    let views = tmp.path().join("views");
    fs::create_dir(&views)?;
    fs::write(views.join("plain.md"), "# Test")?;
    fs::write(views.join("html.md.blade.html"), "# {{ title }}")?;
    fs::write(views.join("php.md.blade.php"), "# {{ title }}")?;
    fs::write(views.join("unsupported.md.php"), "# <?= $title ?>")?;
    fs::write(views.join("directive.blade.html"), "{{ markdown(text) }}")?;
    let cache = tmp.path().join("compiled");
    let view_settings = MarkdownViewConfig {
        view_roots: vec![views.clone()],
        compiled_directory: cache,
    };
    fs::write(views.join("helper.blade.html"), "{{ application_helper() }}")?;
    fs::write(
        views.join("helper-html.md.blade.html"),
        "# {{ application_helper() }}",
    )?;
    fs::write(
        views.join("helper-php.md.blade.php"),
        "# {{ application_helper() }}",
    )?;
    let builds = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let observed = Arc::clone(&builds);
    let app = Application::configure()
        .with_providers(|providers| {
            providers.add(MarkdownServiceProvider);
        })
        .with_config(move |config, _| {
            config.set(MarkdownBlade::new(move |_| {
                builds.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                BladeEngine::new().helper("application_helper", Arc::new(|_| Ok(Value::string("Shared"))))
            }));
            config.set(MarkdownConfig {
                allow_unsafe_links: false,
                ..Default::default()
            });
            config.set(view_settings);
        })
        .with_views(move |config, _| {
            config.namespace("sample", views);
        })
        .create();
    app.boot().await.map_err(|err| err.to_string())?;
    assert_eq!(observed.load(std::sync::atomic::Ordering::Relaxed), 1);
    app.scope(async || -> TestResult {
        let oracle: serde_json::Value =
            serde_json::from_str(include_str!("../../../conformance/fixtures/views.json"))?;
        let expected = |id: &str| -> Result<&str, Box<dyn std::error::Error>> {
            oracle["cases"]
                .as_array()
                .and_then(|cases| cases.iter().find(|case| case["id"] == id))
                .and_then(|case| case["out"][0].as_str())
                .ok_or_else(|| format!("missing fixture {id}").into())
        };
        let cases = [
            ("sample::plain", json!({}), expected("plain-md")?),
            ("sample::helper", json!({}), "Shared"),
            ("sample::helper-html", json!({}), "<h1>Shared</h1>\n"),
            ("sample::helper-php", json!({}), "<h1>Shared</h1>\n"),
            (
                "sample::html",
                json!({"title": "Bar & Oak"}),
                expected("blade-md")?,
            ),
            ("sample::php", json!({"title": "Baz"}), "<h1>Baz</h1>\n"),
            (
                "sample::directive",
                json!({"text": "[x](javascript:x)"}),
                "<p><a>x</a></p>\n",
            ),
        ];
        assert_eq!(expected("php-md")?, "<h1>Foo</h1>\n");
        assert!(
            laravel::view::view("sample::unsupported", json!({"title": "Foo"}))
                .render()
                .is_err()
        );
        for (name, data, expected) in cases {
            assert_eq!(
                laravel::view::view(name, data)
                    .render()
                    .map_err(|err| err.to_string())?
                    .as_str(),
                expected,
                "{name}"
            );
        }
        Ok(())
    })
    .await
}

#[cfg(unix)]
#[tokio::test]
async fn compiler_refuses_symlinked_roots_ancestors_and_namespace_sources() -> TestResult {
    use std::os::unix::fs::symlink;
    let tmp = tempfile::tempdir()?;
    let views = tmp.path().join("views");
    let other = tmp.path().join("other");
    fs::create_dir(&views)?;
    fs::create_dir(&other)?;
    fs::write(views.join("inside.md"), "inside")?;
    symlink("inside.md", views.join("alias.md"))?;
    let linked_root = tmp.path().join("linked-root");
    symlink(&views, &linked_root)?;
    let linked_ancestor = tmp.path().join("linked-ancestor");
    symlink(&other, &linked_ancestor)?;

    let converter = Arc::new(MarkdownConverter::default());
    let root_compiler = CommonMarkCompiler::new(
        Arc::clone(&converter),
        [linked_root.clone()],
        tmp.path().join("cache"),
    );
    assert!(matches!(
        root_compiler.compile("inside.md"),
        Err(MarkdownError::ViewNotFound(_))
    ));
    let cache_compiler =
        CommonMarkCompiler::new(converter, [views.clone()], linked_ancestor.join("child/cache"));
    assert!(matches!(
        cache_compiler.compile("inside.md"),
        Err(MarkdownError::Io(_))
    ));
    assert!(
        !other.join("child").exists(),
        "no directories may be created across the link"
    );

    let cache = tmp.path().join("safe-cache");
    let app = Application::configure()
        .with_providers(|providers| {
            providers.add(MarkdownServiceProvider);
        })
        .with_config(move |config, _| {
            config.set(MarkdownViewConfig {
                view_roots: vec![],
                compiled_directory: cache,
            });
        })
        .with_views(move |config, _| {
            config.namespace("real", views);
            config.namespace("linked", linked_root);
        })
        .create();
    app.scope(async || {
        assert!(laravel::view::view("real::inside", ()).render().is_ok());
        assert!(laravel::view::view("real::alias", ()).render().is_err());
        assert!(laravel::view::view("linked::inside", ()).render().is_err());
    })
    .await;
    Ok(())
}

#[tokio::test]
async fn compound_views_can_use_an_engine_bound_by_the_application() -> TestResult {
    let tmp = tempfile::tempdir()?;
    fs::write(tmp.path().join("bound.md.blade.html"), "# {{ greeting() }}")?;
    let views = tmp.path().to_owned();
    let engine =
        Arc::new(BladeEngine::new().helper("greeting", Arc::new(|_| Ok(Value::string("Bound engine")))));
    let registered = Arc::clone(&engine);
    let app = Application::configure()
        .with_providers(|providers| {
            providers.add(MarkdownServiceProvider);
        })
        .with_services(move |services| {
            services.instance_as(registered);
        })
        .with_views(move |config, _| {
            config.namespace("sample", views).engine("blade.html", engine);
        })
        .create();
    app.boot().await.map_err(|err| err.to_string())?;
    app.scope(async || -> TestResult {
        assert_eq!(
            laravel::view::view("sample::bound", ())
                .render()
                .map_err(|err| err.to_string())?
                .as_str(),
            "<h1>Bound engine</h1>\n"
        );
        Ok(())
    })
    .await
}

#[tokio::test]
async fn compound_views_share_the_stock_providers_blade_engine() -> TestResult {
    let tmp = tempfile::tempdir()?;
    fs::write(
        tmp.path().join("ordinary.blade.html"),
        "<h1>{{ greeting() }}</h1>",
    )?;
    fs::write(tmp.path().join("compound.md.blade.html"), "# {{ greeting() }}")?;
    let views = tmp.path().to_owned();
    let app = Application::configure()
        .with_providers(|providers| {
            providers.add(MarkdownServiceProvider);
            providers.add(BladeServiceProvider::new(|_| {
                BladeEngine::new().helper("greeting", Arc::new(|_| Ok(Value::string("Shared engine"))))
            }));
        })
        .with_views(move |config, _| {
            config.namespace("sample", views);
        })
        .create();
    app.boot().await.map_err(|err| err.to_string())?;
    app.scope(async || -> TestResult {
        for name in ["sample::ordinary", "sample::compound"] {
            assert_eq!(
                laravel::view::view(name, ())
                    .render()
                    .map_err(|err| err.to_string())?
                    .as_str()
                    .trim_end(),
                "<h1>Shared engine</h1>"
            );
        }
        Ok(())
    })
    .await
}
