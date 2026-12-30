import { spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { existsSync, readFileSync, readdirSync, renameSync, rmSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = fileURLToPath(new URL('../..', import.meta.url));
const table = join(root, 'web/public/tables/domino.bin');
const cache = join(root, 'web/.domino-cache');

function solverVersion(): string {
    const files = ['Cargo.toml', 'Cargo.lock', 'web/scripts/ensure-tables.ts'];
    for (const name of ['cube-core', 'cube-solve', 'cube-cli']) {
        const dir = `crates/${name}`;
        files.push(`${dir}/Cargo.toml`);
        const source = `${dir}/src`;
        for (const file of readdirSync(join(root, source), { recursive: true, encoding: 'utf8' }).sort()) {
            if (file.endsWith('.rs')) files.push(`${source}/${file}`);
        }
    }

    const hash = createHash('sha256');
    for (const file of files) hash.update(file).update(readFileSync(join(root, file)));
    return hash.digest('hex');
}

function tableSignature(version: string, path: string): string {
    const hash = createHash('sha256').update(readFileSync(path)).digest('base64');
    return `${version} sha256-${hash}`;
}

const version = solverVersion();
if (!process.argv.includes('--force') && existsSync(table) && existsSync(cache)
        && readFileSync(cache, 'utf8') === tableSignature(version, table)) {
    console.log(`solver tables already present at ${table}`);
} else {
    //keep the last good table if cargo fails or the disk fills up
    const temp = `${table}.${process.pid}.tmp`;
    const stamp = `${cache}.${process.pid}`;
    try {
        const result = spawnSync('cargo', [
            'run', '--locked', '-p', 'cube-cli', '--release', '--', 'dump-tables', '--out', temp,
        ], { cwd: root, stdio: 'inherit' });

        if (result.error) throw result.error;
        if (result.status !== 0) throw new Error('failed to build solver tables');
        if (version !== solverVersion()) throw new Error('solver changed during build, run npm run tables again');

        writeFileSync(stamp, tableSignature(version, temp));
        renameSync(temp, table);
        renameSync(stamp, cache);
    } finally {
        rmSync(temp, { force: true });
        rmSync(stamp, { force: true });
    }
}
