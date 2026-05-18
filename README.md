# Rune

A lightweight, fast package manager for Node.js written in Rust. Rune implements the core functionality of npm with a focus on performance, leveraging Rust's async runtime and parallel execution capabilities.

<p align="center">
<img src="rune.png" alt="Logo" width="300"/>
</p>

## Features

- **Fast Dependency Resolution** - Parallel fetching and resolution of package manifests
- **Smart Conflict Handling** - Automatic detection and nesting of conflicting package versions
- **Lockfile Support** - Reproducible installs with `rune.yml` lockfile
- **Production Mode** - Skip devDependencies with `--production` flag
- **Semver Compatibility** - Full semantic versioning support for constraint resolution
- **Parallel Installation** - Concurrent downloads and extractions for maximum speed

## Installation

Build from source:

```bash
cargo build --release
```

## Usage

### Install all dependencies from package.json

```bash
rune install
```

### Add new packages

```bash
# Add to dependencies
rune install express lodash

# Add to devDependencies
rune install -D jest mocha
rune install --save-dev typescript
```

### Production installation

```bash
rune install --production
```

This skips all devDependencies, useful for production deployments.

## How It Works

### Dependency Resolution Algorithm

Rune uses a sophisticated multi-phase algorithm to resolve and install packages:

1. **Manifest Fetching** - Queries the npm registry (or lockfile cache) for available package versions
2. **Version Selection** - Uses semver constraints to pick the highest compatible version
3. **Conflict Detection** - Identifies version conflicts and determines optimal placement
4. **Flat Structure** - Attempts to install all packages at the top-level `node_modules/`
5. **Nested Installation** - Only nests packages when version conflicts make it necessary
6. **Parallel Execution** - Resolves and installs sibling dependencies concurrently

### Architecture

```
rune/
├── src/
│   ├── main.rs          # CLI entry point
│   ├── lib.rs           # Main orchestration logic
│   ├── resolve.rs       # Package manifest fetching with caching
│   ├── list.rs          # Recursive dependency resolution
│   ├── lock.rs          # Lockfile management (two-lock design)
│   ├── install.rs       # Tarball download and extraction
│   ├── log.rs           # Progress indicators
│   └── utils.rs         # Helper functions
```

## Lockfile Format

Rune generates a `rune.yml` lockfile with the following structure:

```yaml
express@^4.18.0:
  version: 4.18.2
  url: https://registry.npmjs.org/express/-/express-4.18.2.tgz
  shasum: 3fabe4823f3c4a1b3e37f79f4f6d2d1c1b5a8f3d
  dependencies:
    body-parser: ^1.20.1
    cookie: 0.5.0
```

Each entry is keyed by `package@constraint` and includes:

- Resolved version
- Tarball download URL
- SHA-1 checksum for integrity verification
- Direct dependencies with their constraints

## Configuration

### Registry Override

Set a custom npm registry via environment variable:

```bash
export REGISTRY=https://registry.yarnpkg.com/
rune install
```

## Implementation Details

### Async Runtime

Uses Tokio for:

- Async HTTP requests (reqwest)
- Async file I/O
- Task spawning and parallel execution
- Blocking operation offloading

### Dependencies

- **clap** - Command-line argument parsing
- **tokio** - Async runtime
- **reqwest** - HTTP client
- **serde** - Serialization/deserialization
- **semver** - Semantic versioning
- **tar** / **flate2** - Tarball extraction
- **anyhow** - Error handling
