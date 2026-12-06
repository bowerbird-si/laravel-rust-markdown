//! Blade equivalents of Laravel Markdown's directive, compiler, and view engines.

use std::{
    io::{self, Read, Write},
    path::{Component, Path, PathBuf},
    sync::{Arc, OnceLock},
    time::SystemTime,
};

use cap_fs_ext::{DirExt, FollowSymlinks, OpenOptionsFollowExt};
use cap_std::{
    ambient_authority,
    fs::{Dir, File, OpenOptions},
};
use laravel::view::{Engine, Html, Template};
use oxblade::{
    engine::EnvironmentBuilder,
    error::{Error, ErrorKind},
    loader::Loader,
    value::Value,
};
use sha2::{Digest, Sha256};

use crate::{CommonMarkDirective, MarkdownConverter, MarkdownError};

/// Install PHP's block `@markdown` and the inline `markdown(...)` helper.
///
/// The block renders Blade first, strips indentation as PHP does, and then converts Markdown.
/// A bare deferred `@parent` cannot be preserved by a directive that rewrites its body.
pub fn register<L: Loader>(
    builder: EnvironmentBuilder<L>,
    converter: Arc<MarkdownConverter>,
) -> oxblade::error::Result<EnvironmentBuilder<L>> {
    let directive = CommonMarkDirective::new(Arc::clone(&converter));
    let builder = builder.block_directive_fn("markdown", "endmarkdown", move |_, body, out, cx| {
        if cx.body_has_deferred_parent() {
            return Err(blade_error("@parent is not supported directly inside @markdown"));
        }
        let html = directive
            .render(body.as_str())
            .map_err(|error| blade_error(error.to_string()))?;
        out.raw(&html)
    })?;
    Ok(builder.helper(
        "markdown",
        Arc::new(move |args| {
            let [input] = args else {
                return Err(blade_error("markdown expects one argument"));
            };
            converter
                .convert(&input.display()?)
                .map(|html| Value::html(html.into_content()))
                .map_err(|error| blade_error(error.to_string()))
        }),
    ))
}

fn blade_error(message: impl Into<String>) -> Error {
    Error::new(ErrorKind::Render, message.into(), None)
}

/// PHP's `CommonMarkCompiler` for `.md` views, with atomic, hash-named cache files.
///
/// Give it trusted view roots and an application-owned compiled directory. The cache key
/// includes the source path, mtime, content, and converter configuration.
#[derive(Clone)]
pub struct CommonMarkCompiler {
    converter: Arc<MarkdownConverter>,
    roots: Vec<PathBuf>,
    compiled: PathBuf,
    configuration: [u8; 32],
}

impl CommonMarkCompiler {
    /// Construct a compiler for files beneath explicitly configured view roots.
    pub fn new(
        converter: Arc<MarkdownConverter>,
        view_roots: impl IntoIterator<Item = PathBuf>,
        compiled_directory: impl Into<PathBuf>,
    ) -> Self {
        let mut configuration = Sha256::new();
        configuration.update(env!("CARGO_PKG_VERSION"));
        configuration.update(format!("{:?}", converter.environment().config()));
        Self {
            converter,
            roots: view_roots.into_iter().collect(),
            compiled: compiled_directory.into(),
            configuration: configuration.finalize().into(),
        }
    }

    /// The configured directory for compiled Markdown.
    pub fn compiled_directory(&self) -> &Path {
        &self.compiled
    }

    /// Compile a confined plain Markdown file, or reuse its cached HTML.
    ///
    /// A relative path is looked up inside the configured roots. An absolute path must
    /// already be inside one of those roots. Crossing a symlink is rejected.
    pub fn compile(&self, source: impl AsRef<Path>) -> Result<String, MarkdownError> {
        let (source, input, modified) = self.read_source(source.as_ref())?;
        self.compile_content(&source, &input, modified)
    }

    /// Return the current hash-named cache path for a confined source file.
    pub fn compiled_path(&self, source: impl AsRef<Path>) -> Result<PathBuf, MarkdownError> {
        let (source, input, modified) = self.read_source(source.as_ref())?;
        Ok(self.compiled.join(self.cache_name(&source, &input, modified)))
    }

    fn read_source(&self, source: &Path) -> Result<(PathBuf, String, Option<SystemTime>), MarkdownError> {
        let (source, file) = self.confined_source(source)?;
        let (input, modified) = self.read_file(&source, file)?;
        Ok((source, input, modified))
    }

    fn read_file(
        &self,
        source: &Path,
        mut file: File,
    ) -> Result<(String, Option<SystemTime>), MarkdownError> {
        let metadata = file.metadata()?;
        if !metadata.is_file() {
            return Err(MarkdownError::ViewNotFound(source.display().to_string()));
        }
        let limit = self.converter.environment().config().max_input_bytes;
        let mut bytes = Vec::new();
        if let Some(max) = limit {
            if metadata.len() > max as u64 {
                return Err(MarkdownError::InputTooLarge);
            }
            file.take((max as u64).saturating_add(1))
                .read_to_end(&mut bytes)?;
            if bytes.len() > max {
                return Err(MarkdownError::InputTooLarge);
            }
        } else {
            file.read_to_end(&mut bytes)?;
        }
        let input =
            String::from_utf8(bytes).map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
        let modified = metadata.modified().ok().map(cap_std::time::SystemTime::into_std);
        Ok((input, modified))
    }

    fn confined_source(&self, source: &Path) -> Result<(PathBuf, File), MarkdownError> {
        let not_found = || MarkdownError::ViewNotFound(source.display().to_string());
        if source.extension().is_none_or(|ext| ext != "md")
            || source.components().any(|c| matches!(c, Component::ParentDir))
        {
            return Err(not_found());
        }
        for root in &self.roots {
            let root = std::path::absolute(root)?;
            let candidate = if source.is_absolute() {
                source.to_owned()
            } else {
                root.join(source)
            };
            let Ok(relative) = candidate.strip_prefix(&root) else {
                continue;
            };
            let result = confined_dir(&root, false).and_then(|dir| open_beneath(dir, relative));
            if let Ok(file) = result {
                return Ok((candidate, file));
            }
        }
        Err(not_found())
    }

    fn cache_name(&self, source: &Path, input: &str, modified: Option<SystemTime>) -> String {
        let mut hash = Sha256::new();
        hash.update(self.configuration);
        // Hash variable-length fields separately so their boundaries are not ambiguous.
        hash.update(Sha256::digest(source.as_os_str().as_encoded_bytes()));
        hash.update(Sha256::digest(input.as_bytes()));
        hash.update(format!("{modified:?}"));
        use std::fmt::Write as _;
        let mut name = String::with_capacity(67);
        for byte in hash.finalize() {
            let _ = write!(name, "{byte:02x}");
        }
        name.push_str(".md");
        name
    }

    fn compile_content(
        &self,
        source: &Path,
        input: &str,
        modified: Option<SystemTime>,
    ) -> Result<String, MarkdownError> {
        if self
            .converter
            .environment()
            .config()
            .max_input_bytes
            .is_some_and(|max| input.len() > max)
        {
            return Err(MarkdownError::InputTooLarge);
        }
        if !self.converter.environment().can_cache_html() {
            return self
                .converter
                .convert(input)
                .map(crate::RenderedContent::into_content);
        }
        let dir = confined_dir(&self.compiled, true)?;
        let name = self.cache_name(source, input, modified);
        match open_regular(&dir, name.as_ref()) {
            Ok(mut file) => {
                let mut html = String::new();
                file.read_to_string(&mut html)?;
                return Ok(html);
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error.into()),
        }
        let html = self.converter.convert(input)?.into_content();
        let temp = format!(".{}.tmp", uuid::Uuid::new_v4());
        let mut file = dir.open_with(&temp, OpenOptions::new().write(true).create_new(true))?;
        let result = file.write_all(html.as_bytes()).and_then(|()| {
            drop(file);
            dir.rename(&temp, &dir, &name)
        });
        if let Err(error) = result {
            let _ = dir.remove_file(temp);
            return Err(error.into());
        }
        Ok(html)
    }
}

impl Engine for CommonMarkCompiler {
    fn render(&self, template: &Template<'_>) -> laravel::Result<Html> {
        if template.block().is_some() {
            return Err(view_error("plain Markdown views do not have Blade fragments"));
        }
        let file = template.finder().find(template.name()).map_err(view_error)?;
        if file.is_embedded() {
            let source = file.contents().map_err(view_error)?;
            return self
                .compile_content(&file.path, &source, None)
                .map(Html::raw)
                .map_err(view_error);
        }
        let path = std::path::absolute(&file.path).map_err(view_error)?;
        let (parent, filename) = split_file_path(&path).map_err(view_error)?;
        let directory = confined_dir(parent, false).map_err(view_error)?;
        let source = open_regular(&directory, filename).map_err(view_error)?;
        let (input, modified) = self.read_file(&path, source).map_err(view_error)?;
        self.compile_content(&path, &input, modified)
            .map(Html::raw)
            .map_err(view_error)
    }
}

// Walk a single component per capability open. A replacement with a symlink can never
// redirect an open, and creation starts only at the first missing component.
fn confined_dir(path: &Path, create: bool) -> io::Result<Dir> {
    let path = std::path::absolute(path)?;
    let mut components = path.components().peekable();
    let mut anchor = PathBuf::new();
    if let Some(Component::Prefix(prefix)) = components.peek().copied() {
        anchor.push(prefix.as_os_str());
        components.next();
    }
    if let Some(Component::RootDir) = components.peek() {
        anchor.push(std::path::MAIN_SEPARATOR_STR);
        components.next();
    } else {
        return Err(io::Error::other("expected an absolute Markdown directory"));
    }
    let dir = Dir::open_ambient_dir(anchor, ambient_authority())?;
    walk_directory(dir, components, create)
}

fn walk_directory<'a>(
    mut dir: Dir,
    components: impl Iterator<Item = Component<'a>>,
    create: bool,
) -> io::Result<Dir> {
    for component in components {
        let Component::Normal(name) = component else {
            return Err(io::Error::other("invalid Markdown directory component"));
        };
        dir = match dir.open_dir_nofollow(name) {
            Ok(child) => child,
            Err(error) if create && error.kind() == io::ErrorKind::NotFound => {
                match dir.create_dir(name) {
                    Ok(()) => {}
                    Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
                    Err(error) => return Err(error),
                }
                dir.open_dir_nofollow(name)?
            }
            Err(error) => return Err(error),
        };
    }
    Ok(dir)
}

fn split_file_path(path: &Path) -> io::Result<(&Path, &Path)> {
    match (path.parent(), path.file_name()) {
        (Some(parent), Some(name)) => Ok((parent, Path::new(name))),
        _ => Err(io::Error::other("invalid Markdown file path")),
    }
}

fn open_beneath(dir: Dir, path: &Path) -> io::Result<File> {
    let (parent, filename) = split_file_path(path)?;
    let dir = walk_directory(dir, parent.components(), false)?;
    open_regular(&dir, filename)
}

fn open_regular(dir: &Dir, filename: &Path) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.read(true).follow(FollowSymlinks::No);
    // Opening a FIFO for reading must not block before we can reject its metadata.
    #[cfg(unix)]
    {
        use cap_std::fs::OpenOptionsExt as _;
        options.custom_flags(rustix::fs::OFlags::NONBLOCK.bits() as i32);
    }
    let file = dir.open_with(filename, &options)?;
    if !file.metadata()?.is_file() {
        return Err(io::Error::other("Markdown entry must be a regular file"));
    }
    Ok(file)
}

/// PHP's `BladeCommonMarkEngine`: evaluate Blade data first, then convert the result.
///
/// The application registers this engine for both `.md.blade.html` and `.md.blade.php`.
pub struct BladeCommonMarkEngine {
    blade: Arc<OnceLock<Arc<oxblade_laravel::BladeEngine>>>,
    converter: Arc<MarkdownConverter>,
}

impl BladeCommonMarkEngine {
    /// Wrap an oxblade Laravel renderer with the same converter as the facade.
    pub fn new(
        blade: impl Into<Arc<oxblade_laravel::BladeEngine>>,
        converter: Arc<MarkdownConverter>,
    ) -> Self {
        Self::configured(Arc::new(OnceLock::from(blade.into())), converter)
    }

    pub(crate) fn configured(
        blade: Arc<OnceLock<Arc<oxblade_laravel::BladeEngine>>>,
        converter: Arc<MarkdownConverter>,
    ) -> Self {
        Self { blade, converter }
    }
}

impl Engine for BladeCommonMarkEngine {
    fn render(&self, template: &Template<'_>) -> laravel::Result<Html> {
        let blade = self.blade.get().ok_or_else(|| {
            view_error("compound Markdown views require a bound BladeEngine or a MarkdownBlade factory")
        })?;
        let markdown = blade.render(template)?;
        self.converter
            .convert(markdown.as_str())
            .map(|result| Html::raw(result.into_content()))
            .map_err(view_error)
    }
}

fn view_error(error: impl std::fmt::Display) -> laravel::Error {
    laravel::abort_with(500, error.to_string())
}
