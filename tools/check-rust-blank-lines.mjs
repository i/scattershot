/**
 * Requires a blank line between Rust items.
 *
 * rustfmt cannot do this. Its `blank_lines_lower_bound` is a line-level minimum
 * rather than an item-level rule, so it also inserts a blank after every opening
 * brace and between a doc comment and the function it documents - and it is
 * nightly-only besides. So the rule is checked here and fixed by hand.
 *
 * The check is deliberately narrow: a bare closing brace immediately followed by
 * something that starts an item. Nothing else about spacing is anyone's business,
 * because `cargo fmt` owns the rest.
 *
 * Usage: node tools/check-rust-blank-lines.mjs <dir...>
 */
import { readdirSync, readFileSync, statSync } from 'node:fs';
import { join } from 'node:path';

/** A line that is nothing but a closing brace: the end of a block or an item. */
const CLOSER = /^[ \t]*\}[ \t]*$/;

/**
 * A line that begins an item.
 *
 * Attributes and doc comments count: they are the first line of the item they
 * belong to, so `}` followed by `#[test]` is the same offence as `}` followed by
 * `fn`. A plain `//` comment does not, since it may be a note about the code
 * above it.
 */
const ITEM =
    /^[ \t]*(#\[|\/\/\/|\/\/!|(pub(\([^)]*\))?[ \t]+)?((async|const|unsafe|extern)[ \t]+("[^"]*"[ \t]+)?)*(fn|struct|enum|trait|impl|mod|union)\b)/;

function rustFilesIn(dir, found = []) {
    for (const entry of readdirSync(dir)) {
        // Build output holds generated sources nobody edits.
        if (entry === 'target' || entry === 'node_modules') continue;

        const path = join(dir, entry);
        if (statSync(path).isDirectory()) rustFilesIn(path, found);
        else if (entry.endsWith('.rs')) found.push(path);
    }

    return found;
}

const roots = process.argv.slice(2);

if (roots.length === 0) {
    console.error('usage: check-rust-blank-lines.mjs <dir...>');
    process.exit(2);
}

const offences = [];

for (const root of roots) {
    for (const file of rustFilesIn(root)) {
        const lines = readFileSync(file, 'utf8').split('\n');

        for (let index = 1; index < lines.length; index += 1) {
            if (!CLOSER.test(lines[index - 1])) continue;
            if (!ITEM.test(lines[index])) continue;

            offences.push(`${file}:${index + 1}: ${lines[index].trim()}`);
        }
    }
}

if (offences.length > 0) {
    console.error('Rust items need a blank line between them:');
    for (const offence of offences) console.error(`  ${offence}`);
    process.exit(1);
}

console.log('rust spacing: every item has a blank line before it');
