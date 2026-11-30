# core

[Up: module pages](TOC-module-architecture.md)

Detail moved out of the comments of the top-level `src/core/` files. The module table is
[2. Modules: `core`](../02-modules-core.md); the stages are [1. Pipeline](../01-pipeline.md).

## options.rs

### How `Options` travels
The frontend builds one `Options` before the batch starts and passes it to `core::process_file`.
Only `process_file` reads it, to decide on headcuts. It also passes it on to `preprocessor::prepare`,
which does not use it. Nothing changes it after that.
