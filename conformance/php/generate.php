<?php

// Runs every case in ../cases through league/html-to-markdown and writes ../fixtures/<group>.json with a
// provenance header.

declare(strict_types=1);

use League\HTMLToMarkdown\{Coerce, Configuration, Element, ElementInterface, Environment, HtmlConverter, RawHtml};
use League\HTMLToMarkdown\Converter\{ConverterInterface, TableConverter};

require __DIR__ . '/vendor/autoload.php';
foreach (glob(__DIR__ . '/bookstack/*.php') as $source) {
    require_once $source;
}

// Laravel's e() helper for the string inputs used by the BookStack converters.
function e(string $value): string
{
    return htmlspecialchars($value, ENT_QUOTES | ENT_SUBSTITUTE, 'UTF-8');
}

libxml_use_internal_errors(true);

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
            'libxml' => LIBXML_DOTTED_VERSION,
        ],
        'group' => $group,
        'cases' => $out,
    ];
    file_put_contents("$outDir/$group.json", json_encode($fixture, JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE | JSON_THROW_ON_ERROR) . "\n");
}

/** @param array<string, mixed> $case */
function dispatch(array $case): mixed
{
    switch ($case['fn'] ?? 'convert') {
        case 'bookstack':
            return (new BookStack\Entities\Tools\Markdown\HtmlToMarkdown($case['html']))->convert();
        case 'sanitize':
            return (new class extends HtmlConverter {
                public function clean(string $s): string { return $this->sanitize($s); }
            })->clean($case['html']);
        case 'coerce':
            try {
                $value = $case['value'] ?? null;
                if (isset($case['stringable'])) {
                    $value = new class($case['stringable']) {
                        public function __construct(private string $text) {}
                        public function __toString(): string { return $this->text; }
                    };
                }
                return Coerce::toString($value);
            } catch (InvalidArgumentException $error) {
                return ['error' => $error->getMessage()];
            }
        case 'defaults':
            return (new HtmlConverter())->getConfig()->getOption();
        case 'pi_element':
            $dom = new DOMDocument();
            $dom->loadHTML('<?xml encoding="UTF-8">' . $case['html']);
            $p = $dom->getElementsByTagName('p')->item(0);
            $pi = null;
            foreach ($p->childNodes as $child) {
                if ($child->nodeType === XML_PI_NODE) {
                    $pi = new Element($child);
                    break;
                }
            }
            return [
                'tag' => $pi->getTagName(),
                'value' => $pi->getValue(),
                'canonical' => $pi->getChildrenAsString(),
                'raw' => RawHtml::fromElement($pi),
                'next' => $pi->getNext()?->getTagName(),
            ];
        case 'configuration':
            $config = new Configuration($case['options']);
            $config->merge($case['merge']);
            $merged = $config->getOption();
            $config->replace($case['replace']);
            $config->setOption('custom', 'set');
            return [$merged, $config->getOption()];
        case 'element':
            $dom = new DOMDocument();
            $dom->loadHTML($case['html']);
            $node = $dom->getElementsByTagName('div')->item(0);
            $element = new Element($node);
            $children = $element->getChildren();
            return [
                'canonical' => $element->getChildrenAsString(),
                'raw' => RawHtml::fromElement($element),
                'value' => $element->getValue(),
                'positions' => array_map(fn($child) => $child->getSiblingPosition(), $children),
                'detached' => (new Element($dom->createElement('i')))->getSiblingPosition(),
                'ancestor' => $element->isDescendantOf('body'),
                'self_ancestor' => $element->isDescendantOf('div'),
                'next' => $element->getNext()->getTagName(),
                'equal' => $element->equals(new Element($node)),
            ];
        case 'environment':
            $env = Environment::createDefaultEnvironment(['custom' => 'configured']);
            $initial = $env->getConverterByTag('code')::class;
            $custom = customConverter('code');
            $env->addConverter($custom);
            return [str_ends_with($initial, '\\CodeConverter'), $env->getConverterByTag('code') === $custom,
                get_class($env->getConverterByTag('x')) === get_class($env->getConverterByTag('_default')),
                $env->getConfig()->getOption('custom')];
        case 'convert':
            $converter = new HtmlConverter($case['options'] ?? []);
            foreach ($case['extensions'] ?? [] as $ext) {
                $converter->getEnvironment()->addConverter(match ($ext) {
                    'table' => new TableConverter(),
                    'custom-code' => customConverter('code'),
                    'custom-pi' => customConverter('inside'),
                    'failing' => customConverter('blink'),
                });
            }
            $inputs = $case['calls'] ?? [$case['html'] ?? ''];
            if (isset($case['repeat'])) {
                [$before, $part, $count, $after] = $case['repeat'];
                $inputs = [$before . str_repeat($part, $count) . $after];
            }
            $outputs = [];
            foreach ($inputs as $html) {
                try {
                    $markdown = $converter->convert($html);
                    $outputs[] = !empty($case['digest']) ? hash('sha256', $markdown) : $markdown;
                } catch (InvalidArgumentException | RuntimeException $error) {
                    $outputs[] = ['error' => $error->getMessage()];
                }
            }
            return isset($case['calls']) ? $outputs : $outputs[0];
    }
    throw new InvalidArgumentException("Unknown fixture function: {$case['fn']}");
}

function customConverter(string $tag): ConverterInterface
{
    return new class($tag) implements ConverterInterface {
        public function __construct(private string $tag) {}
        public function getSupportedTags(): array { return [$this->tag]; }
        public function convert(ElementInterface $element): string
        {
            if ($this->tag === 'blink') {
                throw new RuntimeException('Failed');
            }
            return '`' . $element->getValue() . '`';
        }
    };
}
