# Security Policy

## Reporting a Vulnerability

Please **do not** open a public GitHub issue for security vulnerabilities.

Instead, report security issues privately using GitHub Security Advisories (**Security → Report a vulnerability** on this repository).

Include:
- A clear description of the vulnerability and impact.
- Minimal steps to reproduce (or a sample `.xlsx`/`.cgrid` file if applicable).
- Affected version or commit hash.

## Security Design Notes

- ClearGrid enforces `#![forbid(unsafe_code)]` across the entire Rust workspace.
- `xlsx-io` includes guards against zip bombs, path traversal, and XXE entities.
- Network-fetching worksheet functions (`WEBSERVICE`, `IMPORT*`) are intentionally sandboxed offline.
- `cleargrid-studio` bundles all CSS, JS, and SVG assets offline with zero external CDN requests.
