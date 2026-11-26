# dyn-rt-runner

The dyn-rt **runner module** (ADR 0011, proposed): an execution substrate — a `Runner` composing three ports (`Locator`, `KernelFinder`, `PostHandler`) plus a streaming `Kernel` port, walking `locate → find → execute → post → follow invoke` with a depth budget. Documents are nbformat v4 notebooks with dyn-rt config under `metadata.dynrt`; in memory, entities are open, insertion-ordered maps of `Box<dyn Reflect>` (values can be anything reflect-able, including `Native`-wrapped non-`Reflect` payloads like functions).

Domain layer first: `src/domain/` holds the entity map, the port traits, run context/budget, and the closed error vocabulary. The reference walker (application) and adapters (file locator, kernel registry, post handler, testkit) come next.

Part of [dyn-rt](https://github.com/rogonion/dyn-rt). License: MIT (see LICENSE).
