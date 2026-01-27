# fimo

A simple CLI tool to find and navigate to your projects based on their programming language.

## What it does

Ever had a bunch of projects scattered across your filesystem and wanted to quickly jump to that one Rust project you were working on? That's what `fimo` is for.

It scans directories, detects project types by looking for marker files (like `Cargo.toml` for Rust or `package.json` for Node), and gives you an interactive picker to navigate straight to your project.

## Installation

```bash
cargo install --path .
```

Or just build it:

```bash
cargo build --release
```

## Usage

**Find all projects in current directory:**
```bash
fimo
```

**Find only Rust projects:**
```bash
fimo -l rust
```

**Search in a specific folder:**
```bash
fimo -p ~/code
```

**Combine both:**
```bash
fimo -l go -p /home/user/projects
```

After picking a project from the list, the `cd` command gets copied to your clipboard (if you have `xclip` installed).

## Supported Languages

| Language | Detected by |
|----------|-------------|
| Rust | `Cargo.toml` |
| Go | `go.mod` |
| Node | `package.json` |
| Python | `pyproject.toml`, `requirements.txt`, `setup.py` |
| Flutter | `pubspec.yaml` |
| Ruby | `Gemfile` |
| PHP | `composer.json` |
| Java | `pom.xml`, `build.gradle` |
| .NET | `*.csproj`, `*.sln` |
| Elixir | `mix.exs` |
| Zig | `build.zig` |

## License

MIT
