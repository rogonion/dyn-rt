# dyn-rt demo service

[![build](https://img.shields.io/badge/build-passing-green)](https://example.com) [![license](https://img.shields.io/badge/license-MIT-blue)](LICENSE)

A small service showing **dyn-rt** in action: JSONPath over native types, *reflection*, and `schemas`.

## Features

- Fast JSONPath queries
- Native struct support
- ~~No macros~~ derive macros included
- [x] streaming output
- [ ] remote kernels

## Install

``` bash
cargo add dyn-rt
```

## Configuration

``` toml
[server]
port = 8080
host = "127.0.0.1"
```

## Sample payload

``` json
{"id": 1, "name": "demo", "tags": ["a", "b"]}
```

## Workflow

``` yaml
steps:
  - parse
  - validate
  - convert
```

## Usage

``` rust
use dyn_rt::manipulation::DynObject;

let mut doc = entity_map! { "id" => vec![1i64] };
let obj = DynObject::new(&mut doc);
```

``` js
const out = await obj.get("$.id[0]");
```

## Options

| Option | Default | Description |
| --- | --- | --- |
| `port` | `8080` | listen port |
| `host` | `127.0.0.1` | bind address |

> Note: cells are markdown with dyn-rt directives, not raw code.

See the [guide](showcase-guide.md) for details.

-----
