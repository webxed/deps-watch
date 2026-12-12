# Security policy

## Reporting a vulnerability

Use GitHub's private reporting form:
**[Report a vulnerability](https://github.com/webxed/deps-watch/security/advisories/new)**

Please do not open a public issue for a security problem.

Include:

- the version (`deps-watch --version`) and operating system;
- the command line that triggers the problem, and the manifest or lockfile that makes it
  reproducible;
- what you expected to happen and what happened instead;
- if relevant, the part of the JSON report that shows the unexpected behaviour.

## What is in scope

- the scanner itself: manifest/lockfile parsing, registry and OSV requests, the HTTP
  client, output formats (JSON, SARIF, CycloneDX, OpenVEX, JUnit, HTML, Markdown);
- the MCP server (`deps-watch mcp`) and its tool inputs, including a malicious project
  directory or a hostile registry response;
- `pr-check`, `upgrade`, `plan`, `watch` and cache handling;
- the supply chain of the project: dependency confusion, typosquatting, unsigned releases.

## What is not a vulnerability

- Reporting that a scanned project has an outdated or vulnerable dependency. That is the
  tool doing its job; the report belongs in that project.
- Findings that depend on a malicious local user controlling the project directory they
  ask deps-watch to scan.

## Supported versions

The `1.x` line is supported. Fixes land on `main` and are published to crates.io; older
minor versions do not receive separate patches.

## Response

I aim to acknowledge a report within a few days and to ship a fix or a mitigation for
confirmed issues as a patch release, with credit in the advisory unless you prefer
otherwise.
