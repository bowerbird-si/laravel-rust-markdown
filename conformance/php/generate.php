<?php

// Runs every case in ../cases through graham-campbell/markdown and writes ../fixtures/<group>.json with a
// provenance header. The lock file supplies every dependency.

declare(strict_types=1);

require __DIR__ . '/vendor/autoload.php';

$casesDir = dirname(__DIR__) . '/cases';
$outDir = dirname(__DIR__) . '/fixtures';
@mkdir($outDir, 0o755, true);

$installed = json_decode((string) file_get_contents(__DIR__ . '/vendor/composer/installed.json'), true);
$versions = [];
foreach ($installed['packages'] ?? $installed as $package) {
    $versions[$package['name']] = $package['version'];
}
ksort($versions);

foreach (glob($casesDir . '/*.json') ?: [] as $file) {
    $group = basename($file, '.json');
    $cases = json_decode((string) file_get_contents($file), true, flags: JSON_THROW_ON_ERROR);
    $out = [];
    foreach ($cases['cases'] as $case) {
        $out[] = ['id' => $case['id'], 'out' => dispatch($case)];
    }
    $fixture = [
        'generated_by' => [
            'generator' => 'conformance/php/generate.php',
            'php' => PHP_VERSION,
            'packages' => $versions,
        ],
        'group' => $group,
        'cases' => $out,
    ];
    file_put_contents("$outDir/$group.json", json_encode($fixture, JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE) . "\n");
}

/** @param array<string, mixed> $case */
function dispatch(array $case): array
{
    $classes = [
        'commonmark_core' => League\CommonMark\Extension\CommonMark\CommonMarkCoreExtension::class,
        'table' => League\CommonMark\Extension\Table\TableExtension::class,
        'task_list' => League\CommonMark\Extension\TaskList\TaskListExtension::class,
        'strikethrough' => League\CommonMark\Extension\Strikethrough\StrikethroughExtension::class,
        'disallowed_raw_html' => League\CommonMark\Extension\DisallowedRawHtml\DisallowedRawHtmlExtension::class,
        'github_flavored_markdown' => League\CommonMark\Extension\GithubFlavoredMarkdownExtension::class,
        'smart_punct' => League\CommonMark\Extension\SmartPunct\SmartPunctExtension::class,
        'footnote' => League\CommonMark\Extension\Footnote\FootnoteExtension::class,
        'heading_permalink' => League\CommonMark\Extension\HeadingPermalink\HeadingPermalinkExtension::class,
    ];

    $defaults = require __DIR__ . '/vendor/graham-campbell/markdown/config/markdown.php';
    // The provider merges at the section level. League fills in nested option defaults.
    $config = array_replace($defaults, $case['config']);
    $extensions = array_map(fn ($name) => $classes[$name] ?? $name, $config['extensions']);
    unset($config['extensions'], $config['views']);

    // League accepts a slug prefix as normalization context, not as a schema key.
    if (isset($config['slug_normalizer']['prefix'])) {
        $prefix = $config['slug_normalizer']['prefix'];
        unset($config['slug_normalizer']['prefix']);
        $config['slug_normalizer']['instance'] = new class($prefix) implements League\CommonMark\Normalizer\TextNormalizerInterface {
            public function __construct(private string $prefix) {}

            public function normalize(string $text, array $context = []): string
            {
                return (new League\CommonMark\Normalizer\SlugNormalizer())->normalize($text, ['prefix' => $this->prefix] + $context);
            }
        };
    }

    $env = new League\CommonMark\Environment\Environment($config);

    foreach ($extensions as $extension) {
        $env->addExtension(new $extension());
    }

    if ($case['fn'] === 'bookstack') {
        // Recreate the consumer's two renderer choices with League's public API.
        $env->addRenderer(
            League\CommonMark\Extension\Strikethrough\Strikethrough::class,
            new class implements League\CommonMark\Renderer\NodeRendererInterface {
                public function render(League\CommonMark\Node\Node $node, League\CommonMark\Renderer\ChildNodeRendererInterface $renderer): League\CommonMark\Util\HtmlElement
                {
                    return new League\CommonMark\Util\HtmlElement('s', [], $renderer->renderNodes($node->children()));
                }
            },
            10
        );
        $env->addRenderer(
            League\CommonMark\Extension\CommonMark\Node\Block\ListItem::class,
            new class implements League\CommonMark\Renderer\NodeRendererInterface {
                public function render(League\CommonMark\Node\Node $node, League\CommonMark\Renderer\ChildNodeRendererInterface $renderer): League\CommonMark\Util\HtmlElement
                {
                    $html = (new League\CommonMark\Extension\CommonMark\Renderer\Block\ListItemRenderer())->render($node, $renderer);
                    if ($node->firstChild() instanceof League\CommonMark\Node\Block\Paragraph
                        && $node->firstChild()->firstChild() instanceof League\CommonMark\Extension\TaskList\TaskListItemMarker) {
                        $html->setAttribute('class', 'task-list-item');
                    }
                    return $html;
                }
            },
            10
        );
    }

    $converter = new League\CommonMark\MarkdownConverter($env);
    $directive = new GrahamCampbell\Markdown\View\Directive\CommonMarkDirective($converter);
    $out = [];
    for ($i = 0; $i < $case['passes']; ++$i) {
        $out[] = match ($case['fn']) {
            'directive' => $directive->render($case['input']),
            'plain-view', 'blade-view', 'php-view' => renderView($case, $converter),
            'convert', 'bookstack' => $converter->convert($case['input'])->getContent(),
            default => throw new InvalidArgumentException("unknown fn {$case['fn']}"),
        };
    }

    return $out;
}

/** @param array<string, mixed> $case */
function renderView(array $case, League\CommonMark\MarkdownConverter $converter): string
{
    $files = new Illuminate\Filesystem\Filesystem();
    $directory = sys_get_temp_dir() . '/markdown-views-' . bin2hex(random_bytes(12));
    $files->makeDirectory($directory, 0700);
    $path = $directory . '/source.' . match ($case['fn']) {
        'plain-view' => 'md',
        'blade-view' => 'md.blade.php',
        'php-view' => 'md.php',
    };
    $files->put($path, $case['input']);
    try {
        $engine = match ($case['fn']) {
            'plain-view' => new Illuminate\View\Engines\CompilerEngine(
                new GrahamCampbell\Markdown\View\Compiler\CommonMarkCompiler($converter, $files, $directory),
                $files,
            ),
            'blade-view' => new GrahamCampbell\Markdown\View\Engine\BladeCommonMarkEngine(
                new Illuminate\View\Compilers\BladeCompiler($files, $directory),
                $files,
                $converter,
            ),
            'php-view' => new GrahamCampbell\Markdown\View\Engine\PhpCommonMarkEngine($files, $converter),
        };

        return $engine->get($path, $case['data'] ?? []);
    } finally {
        $files->deleteDirectory($directory);
    }
}
