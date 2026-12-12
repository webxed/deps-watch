#!/usr/bin/env node
/**
 * Checks that the MCP Registry metadata still matches the crate:
 * the version in server.json equals Cargo.toml, the package is described as
 * cargo, and README carries a visible `mcp-name` marker (crates.io strips
 * HTML comments).
 *
 * Runs in CI; it is a one-line edit on release.
 */
import { readFileSync } from 'node:fs';

const root = new URL('..', import.meta.url).pathname.replace(/^\/([A-Za-z]:)/, '$1');
const errors = [];

const cargo = readFileSync(`${root}/Cargo.toml`, 'utf8');
const version = /^version\s*=\s*"([^"]+)"/m.exec(cargo)?.[1];
if (!version) errors.push('Cargo.toml: no version found');

let server;
try {
  server = JSON.parse(readFileSync(`${root}/server.json`, 'utf8'));
} catch (error) {
  errors.push(`server.json: ${error.message}`);
}

if (server) {
  if (server.name !== 'io.github.webxed/deps-watch') errors.push(`server.json: name = ${server.name}`);
  if (typeof server.description !== 'string' || server.description.length === 0) errors.push('server.json: no description');
  else if (server.description.length > 100) errors.push(`server.json: description is ${server.description.length} chars, the registry accepts <= 100`);
  if (typeof server.title === 'string' && server.title.length > 100) errors.push(`server.json: title is ${server.title.length} chars, <= 100`);
  if (server.version !== version) errors.push(`server.json: version ${server.version} != Cargo.toml ${version}`);
  const pkg = server.packages?.[0];
  if (!pkg) errors.push('server.json: no packages[0]');
  else {
    if (pkg.registryType !== 'cargo') errors.push(`server.json: registryType = ${pkg.registryType}`);
    if (pkg.identifier !== 'deps-watch') errors.push(`server.json: identifier = ${pkg.identifier}`);
    if (pkg.version !== version) errors.push(`server.json: packages[0].version ${pkg.version} != ${version}`);
    if (pkg.transport?.type !== 'stdio') errors.push('server.json: transport must be stdio');
  }
  if (server.repository?.url !== 'https://github.com/webxed/deps-watch') errors.push('server.json: repository.url');
}

const readme = readFileSync(`${root}/README.md`, 'utf8');
const visible = readme
  .split('\n')
  .some((line) => /mcp-name:\s*io\.github\.webxed\/deps-watch/.test(line) && !line.trimStart().startsWith('<!--'));
if (!visible) {
  errors.push('README.md: no visible "mcp-name: io.github.webxed/deps-watch" line (crates.io strips hidden HTML comments)');
}

if (errors.length) {
  console.error('MCP Registry metadata is out of sync:');
  for (const error of errors) console.error(`  - ${error}`);
  process.exit(1);
}

console.log(`MCP Registry metadata ok: io.github.webxed/deps-watch ${version} (cargo, stdio)`);
